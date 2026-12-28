//! fw-crud: reads one Postgres table and writes its CRUD in the per-API folder layout
//! (app/src/apis/<resource>/<op>/{mod.rs,query.sql}), plus the permission SQL and the
//! Flutter admin files CRUD_parameters.json and CRUD_serverCommunication.json.
//!
//! Foreign keys add labels to list and get, a table with a name column gets a dropdown, and each
//! `--group <child>` adds grouped APIs that handle the table and that child table together.
//!
//! Usage: fw-crud <table> <out_dir> [--group CHILD]... [--force] [--database-url URL]
//! (DATABASE_URL is the fallback)
use serde_json::{json, Value};
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
mod grouped;
mod joins;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const MODULES: &str = "apis/mod.rs";

type Res<T> = Result<T, Box<dyn Error>>;

const KEYWORDS: &[&str] = &[
    "as", "async", "await", "box", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false",
    "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self",
    "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while", "yield",
];

#[derive(Clone)]
struct Col {
    name: String,
    pg: String,
    nullable: bool,
    /// Has a column default or is an identity column: the database fills it when the client omits it.
    has_default: bool,
    max_len: Option<i32>,
}

impl Col {
    fn ident(&self) -> String {
        if KEYWORDS.contains(&self.name.as_str()) {
            format!("r#{}", self.name)
        } else {
            self.name.clone()
        }
    }

    fn rust(&self) -> Res<&'static str> {
        Ok(match self.pg.as_str() {
            "bigint" => "i64",
            "integer" => "i32",
            "smallint" => "i16",
            "boolean" => "bool",
            "text" | "character varying" | "character" => "String",
            "uuid" => "uuid::Uuid",
            "timestamp with time zone" => "chrono::DateTime<chrono::Utc>",
            "timestamp without time zone" => "chrono::NaiveDateTime",
            "date" => "chrono::NaiveDate",
            "json" | "jsonb" => "serde_json::Value",
            "double precision" => "f64",
            "real" => "f32",
            other => {
                return Err(format!(
                    "column `{}`: unsupported type `{other}` (cast numeric to double precision or text)",
                    self.name
                )
                .into())
            }
        })
    }

    fn ty(&self, optional: bool) -> Res<String> {
        let base = self.rust()?;
        Ok(if optional {
            format!("Option<{base}>")
        } else {
            base.to_owned()
        })
    }

    fn is_text(&self) -> bool {
        matches!(self.pg.as_str(), "text" | "character varying" | "character")
    }
}

struct Table {
    name: String,
    /// Every column except the primary key is in `cols`; `tenant_id` is included here too.
    cols: Vec<Col>,
    pk: Col,
    joins: Vec<joins::Join>,
}

#[tokio::main]
async fn main() -> Res<()> {
    let mut force = false;
    let mut url = std::env::var("DATABASE_URL").ok();
    let mut pos = Vec::new();
    let mut groups = Vec::new();
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--force" => force = true,
            "--database-url" => url = it.next(),
            "--group" => groups.push(it.next().ok_or("--group needs a table name")?),
            _ => pos.push(a),
        }
    }
    let [table, out] = pos.as_slice() else {
        return Err("usage: fw-crud <table> <out_dir> [--group CHILD]... [--force] [--database-url URL]".into());
    };
    let url = url.ok_or("DATABASE_URL or --database-url is required")?;
    for name in std::iter::once(table).chain(&groups) {
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            return Err(format!("table name `{name}` must be lowercase snake_case").into());
        }
    }
    let pool = PgPoolOptions::new().max_connections(2).connect(&url).await?;
    let table = load(&pool, table).await?;
    let mut children = Vec::new();
    for name in &groups {
        let child = load(&pool, name).await?;
        let keys: Vec<(String,)> = sqlx::query_as(
            "select a.attname::text from pg_constraint c \
             join pg_attribute a on a.attrelid = c.conrelid and a.attnum = c.conkey[1] \
             where c.contype = 'f' and array_length(c.conkey, 1) = 1 and a.attname <> 'tenant_id' \
             and c.conrelid = to_regclass('public.' || $1) and c.confrelid = to_regclass('public.' || $2)",
        )
        .bind(name)
        .bind(&table.name)
        .fetch_all(&pool)
        .await?;
        let [(parent_column,)] = keys.as_slice() else {
            return Err(format!("{name} needs exactly one foreign key to {}", table.name).into());
        };
        children.push(grouped::Child {
            parent_column: parent_column.clone(),
            table: child,
        });
    }
    let files = generate(&table, &children)?;
    write_all(Path::new(out), files, force)
}

