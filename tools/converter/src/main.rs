//! fw-convert: reads a Node project's `global.<Name>_object` API declarations as text (nothing is executed)
//! and writes Rust `api!` drafts in the per-API folder layout plus Postgres SQL drafts and a JSON report.
//! Every draft carries a `compile_error!` until its types, hooks and SQL are reviewed, so it cannot compile silently.
//!
//! Usage: fw-convert <node_project_dir> <out_dir> [--force]
use serde_json::json;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

type Res<T> = Result<T, Box<dyn Error>>;

const METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE"];
const NOT_HOOKS: &[&str] = &[
    "Add",
    "Update",
    "List",
    "View",
    "Delete",
    "null",
    "undefined",
    "true",
    "false",
    "async",
    "function",
    "return",
];

struct Source {
    file: String,
    orig: String,
    /// Same length as `orig`: comments blanked, string contents blanked to `_`, quotes kept.
    code: String,
}

struct Api {
    name: String,
    file: String,
    line: usize,
    method: Option<String>,
    route: Option<String>,
    route_guessed: bool,
    permission: Option<String>,
    hooks: Vec<String>,
    sql: Option<String>,
    tenant: bool,
}

fn main() -> Res<()> {
    let mut force = false;
    let mut pos = Vec::new();
    for a in std::env::args().skip(1) {
        if a == "--force" {
            force = true
        } else {
            pos.push(a)
        }
    }
    let [project, out] = pos.as_slice() else {
        return Err("usage: fw-convert <node_project_dir> <out_dir> [--force]".into());
    };
    let mut files = Vec::new();
    collect(&Path::new(project).join("Src"), Path::new(project), &mut files)?;
    let sources: Vec<Source> = files
        .iter()
        .map(|p| -> Res<Source> {
            let orig = fs::read_to_string(p)?;
            let rel = p.strip_prefix(project).unwrap_or(p).display().to_string();
            Ok(Source {
                file: rel,
                code: mask(&orig),
                orig,
            })
        })
        .collect::<Res<_>>()?;

    let mut apis = Vec::new();
    for s in &sources {
        for name in find_objects(&s.code) {
            apis.push(parse_api(&name, s, &sources)?);
        }
    }
    apis.sort_by(|a, b| a.name.cmp(&b.name));
    let files = generate(&apis);
    write_all(Path::new(out), files, force)?;
    print_summary(&apis);
    Ok(())
}

fn collect(dir: &Path, root: &Path, out: &mut Vec<PathBuf>) -> Res<()> {
    if !dir.is_dir() {
        return Err(format!("{} has no Src folder", root.display()).into());
    }
    for entry in fs::read_dir(dir)? {
        let p = entry?.path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n == "node_modules") {
                continue;
            }
            collect(&p, root, out)?;
        } else if p.extension().is_some_and(|e| e == "js") {
            out.push(p);
        }
    }
    Ok(())
}

/// Blanks comments and string contents so brace matching and keyword search never see them.
fn mask(src: &str) -> String {
    let b = src.as_bytes();
    let mut out = b.to_vec();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    out[i] = b' ';
                    i += 1
                }
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                while i < b.len() && !(b[i] == b'*' && b.get(i + 1) == Some(&b'/')) {
                    if b[i] != b'\n' {
                        out[i] = b' '
                    }
                    i += 1;
                }
                for byte in out.iter_mut().skip(i).take(2) {
                    *byte = b' '
                }
                i += 2;
            }
            q @ (b'"' | b'\'' | b'`') => {
                i += 1;
                while i < b.len() && b[i] != q {
                    if b[i] == b'\\' && i + 1 < b.len() {
                        out[i] = b'_';
                        out[i + 1] = if b[i + 1] == b'\n' { b'\n' } else { b'_' };
                        i += 2;
                        continue;
                    }
                    if b[i] != b'\n' {
                        out[i] = b'_'
                    }
                    i += 1;
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    String::from_utf8(out).unwrap_or_default()
}

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$'
}

/// Names `Name` from every `global.Name_object = {`.
fn find_objects(code: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut from = 0;
    while let Some(off) = code[from..].find("_object") {
        let at = from + off;
        from = at + 7;
        let head = &code[..at];
        let Some(start) = head.rfind("global.") else { continue };
        let name = &head[start + 7..];
        if name.is_empty() || !name.bytes().all(is_ident) {
            continue;
        }
        let rest = code[at + 7..].trim_start();
        if let Some(rest) = rest.strip_prefix('=') {
            if rest.trim_start().starts_with('{') {
                names.push(name.to_owned());
            }
        }
    }
    names
}

