//! `--group <child>`: the parent and its child rows are added, read, replaced and deleted together.
use crate::{Col, Res, Table};

pub struct Child {
    pub table: Table,
    /// The child's column that points at the parent.
    pub parent_column: String,
}

impl Child {
    /// What a client sends for each child row.
    fn inputs(&self) -> Vec<&Col> {
        self.table
            .cols
            .iter()
            .filter(|c| c.name != "tenant_id" && c.name != self.parent_column && !c.has_default)
            .collect()
    }

    fn outputs(&self) -> String {
        std::iter::once(self.table.pk.name.as_str())
            .chain(
                self.table
                    .cols
                    .iter()
                    .filter(|c| c.name != "tenant_id" && c.name != self.parent_column)
                    .map(|c| c.name.as_str()),
            )
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn names(&self) -> String {
        self.inputs().iter().map(|c| format!(", {}", c.name)).collect()
    }

    /// Rows from the JSON array in `$n`, typed like the columns.
    fn recordset(&self, n: usize) -> (String, String) {
        let values = self.inputs().iter().map(|c| format!(", r.{}", c.name)).collect();
        let types = self
            .inputs()
            .iter()
            .map(|c| format!("{} {}", c.name, c.pg))
            .collect::<Vec<_>>()
            .join(", ");
        (values, format!("jsonb_to_recordset(${n}) as r({types})"))
    }
}

/// `"col!"` or `"col?"`: the database cannot infer nullability through a CTE or a join.
fn marked(prefix: &str, col: &Col) -> String {
    let mark = if col.nullable { '?' } else { '!' };
    format!("{prefix}.{0} as \"{0}{mark}\"", col.name)
}

pub fn generate(t: &Table, children: &[Child]) -> Res<Vec<(String, String)>> {
    let tn = t.name.as_str();
    let s = crate::singular(tn);
    let e = crate::pascal(&s);
    let (pkn, pki, pkt) = (t.pk.name.as_str(), t.pk.ident(), t.pk.ty(false)?);
    let public: Vec<&Col> = t.cols.iter().filter(|c| c.name != "tenant_id").collect();
    let all: Vec<&Col> = std::iter::once(&t.pk).chain(public.iter().copied()).collect();
    let plain = all.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", ");
    let marked_all = |prefix: &str| all.iter().map(|c| marked(prefix, c)).collect::<Vec<_>>().join(", ");
    let add: Vec<&Col> = public.iter().copied().filter(|c| !c.has_default).collect();
    let write: Vec<String> = std::iter::once(tn)
        .chain(children.iter().map(|c| c.table.name.as_str()))
        .map(|n| format!("\"{n}.write\""))
        .collect();
    let read: Vec<String> = write.iter().map(|w| w.replace(".write", ".read")).collect();
    let (write, read) = (write.join(", "), read.join(", "));

    let mut rows = String::new();
    let mut entity = format!("    pub {pki}: {pkt},\n");
    for c in &public {
        entity += &format!("    pub {}: {},\n", c.ident(), c.ty(c.nullable)?);
    }
    let mut lists = String::new();
    for child in children {
        let line = crate::pascal(&crate::singular(&child.table.name));
        rows += &format!(
            "#[derive(serde::Deserialize, serde::Serialize, Validate)]\npub struct {line}Row {{\n{}}}\n\n",
            crate::fields(&child.inputs(), false)?
        );
        entity += &format!("    pub {}: serde_json::Value,\n", child.table.name);
        lists += &format!(
            "    #[serde(default)]\n    #[validate(nested)]\n    pub {0}: Vec<{line}Row>,\n",
            child.table.name
        );
    }
    let uses: String = children
        .iter()
        .map(|c| format!("{}Row", crate::pascal(&crate::singular(&c.table.name))))
        .collect::<Vec<_>>()
        .join(", ");

    let mut out = vec![(
        format!("apis/{tn}/grouped.rs"),
        format!(
            "//! `{tn}` with its child rows: what the grouped APIs share.\nuse validator::Validate;\n\n\
{rows}#[derive(serde::Serialize)]\npub struct {e}Group {{\n{entity}}}\n"
        ),
    )];