/// name, type, nullable, default, identity, max length.
type Column = (String, String, String, Option<String>, String, Option<i32>);

async fn load(pool: &PgPool, name: &str) -> Res<Table> {
    let rows: Vec<Column> = sqlx::query_as(
        "select column_name::text, data_type::text, is_nullable::text, column_default::text, \
         is_identity::text, character_maximum_length::int4 \
         from information_schema.columns where table_schema = 'public' and table_name = $1 \
         order by ordinal_position",
    )
    .bind(name)
    .fetch_all(pool)
    .await?;
    if rows.is_empty() {
        return Err(format!("table public.{name} not found").into());
    }
    let pk: Vec<(String,)> = sqlx::query_as(
        "select kcu.column_name::text from information_schema.table_constraints tc \
         join information_schema.key_column_usage kcu \
           on kcu.constraint_name = tc.constraint_name and kcu.table_schema = tc.table_schema \
         where tc.constraint_type = 'PRIMARY KEY' and tc.table_schema = 'public' and tc.table_name = $1 \
         order by kcu.ordinal_position",
    )
    .bind(name)
    .fetch_all(pool)
    .await?;
    if pk.len() != 1 {
        return Err(format!("table {name} needs a single-column primary key (found {})", pk.len()).into());
    }
    let mut cols: Vec<Col> = rows
        .into_iter()
        .map(|(name, pg, nullable, default, identity, max_len)| Col {
            name,
            pg,
            nullable: nullable == "YES",
            has_default: default.is_some() || identity == "YES",
            max_len,
        })
        .collect();
    let tenant = cols
        .iter()
        .find(|c| c.name == "tenant_id")
        .ok_or("table needs a tenant_id column")?;
    if tenant.pg != "bigint" {
        return Err("tenant_id must be bigint".into());
    }
    let pk_name = &pk[0].0;
    let pos = cols
        .iter()
        .position(|c| &c.name == pk_name)
        .ok_or("primary key column not found")?;
    let pk = cols.remove(pos);
    let joins = joins::load(pool, name, &cols).await?;
    Ok(Table {
        joins,
        name: name.to_owned(),
        cols,
        pk,
    })
}

fn singular(t: &str) -> String {
    if let Some(s) = t.strip_suffix("ies") {
        format!("{s}y")
    } else if t.ends_with('s') && !t.ends_with("ss") {
        t[..t.len() - 1].to_owned()
    } else {
        t.to_owned()
    }
}

fn pascal(s: &str) -> String {
    s.split('_')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut c = p.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        })
        .collect()
}

fn title(s: &str) -> String {
    s.split('_')
        .filter(|p| !p.is_empty())
        .map(pascal)
        .collect::<Vec<_>>()
        .join(" ")
}

fn camel(s: &str) -> String {
    let mut parts = s.split('_');
    let first = parts.next().unwrap_or_default().to_owned();
    first + &parts.map(pascal).collect::<String>()
}

/// Input struct fields. Nullable or defaulted columns are optional; defaulted ones use coalesce on update.
fn fields(cols: &[&Col], update: bool) -> Res<String> {
    let mut s = String::new();
    for c in cols {
        let optional = c.nullable || (update && c.has_default);
        if let Some(n) = c.max_len.filter(|_| c.is_text()) {
            s += &format!("    #[validate(length(max = {n}))]\n");
        }
        if optional {
            s += "    #[serde(default)]\n";
        }
        s += &format!("    {}: {},\n", c.ident(), c.ty(optional)?);
    }
    Ok(s)
}

