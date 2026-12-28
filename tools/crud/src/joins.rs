//! Foreign keys to tables with a readable column: list and get return `<name>_label` beside the id,
//! and the table gets a dropdown of its own.
use crate::{Col, Res, Table};
use sqlx::PgPool;

/// The first of these a table has names its rows.
const LABELS: &[&str] = &["name", "title", "label", "full_name", "email", "code"];

pub struct Join {
    pub column: String,
    pub table: String,
    key: String,
    label: String,
    tenanted: bool,
}

impl Join {
    pub fn alias(&self) -> String {
        format!("{}_label", self.column.strip_suffix("_id").unwrap_or(&self.column))
    }

    /// Only rows of the same tenant give a label, so a foreign id leaks nothing.
    pub fn clause(&self, i: usize) -> String {
        let j = format!("j{i}");
        let same_tenant = if self.tenanted {
            format!(" and {j}.tenant_id = t.tenant_id")
        } else if self.table == "users" {
            format!(" and exists (select 1 from user_roles m where m.user_id = {j}.id and m.tenant_id = t.tenant_id)")
        } else {
            String::new()
        };
        format!(
            "left join {} {j} on {j}.{} = t.{}{same_tenant}",
            self.table, self.key, self.column
        )
    }

    pub fn select(&self, i: usize, alias: &str) -> String {
        format!("j{i}.{}::text as {alias}", self.label)
    }
}

pub fn label_of(columns: &[String]) -> Option<&'static str> {
    LABELS.iter().copied().find(|l| columns.iter().any(|c| c == l))
}

pub async fn load(pool: &PgPool, table: &str, cols: &[Col]) -> Res<Vec<Join>> {
    let keys: Vec<(String, String, String, Vec<String>)> = sqlx::query_as(
        "select a.attname::text, r.relname::text, k.attname::text, \
           array(select attname::text from pg_attribute where attrelid = r.oid and attnum > 0 and not attisdropped) \
         from pg_constraint c \
         join pg_class r on r.oid = c.confrelid \
         join pg_attribute a on a.attrelid = c.conrelid and a.attnum = c.conkey[1] \
         join pg_attribute k on k.attrelid = c.confrelid and k.attnum = c.confkey[1] \
         where c.contype = 'f' and array_length(c.conkey, 1) = 1 and c.conrelid = to_regclass('public.' || $1) \
         order by a.attnum",
    )
    .bind(table)
    .fetch_all(pool)
    .await?;
    Ok(keys
        .into_iter()
        .filter(|(column, ..)| column != "tenant_id" && cols.iter().any(|c| &c.name == column))
        .filter_map(|(column, table, key, columns)| {
            Some(Join {
                column,
                key,
                label: label_of(&columns)?.to_owned(),
                tenanted: columns.iter().any(|c| c == "tenant_id"),
                table,
            })
        })
        .collect())
}

/// `GET /<table>/dropdown`: value and label pairs, active rows only when the table says which.
pub fn dropdown(t: &Table) -> Res<Vec<(String, String)>> {
    let names: Vec<String> = t.cols.iter().map(|c| c.name.clone()).collect();
    let Some(label) = label_of(&names) else {
        return Ok(Vec::new());
    };
    let (tn, pkn, pkt) = (&t.name, &t.pk.name, t.pk.ty(false)?);
    let e = crate::pascal(&crate::singular(tn));
    let active = match t.cols.iter().any(|c| c.name == "active" && c.pg == "boolean") {
        true => " and active",
        false => "",
    };
    Ok(vec![
        (
            format!("apis/{tn}/dropdown/query.sql"),
            format!(
                "select {pkn} as \"value!\", coalesce({label}::text, '') as \"label!\" from {tn}\n\
where tenant_id = $1{active}\norder by 2, 1\nlimit 1000\n"
            ),
        ),
        (
            format!("apis/{tn}/dropdown/mod.rs"),
            format!(
                "use fw_core::api;\nuse validator::Validate;\n\n\
#[derive(serde::Deserialize, Validate)]\npub struct {e}Pick {{}}\n\n\
#[derive(serde::Serialize)]\npub struct {e}Choice {{\n    value: {pkt},\n    label: String,\n}}\n\n\
api! {{\n    name: dropdown_{tn}, route: GET \"/{tn}/dropdown\", permission: \"{tn}.read\",\n    \
input: {e}Pick, output: {e}Choice, sql: \"src/apis/{tn}/dropdown/query.sql\",\n    \
params: [ctx.tenant_id], fetch: all,\n}}\n"
            ),
        ),
    ])
}