/// Index of the bracket closing the one at `open`, on masked code.
fn close_of(code: &str, open: usize) -> Option<usize> {
    let b = code.as_bytes();
    let mut depth = 0i32;
    for (i, &c) in b.iter().enumerate().skip(open) {
        match c {
            b'{' | b'[' | b'(' => depth += 1,
            b'}' | b']' | b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Whole-word `key :` lookup; returns the value text (original) of that property.
fn value_of<'a>(src: &'a Source, body: (usize, usize), key: &str) -> Option<&'a str> {
    let code = &src.code[body.0..body.1];
    let b = code.as_bytes();
    let mut from = 0;
    while let Some(off) = code[from..].find(key) {
        let at = from + off;
        from = at + key.len();
        let before_ok = at == 0 || !is_ident(b[at - 1]);
        let after = code[from..].trim_start();
        if !before_ok || !after.starts_with(':') || (from < b.len() && is_ident(b[from])) {
            continue;
        }
        let mut s = from + (code[from..].len() - after.len()) + 1;
        while s < code.len() && b[s].is_ascii_whitespace() {
            s += 1
        }
        let e = if s < code.len() && matches!(b[s], b'{' | b'[' | b'(') {
            close_of(code, s).map(|c| c + 1).unwrap_or(code.len())
        } else {
            let mut e = s;
            while e < code.len() && !matches!(b[e], b',' | b'\n' | b'}') {
                e += 1
            }
            e
        };
        return Some(&src.orig[body.0 + s..body.0 + e]);
    }
    None
}

/// Identifiers in a value that name hook functions (inline functions also count).
fn hook_names(value: &str) -> Vec<String> {
    if value.contains("=>") || value.contains("function") {
        return vec![value.split_whitespace().collect::<Vec<_>>().join(" ")];
    }
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in value.chars().chain(std::iter::once(' ')) {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '$' {
            cur.push(ch);
        } else {
            if !cur.is_empty() && !NOT_HOOKS.contains(&cur.as_str()) && !cur.chars().all(|c| c.is_ascii_digit()) {
                out.push(cur.clone());
            }
            cur.clear();
        }
    }
    out
}

fn first_literal(value: &str) -> Option<String> {
    let start = value.find(['"', '\''])?;
    let quote = value.as_bytes()[start] as char;
    let rest = &value[start + 1..];
    let end = rest.find(quote)?;
    Some(rest[..end].to_owned()).filter(|s| !s.is_empty())
}

fn string_literals(src: &Source, span: (usize, usize)) -> Vec<String> {
    let code = &src.code.as_bytes()[span.0..span.1];
    let mut out = Vec::new();
    let mut i = 0;
    while i < code.len() {
        if matches!(code[i], b'"' | b'\'' | b'`') {
            let q = code[i];
            let start = i + 1;
            i += 1;
            while i < code.len() && code[i] != q {
                i += 1
            }
            out.push(src.orig[span.0 + start..span.0 + i].to_owned());
        }
        i += 1;
    }
    out
}

fn line_of(src: &Source, offset: usize) -> usize {
    src.orig[..offset].matches('\n').count() + 1
}

fn parse_api(name: &str, src: &Source, all: &[Source]) -> Res<Api> {
    let marker = format!("global.{name}_object");
    let at = src.code.find(&marker).ok_or("object vanished")?;
    let open = at + src.code[at..].find('{').unwrap_or(0);
    let close = close_of(&src.code, open).unwrap_or(src.code.len() - 1);
    let body = (open, close + 1);

    let method = value_of(src, body, "requestMethod").and_then(|v| {
        METHODS
            .iter()
            .find(|m| v.contains(&format!("\"{m}\"")) || v.contains(&format!("'{m}'")))
            .map(|m| m.to_string())
    });
    // Plain string, or the first literal of a `{ Add: "..." }` map. Anything else is not a static permission.
    let permission = value_of(src, body, "permission").and_then(first_literal);

    let mut hooks = Vec::new();
    for key in ["preProcessFunctions", "preProcessFunction", "postProcessFunction"] {
        if let Some(v) = value_of(src, body, key) {
            hooks.extend(hook_names(v).into_iter().map(|h| format!("{key}: {h}")));
        }
    }
    if let Some(v) = value_of(src, body, "callbackFunction") {
        if v.trim() != "null" {
            hooks.push(format!("callbackFunction: {}", v.trim()))
        }
    }
    if let Some(v) = value_of(src, body, "payloadFunction") {
        hooks.extend(hook_names(v).into_iter().map(|h| format!("payloadFunction: {h}")));
    }

    let sql = string_literals(src, body)
        .into_iter()
        .find(|s| {
            let t = s.trim_start().to_ascii_lowercase();
            ["select ", "insert ", "update ", "delete ", "with "]
                .iter()
                .any(|k| t.starts_with(k))
        })
        .map(|s| s.trim().to_owned());
    let tenant = sql
        .as_deref()
        .is_some_and(|s| s.to_ascii_lowercase().contains("tenant"));

    // Route: a comment in any file that names this object, e.g. `// Route: POST /api/x → global.Name_object`.
    let mut route = None;
    'outer: for s in all {
        for line in s.orig.lines() {
            if line.contains(&marker) && !line.contains('=') {
                let m = line
                    .split_whitespace()
                    .find(|t| METHODS.contains(&t.trim_matches(|c: char| !c.is_ascii_alphabetic())));
                let p = line.split_whitespace().find(|t| t.starts_with('/'));
                if let (Some(m), Some(p)) = (m, p) {
                    route = Some((
                        m.trim_matches(|c: char| !c.is_ascii_alphabetic()).to_owned(),
                        p.to_owned(),
                    ));
                    break 'outer;
                }
            }
        }
    }
    let method_final = route.as_ref().map(|r| r.0.clone()).or(method.clone());
    let (route_path, route_guessed) = match &route {
        Some((_, p)) => (Some(p.replace(':', "").replace("/:", "/")), false),
        None => (Some(format!("/{}", kebab(name))), true),
    };
    Ok(Api {
        name: name.to_owned(),
        file: src.file.clone(),
        line: line_of(src, at),
        method: method_final,
        route: route_path,
        route_guessed,
        permission,
        hooks,
        sql,
        tenant,
    })
}