fn generate(t: &Table, children: &[grouped::Child]) -> Res<Vec<(String, String)>> {
    let tn = t.name.as_str();
    let s = singular(tn);
    let e = pascal(&s);
    let pkn = t.pk.name.as_str();
    let pki = t.pk.ident();
    let pkt = t.pk.ty(false)?;
    let public: Vec<&Col> = t.cols.iter().filter(|c| c.name != "tenant_id").collect();
    let all_names: Vec<&str> = std::iter::once(pkn)
        .chain(public.iter().map(|c| c.name.as_str()))
        .collect();
    let cols = all_names.join(", ");
    let add: Vec<&Col> = public.iter().copied().filter(|c| !c.has_default).collect();
    let upd: Vec<&Col> = public.to_vec();
    let read = format!("{tn}.read");
    let write = format!("{tn}.write");

    // Shared struct: the row shape every operation returns.
    let mut entity = format!("    {pki}: {pkt},\n");
    for c in &public {
        entity += &format!("    {}: {},\n", c.ident(), c.ty(c.nullable)?);
    }
    let mut out: Vec<(String, String)> = Vec::new();

    // With foreign keys, get returns the entity plus a label per key.
    let joined = !t.joins.is_empty();
    let view = if joined { format!("{e}View") } else { e.clone() };
    let mut view_struct = String::new();
    if joined {
        view_struct = format!("\n#[derive(serde::Serialize)]\npub struct {view} {{\n{entity}");
        for j in &t.joins {
            view_struct += &format!("    {}: Option<String>,\n", j.alias());
        }
        view_struct += "}\n";
    }
    let dropdown = joins::dropdown(t)?;
    let mut mods = String::from("mod add;\nmod delete;\n");
    if !dropdown.is_empty() {
        mods += "mod dropdown;\n";
    }
    mods += "mod get;\n";
    if !children.is_empty() {
        mods += "mod grouped;\nmod grouped_add;\nmod grouped_delete;\nmod grouped_update;\nmod grouped_view;\n";
    }
    mods += "mod list;\nmod update;\n";
    let mut extra = String::new();
    if !dropdown.is_empty() {
        extra += &format!("        dropdown::dropdown_{tn}(),\n");
    }
    if !children.is_empty() {
        for op in ["add", "view", "update", "delete"] {
            extra += &format!("        grouped_{op}::{op}_{s}_group(),\n");
        }
    }
    out.extend(dropdown);
    if !children.is_empty() {
        out.extend(grouped::generate(t, children)?);
    }

    // Resource module: shared type and routes.
    out.push((
        format!("apis/{tn}/mod.rs"),
        format!(
            "//! `{tn}` API set, generated by fw-crud: one folder per API, its handler and its query together.\n\
{mods}\n\
use fw_core::Route;\n\n\
#[derive(serde::Serialize)]\npub struct {e} {{\n{entity}}}\n{view_struct}\n\
pub fn routes() -> Vec<Route> {{\n    vec![\n\
        Route::new(\"GET\", \"/{tn}\", list::list),\n\
        add::add_{s}(),\n        get::get_{s}(),\n        update::update_{s}(),\n        delete::delete_{s}(),\n{extra}    ]\n}}\n"
        ),
    ));
    out.push((MODULES.into(), format!("pub mod {tn};\n")));

    // add
    let ins_names: String = add.iter().map(|c| format!(", {}", c.name)).collect();
    let ins_vals: String = (2..=add.len() + 1).map(|i| format!(", ${i}")).collect();
    let add_params: String = std::iter::once("ctx.tenant_id".to_owned())
        .chain(add.iter().map(|c| format!("input.{}", c.ident())))
        .collect::<Vec<_>>()
        .join(", ");
    out.push((
        format!("apis/{tn}/add/query.sql"),
        format!("insert into {tn} (tenant_id{ins_names}) values ($1{ins_vals})\nreturning {cols}\n"),
    ));
    out.push((
        format!("apis/{tn}/add/mod.rs"),
        format!(
            "use super::{e};\nuse fw_core::api;\nuse validator::Validate;\n\n\
#[derive(serde::Deserialize, Validate)]\npub struct New{e} {{\n{}}}\n\n\
api! {{\n    name: add_{s}, route: POST \"/{tn}\", permission: \"{write}\",\n    \
input: New{e}, output: {e}, sql: \"src/apis/{tn}/add/query.sql\",\n    \
params: [{add_params}], fetch: one,\n}}\n",
            fields(&add, false)?
        ),
    ));

    // get
    let joins_sql: String = t
        .joins
        .iter()
        .enumerate()
        .map(|(i, j)| format!("\n{}", j.clause(i)))
        .collect();
    let get_sql = if joined {
        let own = std::iter::once((pkn, false))
            .chain(public.iter().map(|c| (c.name.as_str(), c.nullable)))
            .map(|(n, nullable)| format!("t.{n} as \"{n}{}\"", if nullable { '?' } else { '!' }));
        let labels = t
            .joins
            .iter()
            .enumerate()
            .map(|(i, j)| j.select(i, &format!("\"{}?\"", j.alias())));
        let select = own.chain(labels).collect::<Vec<_>>().join(", ");
        format!("select {select}\nfrom {tn} t{joins_sql}\nwhere t.tenant_id = $1 and t.{pkn} = $2\n")
    } else {
        format!("select {cols} from {tn} where tenant_id = $1 and {pkn} = $2\n")
    };
    out.push((format!("apis/{tn}/get/query.sql"), get_sql));
    out.push((
        format!("apis/{tn}/get/mod.rs"),
        format!(
            "use super::{view};\nuse fw_core::api;\nuse validator::Validate;\n\n\
#[derive(serde::Deserialize, Validate)]\npub struct {e}Id {{\n    {pki}: {pkt},\n}}\n\n\
api! {{\n    name: get_{s}, route: GET \"/{tn}/{{{pkn}}}\", permission: \"{read}\",\n    \
input: {e}Id, output: {view}, sql: \"src/apis/{tn}/get/query.sql\",\n    \
params: [ctx.tenant_id, input.{pki}], fetch: optional,\n}}\n"
        ),
    ));

    // update
    let sets = if upd.is_empty() {
        format!("{pkn} = {pkn}")
    } else {
        upd.iter()
            .enumerate()
            .map(|(i, c)| {
                let p = i + 3;
                if c.has_default && !c.nullable {
                    format!("{n} = coalesce(${p}, {n})", n = c.name)
                } else {
                    format!("{n} = ${p}", n = c.name)
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let upd_params: String = std::iter::once("ctx.tenant_id".to_owned())
        .chain(std::iter::once(format!("input.{pki}")))
        .chain(upd.iter().map(|c| format!("input.{}", c.ident())))
        .collect::<Vec<_>>()
        .join(", ");
    out.push((
        format!("apis/{tn}/update/query.sql"),
        format!("update {tn} set {sets}\nwhere tenant_id = $1 and {pkn} = $2\nreturning {cols}\n"),
    ));
    out.push((
        format!("apis/{tn}/update/mod.rs"),
        format!(
            "use super::{e};\nuse fw_core::api;\nuse validator::Validate;\n\n\
#[derive(serde::Deserialize, Validate)]\npub struct {e}Change {{\n    {pki}: {pkt},\n{}}}\n\n\
api! {{\n    name: update_{s}, route: PUT \"/{tn}/{{{pkn}}}\", permission: \"{write}\",\n    \
input: {e}Change, output: {e}, sql: \"src/apis/{tn}/update/query.sql\",\n    \
params: [{upd_params}], fetch: optional,\n}}\n",
            fields(&upd, true)?
        ),
    ));

    // delete
    out.push((
        format!("apis/{tn}/delete/query.sql"),
        format!("delete from {tn} where tenant_id = $1 and {pkn} = $2\nreturning {cols}\n"),
    ));
    out.push((
        format!("apis/{tn}/delete/mod.rs"),
        format!(
            "use super::{e};\nuse fw_core::api;\nuse validator::Validate;\n\n\
#[derive(serde::Deserialize, Validate)]\npub struct {e}Id {{\n    {pki}: {pkt},\n}}\n\n\
api! {{\n    name: delete_{s}, route: DELETE \"/{tn}/{{{pkn}}}\", permission: \"{write}\",\n    \
input: {e}Id, output: {e}, sql: \"src/apis/{tn}/delete/query.sql\",\n    \
params: [ctx.tenant_id, input.{pki}], fetch: optional,\n}}\n"
        ),
    ));

    // list
    let mut list_cols: Vec<String> = all_names.iter().map(|n| format!("\"{n}\"")).collect();
    let list_sql = if joined {
        list_cols.extend(t.joins.iter().map(|j| format!("\"{}\"", j.alias())));
        let own = all_names.iter().map(|n| format!("t.{n}"));
        let labels = t.joins.iter().enumerate().map(|(i, j)| j.select(i, &j.alias()));
        let select = own.chain(labels).collect::<Vec<_>>().join(", ");
        format!("select {select}\nfrom {tn} t{joins_sql}\nwhere t.tenant_id = $1\n")
    } else {
        format!("select {cols} from {tn} where tenant_id = $1\n")
    };
    out.push((format!("apis/{tn}/list/query.sql"), list_sql));
    out.push((
        format!("apis/{tn}/list/mod.rs"),
        format!(
            "use axum::extract::State;\nuse fw_core::list::{{ListInput, ListSpec}};\nuse fw_core::{{Access, App, Incoming, Reply, Result}};\n\n\
const ROWS: ListSpec = ListSpec {{\n    base: include_str!(\"query.sql\"),\n    columns: &[{}],\n}};\n\n\
pub async fn list(State(app): State<App>, req: Incoming) -> Result<Reply> {{\n    \
let ctx = fw_core::authorise(&app, &req, Access::Permission(\"{read}\")).await?;\n    \
let input: ListInput = req.input()?;\n    \
let page = ROWS.run(&app.db(&ctx).await?, ctx.tenant_id, &input).await?;\n    \
Ok(Reply::ok(&page)?.renewed(&ctx))\n}}\n",
            list_cols.join(", ")
        ),
    ));

    // Permission grants, run by hand on the main database (no migration is written).
    let names: Vec<String> = std::iter::once(tn)
        .chain(children.iter().map(|c| c.table.name.as_str()))
        .flat_map(|n| [format!("'{n}.read'"), format!("'{n}.write'")])
        .collect();
    out.push((
        format!("apis/{tn}/permissions.sql"),
        format!(
            "insert into permissions (name) values ({}) on conflict (name) do nothing;\n\
insert into role_permissions (role_id, permission_id)\n\
select r.id, p.id from roles r join permissions p on p.name in ({})\n\
where r.name = 'admin' on conflict do nothing;\n",
            names.join("), ("),
            names.join(", ")
        ),
    ));

    out.push((
        format!("apis/{tn}/CRUD_parameters.json"),
        serde_json::to_string_pretty(&parameters(t, &public, &e))? + "\n",
    ));
    out.push((
        format!("apis/{tn}/CRUD_serverCommunication.json"),
        serde_json::to_string_pretty(&server_communication(tn, &read, &write))? + "\n",
    ));
    Ok(out)
}

fn ui_type(c: &Col) -> &'static str {
    match c.pg.as_str() {
        "bigint" | "integer" | "smallint" | "double precision" | "real" => "number",
        "boolean" => "checkbox",
        "timestamp with time zone" | "timestamp without time zone" | "date" => "dateTime",
        _ => "textField",
    }
}

fn parameters(t: &Table, public: &[&Col], entity: &str) -> Value {
    let pkn = t.pk.name.as_str();
    let mut fields = vec![json!({
        "name": pkn, "label": title(pkn), "title": "", "type": ui_type(&t.pk), "required": false,
        "hideInCreateForm": true, "hideInViewForm": true, "visible": true, "disabled": true,
        "dependancyCheck": false, "isPrefilled": false, "source": "req.query", "min": "", "max": "",
        "selectServer": false, "validations": "", "dynamicKey": pkn,
    })];
    for c in public {
        let mut field = json!({
            "name": c.name, "label": title(&c.name), "title": "", "type": ui_type(c),
            "required": !c.nullable && !c.has_default, "hideInCreateForm": c.has_default,
            "hideInViewForm": false, "visible": true, "disabled": false, "dependancyCheck": false,
            "isPrefilled": false, "source": "req.body", "min": "", "max": "", "selectServer": false,
            "validations": "",
        });
        if let Some(j) = t.joins.iter().find(|j| j.column == c.name) {
            field["selectServer"] = json!(true);
            field["selectServerUrl"] = json!(format!("/{}/dropdown?version=1.0", j.table));
        }
        fields.push(field);
    }
    let tn = &t.name;
    let mut mapper = vec![format!("{tn}.{pkn} as {tn}_{}", camel(pkn))];
    mapper.extend(
        public
            .iter()
            .map(|c| format!("{tn}.{0} as {tn}_{1}", c.name, camel(&c.name))),
    );
    json!({
        "steps": [{
            "title": format!("{tn} Info"),
            "parameters": { "fields": [{
                "name": tn, "type": "section", "title": entity, "hideInCreateForm": false, "visible": false,
                "required": false, "disabled": false, "validations": "", "dependancyCheck": false,
                "isPrefilled": false, "source": "req.body", "childFields": fields,
            }]},
            "buttons": [{ "type": "submit", "label": "Submit" }],
        }],
        "colMapper": format!("{{{}}}", mapper.join(",")),
    })
}

fn server_communication(tn: &str, read: &str, write: &str) -> Value {
    // The Flutter client appends "/<id>" itself; `compat-node` reads it back out of the query.
    let base = format!("/crud/{tn}?version=1.0");
    let by_id = base.clone();
    let form = |method: &str, mode: &str, url: &str| json!({ "parameters": "parameters", "apiUrl": url, "requestType": method, "mode": mode });
    let call = |url: &str, method: &str| json!({ "parameters": "parameters", "apiUrl": url, "apiActionType": "", "requestType": method, "reduxActionType": "" });
    json!({ "data": { "features": {
        "parameters": "parameters",
        "rowActions": { "actions": [
            { "name": "Edit", "color": "blue", "permission": write, "form": form("PUT", "edit", &by_id) },
            { "name": "Delete", "color": "red", "permission": write, "serverCommunication": call(&by_id, "DELETE") },
        ]},
        "bulkAction": { "add": { "permission": write, "form": form("POST", "create", &base) } },
        "list": { "permission": read, "serverCommunication": call(&base, "GET") },
        "pagination": { "parameters": null, "permission": true, "serverCommunication": call(&base, "GET") },
        "columnVisibility": { "permission": read },
        "export": { "permission": read },
        "filter": { "permission": read },
        "sort": { "permission": read },
        "search": { "permission": read },
    }}})
}

fn write_all(out: &Path, files: Vec<(String, String)>, force: bool) -> Res<()> {
    if !force {
        let existing: Vec<String> = files
            .iter()
            .filter(|(p, _)| p != MODULES)
            .map(|(p, _)| out.join(p))
            .filter(|p| p.exists())
            .map(|p| p.display().to_string())
            .collect();
        if !existing.is_empty() {
            return Err(format!("refusing to overwrite (pass --force): {}", existing.join(", ")).into());
        }
    }
    for (rel, body) in files {
        let path: PathBuf = out.join(&rel);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        // The module list is shared by every table generated into this folder.
        let body = match fs::read_to_string(&path) {
            Ok(old) if rel == MODULES && old.contains(&body) => old,
            Ok(old) if rel == MODULES => old + &body,
            _ => body,
        };
        fs::write(&path, body)?;
        println!("wrote {}", path.display());
    }
    Ok(())
}