    // add: one statement, so parent and children are written together.
    let names: String = add.iter().map(|c| format!(", {}", c.name)).collect();
    let values: String = (2..=add.len() + 1).map(|i| format!(", ${i}")).collect();
    let mut ctes = vec![format!(
        "parent as (\n  insert into {tn} (tenant_id{names}) values ($1{values})\n  returning {plain}\n)"
    )];
    let mut selects = vec![marked_all("parent")];
    for (i, child) in children.iter().enumerate() {
        let (values, from) = child.recordset(add.len() + 2 + i);
        let ct = &child.table.name;
        ctes.push(format!(
            "new_{ct} as (\n  insert into {ct} (tenant_id, {fk}{names})\n  select $1, parent.{pkn}{values} from parent, {from}\n  returning {cols}\n)",
            fk = child.parent_column,
            names = child.names(),
            cols = child.outputs(),
        ));
        selects.push(format!(
            "coalesce((select jsonb_agg(to_jsonb(new_{ct}) order by new_{ct}.{}) from new_{ct}), '[]') as \"{ct}!\"",
            child.table.pk.name
        ));
    }
    let params: String = std::iter::once("ctx.tenant_id".to_owned())
        .chain(add.iter().map(|c| format!("input.{}", c.ident())))
        .chain(
            children
                .iter()
                .map(|c| format!("serde_json::json!(input.{})", c.table.name)),
        )
        .collect::<Vec<_>>()
        .join(", ");
    out.push((
        format!("apis/{tn}/grouped_add/query.sql"),
        format!(
            "with {}\nselect {} from parent\n",
            ctes.join(",\n"),
            selects.join(",\n  ")
        ),
    ));
    out.push((
        format!("apis/{tn}/grouped_add/mod.rs"),
        format!(
            "use super::grouped::{{{e}Group, {uses}}};\nuse fw_core::api;\nuse validator::Validate;\n\n\
#[derive(serde::Deserialize, Validate)]\npub struct New{e}Group {{\n{}{lists}}}\n\n\
api! {{\n    name: add_{s}_group, route: POST \"/{tn}/grouped\", permission: [{write}],\n    \
input: New{e}Group, output: {e}Group, sql: \"src/apis/{tn}/grouped_add/query.sql\",\n    \
params: [{params}], fetch: one,\n}}\n",
            crate::fields(&add, false)?
        ),
    ));

    // view
    let nested: Vec<String> = children
        .iter()
        .map(|c| {
            let (ct, key) = (&c.table.name, &c.table.pk.name);
            format!(
                "coalesce((select jsonb_agg(to_jsonb(x) order by x.{key}) from (\n    select {} from {ct} where tenant_id = $1 and {} = p.{pkn}\n  ) x), '[]') as \"{ct}!\"",
                c.outputs(),
                c.parent_column
            )
        })
        .collect();
    out.push((
        format!("apis/{tn}/grouped_view/query.sql"),
        format!(
            "select {},\n  {}\nfrom {tn} p where p.tenant_id = $1 and p.{pkn} = $2\n",
            marked_all("p"),
            nested.join(",\n  ")
        ),
    ));
    out.push((
        format!("apis/{tn}/grouped_view/mod.rs"),
        format!(
            "use super::grouped::{e}Group;\nuse fw_core::api;\nuse validator::Validate;\n\n\
#[derive(serde::Deserialize, Validate)]\npub struct {e}Id {{\n    {pki}: {pkt},\n}}\n\n\
api! {{\n    name: view_{s}_group, route: GET \"/{tn}/{{{pkn}}}/grouped\", permission: [{read}],\n    \
input: {e}Id, output: {e}Group, sql: \"src/apis/{tn}/grouped_view/query.sql\",\n    \
params: [ctx.tenant_id, input.{pki}], fetch: optional,\n}}\n"
        ),
    ));