fn kebab(name: &str) -> String {
    let mut s = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            s.push('-')
        }
        s.push(c.to_ascii_lowercase());
    }
    s
}

fn snake(name: &str) -> String {
    kebab(name).replace('-', "_")
}

fn op_of(api: &Api) -> String {
    let route = api.route.as_deref().unwrap_or("");
    let dynamic = route.contains('{');
    match api.method.as_deref() {
        Some("GET") if dynamic => "get".into(),
        Some("GET") => "list".into(),
        Some("POST") => "add".into(),
        Some("PUT") | Some("PATCH") => "update".into(),
        Some("DELETE") => "delete".into(),
        _ => "unknown".into(),
    }
}

struct Flags {
    hooks: bool,
    manual_sql: bool,
    tenant: bool,
    route: bool,
    method: bool,
}

fn flags(api: &Api) -> Flags {
    Flags {
        hooks: !api.hooks.is_empty(),
        manual_sql: api.sql.is_none(),
        tenant: api.sql.is_some() && !api.tenant,
        route: api.route_guessed,
        method: api.method.is_none(),
    }
}

fn generate(apis: &[Api]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut resources: Vec<(String, Vec<(String, String)>)> = Vec::new();
    let mut report = Vec::new();
    for api in apis {
        let res = snake(&api.name);
        let base_op = op_of(api);
        let entry = match resources.iter_mut().find(|(r, _)| *r == res) {
            Some(e) => e,
            None => {
                resources.push((res.clone(), Vec::new()));
                resources.last_mut().unwrap_or_else(|| unreachable!())
            }
        };
        let mut op = base_op.clone();
        let mut n = 2;
        while entry.1.iter().any(|(o, _)| *o == op) {
            op = format!("{base_op}_{n}");
            n += 1;
        }
        let fn_name = format!("{op}_{res}");
        entry.1.push((op.clone(), fn_name.clone()));

        let f = flags(api);
        let mut problems = Vec::new();
        if f.hooks {
            problems.push(format!("hooks rewritten: {}", api.hooks.join(", ")))
        }
        if f.manual_sql {
            problems.push("manual SQL (no query literal in Node source)".into())
        }
        if f.tenant {
            problems.push("needs tenant filter".into())
        }
        if f.route {
            problems.push("route guessed from name".into())
        }
        if f.method {
            problems.push("HTTP method unknown".into())
        }
        problems.push("input/output types are TODO".into());
        let fetch = match op.as_str() {
            "list" => "all",
            "add" => "one",
            _ => "optional",
        };
        let route_line = api.route.clone().unwrap_or_default();
        let method = api.method.clone().unwrap_or_else(|| "POST".into());
        let access = match &api.permission {
            Some(p) => format!("permission: \"{p}\""),
            None => "auth: session".into(),
        };
        let base = format!("src/apis/{res}/{op}");
        let ty = format!("{}Input", api.name);
        let out_ty = format!("{}Output", api.name);
        let mut hooks_note = String::new();
        for h in &api.hooks {
            hooks_note += &format!("// TODO hook, rewrite in Rust: {h}\n");
        }
        let sql_text = match &api.sql {
            Some(s) => format!(
                "-- fw-convert draft from {}:{}. Check $n placeholders and the tenant filter.\n{}\n",
                api.file, api.line, s
            ),
            None => format!("-- MANUAL SQL: no query literal found in {}:{}\n", api.file, api.line),
        };
        out.push((format!("apis/{res}/{op}/query.sql"), sql_text));
        let guard = problems.join("; ");
        out.push((
            format!("apis/{res}/{op}/mod.rs"),
            format!(
                "// fw-convert draft from global.{name}_object ({file}:{line}). Not compilable until reviewed.\n\
use fw_core::api;\nuse validator::Validate;\n\n\
{hooks_note}\
#[derive(serde::Deserialize, Validate)]\npub struct {ty} {{\n    // TODO: fields from the Node `parameters` definition\n}}\n\n\
#[derive(serde::Serialize)]\npub struct {out_ty} {{\n    // TODO: fields from the Node response\n}}\n\n\
compile_error!(\"fw-convert {name}: {guard_escaped}. Fix, then delete this line.\");\n\n\
api! {{\n    name: {fn_name}, route: {method} \"{route_line}\", {access},\n    \
input: {ty}, output: {out_ty}, sql: \"{base}/query.sql\",\n    \
params: [ctx.tenant_id], fetch: {fetch},\n}}\n",
                name = api.name,
                file = api.file,
                line = api.line,
                guard_escaped = guard.replace('"', "'"),
            ),
        ));
        report.push(json!({
            "api": api.name,
            "source": format!("{}:{}", api.file, api.line),
            "method": api.method,
            "route": route_line,
            "route_guessed": api.route_guessed,
            "permission": api.permission,
            "resource": res,
            "operation": op,
            "converted": !f.hooks && !f.manual_sql && !f.tenant && !f.route && !f.method,
            "needs_hooks_rewritten": f.hooks,
            "needs_manual_sql": f.manual_sql,
            "needs_tenant_filter": f.tenant,
            "notes": problems,
        }));
    }
    for (res, ops) in &resources {
        let mut body = String::from("//! Generated by fw-convert: one folder per API. Review each draft before use.\n");
        for (op, _) in ops {
            body += &format!("pub mod {op};\n")
        }
        body += "\nuse fw_core::Route;\n\npub fn routes() -> Vec<Route> {\n    vec![\n";
        for (op, f) in ops {
            body += &format!("        {op}::{f}(),\n")
        }
        body += "    ]\n}\n";
        out.push((format!("apis/{res}/mod.rs"), body));
    }
    let mut root: Vec<String> = resources.iter().map(|(r, _)| format!("pub mod {r};")).collect();
    root.sort();
    out.push(("apis/mod.rs".into(), root.join("\n") + "\n"));
    out.push((
        "convert-report.json".into(),
        serde_json::to_string_pretty(&report).unwrap_or_default() + "\n",
    ));
    out
}

fn print_summary(apis: &[Api]) {
    let mut converted = 0;
    for api in apis {
        let f = flags(api);
        let ok = !f.hooks && !f.manual_sql && !f.tenant && !f.route && !f.method;
        if ok {
            converted += 1
        }
        println!(
            "{:<4} {:<40} hooks={} manual_sql={} tenant={} route_guessed={}",
            if ok { "ok" } else { "todo" },
            api.name,
            f.hooks,
            f.manual_sql,
            f.tenant,
            f.route
        );
    }
    println!(
        "{} APIs: {} clean drafts, {} need work (all drafts still need typed input/output)",
        apis.len(),
        converted,
        apis.len() - converted
    );
}

fn write_all(out: &Path, files: Vec<(String, String)>, force: bool) -> Res<()> {
    if !force {
        let existing: Vec<String> = files
            .iter()
            .map(|(p, _)| out.join(p))
            .filter(|p| p.exists())
            .map(|p| p.display().to_string())
            .collect();
        if !existing.is_empty() {
            return Err(format!("refusing to overwrite (pass --force): {}", existing.join(", ")).into());
        }
    }
    for (rel, body) in files {
        let path = out.join(&rel);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(&path, body)?;
    }
    Ok(())
}
