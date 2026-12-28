//! Search, filter, sort and paginate over a fixed base query. Column names come only from the allowlist,
//! values are always bound, and filters compare in the column's own type.
use crate::{Error, Result};
use serde_json::{json, Value};
use sqlx::postgres::PgArguments;
use sqlx::{Arguments, Column, Executor, PgPool, Postgres, QueryBuilder, Statement, TypeInfo};

/// The most rows `all=true` returns; `truncated` says when there were more.
pub const LIST_MAX: i64 = 10_000;

pub struct ListSpec {
    /// A select; `$1`, when present, is the tenant id.
    pub base: &'static str,
    /// Filterable and sortable columns; the first must be unique, it breaks sort ties.
    pub columns: &'static [&'static str],
}

#[derive(serde::Deserialize, validator::Validate, Default)]
pub struct ListInput {
    #[validate(range(min = 1))]
    pub page: Option<i64>,
    #[validate(range(min = 1, max = 500))]
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub sort_by: Option<String>,
    pub sort_desc: Option<bool>,
    /// Comma-separated, all must match: `column:value`, `column:a|b` (any of), `!=`, `<`, `<=`, `>`, `>=`.
    /// A backslash keeps a `,` or `|` inside a value.
    pub filter: Option<String>,
    /// Every matching row, up to [`LIST_MAX`], instead of one page.
    pub all: Option<bool>,
}

/// Splits on `separator`; `\` keeps the next character, staying in front of it for the next split.
fn split(text: &str, separator: char) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        let last = parts.len() - 1;
        match c {
            '\\' => {
                parts[last].push(c);
                parts[last].extend(chars.next());
            }
            c if c == separator => parts.push(String::new()),
            c => parts[last].push(c),
        }
    }
    parts
}

fn unescape(value: &str) -> String {
    let mut chars = value.chars();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.extend(chars.next()),
            c => out.push(c),
        }
    }
    out
}

