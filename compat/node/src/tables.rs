//! The framework tables the Node-era client edits: their native path and its column names.
use serde_json::{json, Map, Value};

pub struct Table {
    /// The name in `/crud/<name>`.
    name: &'static str,
    pub path: &'static str,
    /// The client prefixes its keys with this, e.g. `roles_roleName`.
    prefix: &'static str,
    /// The native column a row's `id` is.
    pub key: &'static str,
    /// (client key, native column)
    fields: &'static [(&'static str, &'static str)],
}

const fn table(
    name: &'static str,
    path: &'static str,
    prefix: &'static str,
    key: &'static str,
    fields: &'static [(&'static str, &'static str)],
) -> Table {
    Table {
        name,
        path,
        prefix,
        key,
        fields,
    }
}

static TABLES: [Table; 6] = [
    table(
        "users",
        "/admin/users",
        "users",
        "id",
        &[
            ("users_email", "email"),
            ("users_phoneNo", "phone"),
            // Both parts are one column here; sorting and filtering use the full name.
            ("users_firstName", "full_name"),
            ("users_lastName", "full_name"),
        ],
    ),
    table("roles", "/admin/roles", "roles", "id", &[("roles_roleName", "name")]),
    table(
        "permissions",
        "/admin/permissions",
        "permissions",
        "id",
        &[("permissions_permissionName", "name")],
    ),
    table(
        "permission_groups",
        "/admin/permission-groups",
        "permissionGroups",
        "group_name",
        &[("permissionGroups_groupName", "group_name")],
    ),
    table(
        "departments",
        "/admin/departments",
        "departments",
        "id",
        &[("departments_departmentName", "name")],
    ),
    table(
        "designations",
        "/admin/designations",
        "designations",
        "id",
        &[
            ("designations_designationName", "name"),
            ("designations_seniorDesignationId", "senior_id"),
        ],
    ),
];

impl Table {
    pub fn named(name: &str) -> Option<&'static Table> {
        TABLES.iter().find(|t| t.name == name)
    }

    /// The native name of a column the client sorts or filters by.
    pub fn column<'a>(&self, client: &'a str) -> &'a str {
        if client == "id" {
            return self.key;
        }
        self.fields
            .iter()
            .find(|(theirs, _)| *theirs == client)
            .map_or(client, |(_, ours)| ours)
    }

    /// A form's fields under the native names. Blank fields are left out.
    pub fn input(&self, body: &Map<String, Value>) -> Map<String, Value> {
        let text = |key: &str| body.get(key).and_then(Value::as_str).filter(|v| !v.trim().is_empty());
        let mut out = Map::new();
        for (theirs, ours) in self.fields {
            match body.get(*theirs) {
                Some(Value::String(v)) if v.trim().is_empty() => {}
                Some(v) if *ours != "full_name" => {
                    // Number fields may arrive as text.
                    let number = v
                        .as_str()
                        .filter(|_| ours.ends_with("_id"))
                        .and_then(|v| v.parse::<i64>().ok());
                    out.insert((*ours).to_owned(), number.map_or_else(|| v.clone(), Value::from));
                }
                _ => {}
            }
        }
        if self.name == "users" {
            let full: Vec<&str> = ["users_firstName", "users_lastName"]
                .iter()
                .filter_map(|k| text(k))
                .collect();
            if !full.is_empty() {
                out.insert("full_name".into(), full.join(" ").into());
            }
            if let Some(status) = text("users_status") {
                out.insert("active".into(), (status == "active").into());
            }
        }
        // The group's name is its own key.
        if self.name == "permission_groups" {
            if let Some(name) = out.remove("group_name") {
                out.insert("name".into(), name);
            }
        }
        out
    }

    /// A native row with the keys the client reads.
    pub fn row(&self, row: &Value) -> Value {
        let id = row[self.key].clone();
        let id_key = format!("{}_{}Id", self.prefix, self.prefix.trim_end_matches('s'));
        let mut out = json!({ "id": id, id_key: id });
        for (theirs, ours) in self.fields {
            out[*theirs] = row[*ours].clone();
        }
        if self.name == "users" {
            let full = row["full_name"].as_str().unwrap_or_default();
            let (first, last) = full.split_once(' ').unwrap_or((full, ""));
            out["users_firstName"] = first.into();
            out["users_lastName"] = last.into();
            out["users_status"] = if row["active"] == json!(false) {
                "inactive"
            } else {
                "active"
            }
            .into();
        }
        out
    }
}