    // update: the parent's fields, then the child lists replaced.
    let sets = if public.is_empty() {
        format!("{pkn} = {pkn}")
    } else {
        public
            .iter()
            .enumerate()
            .map(|(i, c)| match c.has_default && !c.nullable {
                true => format!("{0} = coalesce(${1}, {0})", c.name, i + 3),
                false => format!("{} = ${}", c.name, i + 3),
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    out.push((
        format!("apis/{tn}/grouped_update/query.sql"),
        format!("update {tn} set {sets}\nwhere tenant_id = $1 and {pkn} = $2\nreturning {pkn}\n"),
    ));
    let binds: String = public.iter().map(|c| format!(", input.{}", c.ident())).collect();
    let mut replace = String::new();
    for child in children {
        let (ct, fk) = (&child.table.name, &child.parent_column);
        let (values, from) = child.recordset(3);
        out.push((
            format!("apis/{tn}/grouped_update/delete_{ct}.sql"),
            format!("delete from {ct} where tenant_id = $1 and {fk} = $2\n"),
        ));
        out.push((
            format!("apis/{tn}/grouped_update/insert_{ct}.sql"),
            format!(
                "insert into {ct} (tenant_id, {fk}{})\nselect $1, $2{values} from {from}\n",
                child.names()
            ),
        ));
        replace += &format!(
            "    sqlx::query_file!(\"src/apis/{tn}/grouped_update/delete_{ct}.sql\", ctx.tenant_id, input.{pki})\n        \
.execute(&mut *db)\n        .await?;\n    \
sqlx::query_file!(\n        \"src/apis/{tn}/grouped_update/insert_{ct}.sql\",\n        ctx.tenant_id,\n        input.{pki},\n        \
serde_json::json!(input.{ct})\n    )\n    .execute(&mut *db)\n    .await?;\n"
        );
    }
    out.push((
        format!("apis/{tn}/grouped_update/mod.rs"),
        format!(
            "use super::grouped::{{{e}Group, {uses}}};\nuse fw_core::{{api, sqlx, App, Ctx, Db, Error, Result}};\nuse validator::Validate;\n\n\
#[derive(serde::Deserialize, Validate)]\npub struct {e}GroupChange {{\n    {pki}: {pkt},\n{}{lists}}}\n\n\
async fn replace(_app: &App, ctx: &Ctx, db: &mut Db, input: {e}GroupChange) -> Result<{e}Group> {{\n    \
sqlx::query_file!(\"src/apis/{tn}/grouped_update/query.sql\", ctx.tenant_id, input.{pki}{binds})\n        \
.fetch_optional(&mut *db)\n        .await?\n        .ok_or(Error::NotFound)?;\n\
{replace}    \
Ok(\n        sqlx::query_file_as!({e}Group, \"src/apis/{tn}/grouped_view/query.sql\", ctx.tenant_id, input.{pki})\n            \
.fetch_one(db)\n            .await?,\n    )\n}}\n\n\
api! {{\n    name: update_{s}_group, route: PUT \"/{tn}/{{{pkn}}}/grouped\", permission: [{write}],\n    \
input: {e}GroupChange, output: {e}Group, transaction: replace,\n}}\n",
            crate::fields(&public, true)?
        ),
    ));

    // delete: children and parent in one statement.
    let drops: Vec<String> = children
        .iter()
        .map(|c| {
            format!(
                "old_{0} as (delete from {0} where tenant_id = $1 and {1} = $2)",
                c.table.name, c.parent_column
            )
        })
        .collect();
    out.push((
        format!("apis/{tn}/grouped_delete/query.sql"),
        format!(
            "with {}\ndelete from {tn} where tenant_id = $1 and {pkn} = $2\nreturning {plain}\n",
            drops.join(",\n")
        ),
    ));
    out.push((
        format!("apis/{tn}/grouped_delete/mod.rs"),
        format!(
            "use super::{e};\nuse fw_core::api;\nuse validator::Validate;\n\n\
#[derive(serde::Deserialize, Validate)]\npub struct {e}Id {{\n    {pki}: {pkt},\n}}\n\n\
api! {{\n    name: delete_{s}_group, route: DELETE \"/{tn}/{{{pkn}}}/grouped\", permission: [{write}],\n    \
input: {e}Id, output: {e}, sql: \"src/apis/{tn}/grouped_delete/query.sql\",\n    \
params: [ctx.tenant_id, input.{pki}], fetch: optional,\n}}\n"
        ),
    ));
    Ok(out)
}