impl ListSpec {
    fn column(&self, name: &str) -> Result<&'static str> {
        self.columns
            .iter()
            .copied()
            .find(|c| *c == name)
            .ok_or_else(|| Error::BadRequest(format!("unknown column {name}")))
    }

    /// `select {what} from (base) t where ...` with everything bound.
    fn select(
        &self,
        what: &str,
        types: &[(String, String)],
        tenant_id: i64,
        input: &ListInput,
    ) -> Result<QueryBuilder<'static, Postgres>> {
        let base = self.base.trim().trim_end_matches(';');
        let mut args = PgArguments::default();
        if base.contains("$1") {
            args.add(tenant_id).map_err(|e| Error::Internal(e.to_string()))?;
        }
        let mut q = QueryBuilder::with_arguments(format!("select {what} from ({base}) t where true"), args);
        let filters = input.filter.as_deref().filter(|f| !f.is_empty());
        for part in filters.iter().flat_map(|f| split(f, ',')) {
            let at = part.find([':', '!', '<', '>']);
            let (name, rest) = part.split_at(at.unwrap_or(part.len()));
            let (operator, value) = [":", "!=", "<=", ">=", "<", ">"]
                .iter()
                .find_map(|op| rest.strip_prefix(op).map(|v| (*op, v)))
                .ok_or_else(|| Error::BadRequest("filter is column:value".into()))?;
            let column = self.column(name)?;
            let kind = types
                .iter()
                .find(|(c, _)| c == column)
                .map_or("TEXT", |(_, kind)| kind.as_str());
            q.push(format!(" and t.\"{column}\" "));
            if operator == ":" {
                let any: Vec<String> = split(value, '|').iter().map(|v| unescape(v)).collect();
                if any.len() > 1 {
                    q.push("= any(").push_bind(any).push(format!("::{kind}[])"));
                    continue;
                }
            }
            q.push(match operator {
                ":" => "= ",
                "!=" => "<> ",
                "<=" => "<= ",
                ">=" => ">= ",
                "<" => "< ",
                _ => "> ",
            });
            q.push_bind(unescape(value)).push(format!("::{kind}"));
        }
        if let Some(term) = input.search.as_deref().filter(|s| !s.is_empty()) {
            let like = format!(
                "%{}%",
                term.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
            );
            q.push(" and (false");
            for column in self.columns {
                q.push(format!(" or t.\"{column}\"::text ilike "))
                    .push_bind(like.clone());
            }
            q.push(")");
        }
        Ok(q)
    }

    /// One page as JSON rows. The limit applies before any row is turned into JSON.
    fn page(
        &self,
        types: &[(String, String)],
        tenant_id: i64,
        input: &ListInput,
    ) -> Result<(QueryBuilder<'static, Postgres>, i64)> {
        let sort = match input.sort_by.as_deref() {
            Some(c) => self.column(c)?,
            None => self.columns.first().copied().unwrap_or("id"),
        };
        let (size, offset) = if input.all.unwrap_or(false) {
            (LIST_MAX, 0)
        } else {
            let size = input.page_size.unwrap_or(100);
            (size, (input.page.unwrap_or(1) - 1).saturating_mul(size))
        };
        let mut q = self.select("*", types, tenant_id, input)?;
        q.push(format!(" order by t.\"{sort}\""));
        if input.sort_desc.unwrap_or(false) {
            q.push(" desc");
        }
        if let Some(tie) = self.columns.first().filter(|tie| **tie != sort) {
            q.push(format!(", t.\"{tie}\""));
        }
        q.push(" limit ").push_bind(size).push(" offset ").push_bind(offset);
        Ok((q, offset))
    }

    async fn types(&self, db: &PgPool) -> Result<Vec<(String, String)>> {
        let statement = db.prepare(self.base.trim().trim_end_matches(';')).await?;
        Ok(statement
            .columns()
            .iter()
            .map(|c| (c.name().to_owned(), c.type_info().name().to_owned()))
            .collect())
    }

    pub async fn run(&self, db: &PgPool, tenant_id: i64, input: &ListInput) -> Result<Value> {
        let types = self.types(db).await?;
        let (mut q, offset) = self.page(&types, tenant_id, input)?;
        let sql = format!("select row_to_json(p) from ({}) p", q.sql());
        let args = take(q.build())?;
        let rows: Vec<Value> = sqlx::query_scalar_with(&sql, args).fetch_all(db).await?;
        let full = input.all.unwrap_or(false);
        let size = if full { LIST_MAX } else { input.page_size.unwrap_or(100) };
        // A short page already tells the total; only a full or empty one needs counting.
        let total = if (rows.len() as i64) < size && (!rows.is_empty() || offset == 0) {
            offset + rows.len() as i64
        } else {
            self.select("count(*)", &types, tenant_id, input)?
                .build_query_scalar()
                .fetch_one(db)
                .await?
        };
        let truncated = full && total > rows.len() as i64;
        Ok(json!({ "rows": rows, "total": total, "truncated": truncated }))
    }

    /// `EXPLAIN ANALYZE` of the page query and then of the count, for tuning.
    pub async fn explain(&self, db: &PgPool, tenant_id: i64, input: &ListInput) -> Result<String> {
        let types = self.types(db).await?;
        let (mut q, _) = self.page(&types, tenant_id, input)?;
        let sql = format!("explain analyze select row_to_json(p) from ({}) p", q.sql());
        let args = take(q.build())?;
        let mut lines: Vec<String> = sqlx::query_scalar_with(&sql, args).fetch_all(db).await?;
        let mut count = self.select("count(*)", &types, tenant_id, input)?;
        let sql = format!("explain analyze {}", count.sql());
        let args = take(count.build())?;
        lines.push("-- count".into());
        lines.extend(
            sqlx::query_scalar_with::<_, String, _>(&sql, args)
                .fetch_all(db)
                .await?,
        );
        Ok(lines.join("\n"))
    }
}

/// The bound values of a built query, to run it wrapped in an outer select.
fn take(mut query: sqlx::query::Query<'_, Postgres, PgArguments>) -> Result<PgArguments> {
    use sqlx::Execute;
    query
        .take_arguments()
        .map_err(|e| Error::Internal(e.to_string()))
        .map(Option::unwrap_or_default)
}
