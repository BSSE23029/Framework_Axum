//! Maps the Node client's URLs, list parameters and reply shapes onto the native API.
use crate::tables::Table;
use fw_core::axum::http::Method;
use serde_json::{json, Map, Value};

#[derive(Clone, Copy, PartialEq)]
pub enum Shape {
    Plain,
    List,
    One,
    Row,
    OtpSent,
    Signed,
    Choices,
}

pub struct Native {
    pub method: Method,
    pub path: String,
    pub query: String,
    pub body: Option<Value>,
    pub shape: Shape,
    /// Set for the framework tables, whose column names differ.
    pub table: Option<&'static Table>,
}

fn strings(v: Option<&String>) -> Vec<Value> {
    v.and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default()
}

fn list_query(q: &[(String, String)], table: Option<&Table>) -> String {
    let map: std::collections::HashMap<&str, &String> = q.iter().map(|(k, v)| (k.as_str(), v)).collect();
    let column = |name: &str| table.map_or_else(|| name.to_owned(), |t| t.column(name).to_owned());
    let mut out: Vec<(&str, String)> = Vec::new();
    for (theirs, ours) in [("page_no", "page"), ("page_size", "page_size")] {
        if let Some(v) = map.get(theirs).filter(|v| !v.is_empty()) {
            out.push((ours, v.to_string()));
        }
    }
    if let Some(v) = map.get("sort_by").filter(|v| !v.is_empty()) {
        out.push(("sort_by", column(v)));
    }
    if map.get("sort_order").is_some_and(|v| v.eq_ignore_ascii_case("desc")) {
        out.push(("sort_desc", "true".into()));
    }
    if let Some(term) = strings(map.get("filter_values_or").copied())
        .first()
        .and_then(Value::as_str)
    {
        out.push(("search", term.into()));
    }
    let mut filters = Vec::new();
    for (c, v) in strings(map.get("filter_columns_and").copied())
        .iter()
        .zip(strings(map.get("filter_values_and").copied()))
    {
        let Some(name) = c.as_str() else { continue };
        let name = column(name);
        // A range arrives as `{min, max}`.
        if v.is_object() {
            for (bound, operator) in [("min", ">="), ("max", "<=")] {
                if let Some(limit) = text_of(&v[bound]) {
                    filters.push(format!("{name}{operator}{}", escape(&limit)));
                }
            }
        } else if let Some(value) = text_of(&v) {
            filters.push(format!("{name}:{}", escape(&value)));
        }
    }
    if !filters.is_empty() {
        out.push(("filter", filters.join(",")));
    }
    serde_urlencoded::to_string(out).unwrap_or_default()
}

fn text_of(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => (!s.is_empty()).then(|| s.clone()),
        other => Some(other.to_string()),
    }
}

/// `,` and `|` separate filters and choices unless escaped.
fn escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace(',', "\\,").replace('|', "\\|")
}

pub fn request(method: Method, path: &str, query: &str, mut body: Map<String, Value>) -> Native {
    // Node serves everything under `/api`; the client's base URL may or may not include it.
    let path = path.strip_prefix("/api").filter(|p| p.starts_with('/')).unwrap_or(path);
    let mut q: Vec<(String, String)> = serde_urlencoded::from_str(query).unwrap_or_default();
    let get = |q: &[(String, String)], name: &str| q.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone());
    let native = |method, path: String, query, body, shape, table| Native {
        method,
        path,
        query,
        body,
        shape,
        table,
    };

    if path == "/login" {
        let verify = get(&q, "step").as_deref() == Some("2");
        let (to, shape) = if verify {
            ("verify", Shape::Signed)
        } else {
            ("request", Shape::OtpSent)
        };
        if let Some(otp) = body.remove("otp") {
            body.insert("code".into(), otp);
        }
        return native(
            Method::POST,
            format!("/auth/otp/login/{to}"),
            String::new(),
            Some(body.into()),
            shape,
            None,
        );
    }
    if let Some(name) = path.strip_suffix("/dropdown").and_then(|p| p.strip_prefix('/')) {
        if Table::named(name).is_some() {
            let to = format!("/admin/dropdowns/{name}");
            return native(Method::GET, to, String::new(), None, Shape::Choices, None);
        }
    }
    let crud = match path {
        "/custom/users/grouped/crud" => Some("users"),
        _ => path.strip_prefix("/crud/"),
    };
    let Some(name) = crud else {
        let body = (method != Method::GET).then(|| Value::from(body));
        return native(method, path.to_owned(), query.to_owned(), body, Shape::Plain, None);
    };
    // The client appends "/<id>" after "?version=1.0", so the id arrives inside `version`.
    let mut id = get(&q, "id");
    for (k, v) in &mut q {
        if k == "version" {
            if let Some((version, tail)) = v.clone().split_once('/') {
                (*v, id) = (version.to_owned(), Some(tail.to_owned()));
            }
        }
    }
    let table = Table::named(name);
    let base = table.map_or_else(|| format!("/{name}"), |t| t.path.to_owned());
    // An edit names its row in the body only.
    if method == Method::PUT && id.is_none() {
        id = body.get("id").and_then(text_of);
    }
    if let Some(table) = table {
        body = table.input(&body);
    }
    let item = |id: &str| format!("{base}/{id}");
    match (method.clone(), id) {
        // Not every framework table has a single-row API, so it is the list narrowed to the id.
        (Method::GET, Some(id)) if table.is_some() => {
            let key = table.map_or("id", |t| t.key);
            let filter = [("filter", format!("{key}:{}", escape(&id)))];
            let query = serde_urlencoded::to_string(filter).unwrap_or_default();
            native(Method::GET, base, query, None, Shape::List, table)
        }
        (Method::GET, Some(id)) => native(Method::GET, item(&id), String::new(), None, Shape::One, None),
        (Method::GET, None) => native(Method::GET, base, list_query(&q, table), None, Shape::List, table),
        (Method::PUT | Method::DELETE, Some(id)) => {
            body.remove("id");
            native(method, item(&id), String::new(), Some(body.into()), Shape::Row, table)
        }
        _ => {
            // Node has no seniority; a new role starts as junior as `member`.
            if name == "roles" && method == Method::POST {
                body.entry("seniority").or_insert(100.into());
            }
            native(method, base, String::new(), Some(body.into()), Shape::Row, table)
        }
    }
}

/// Reshapes native `data` into what the client reads.
pub fn data(shape: Shape, table: Option<&Table>, data: Value) -> Value {
    let row = |r: &Value| table.map_or_else(|| r.clone(), |t| t.row(r));
    match shape {
        Shape::Plain => data,
        Shape::Row => json!({ "return": row(&data) }),
        Shape::One => json!({ "return": [row(&data)] }),
        Shape::Choices => json!({ "return": data }),
        Shape::List => {
            let total = data["total"].clone();
            let rows: Vec<Value> = data["rows"]
                .as_array()
                .map(|rows| {
                    rows.iter()
                        .map(|r| {
                            let mut r = row(r);
                            r["table_count"] = total.clone();
                            r
                        })
                        .collect()
                })
                .unwrap_or_default();
            json!({ "return": rows })
        }
        Shape::OtpSent => json!({ "otpVerif": "OTP sent Successfully" }),
        Shape::Signed => json!({ "otpVerif": data }),
    }
}
