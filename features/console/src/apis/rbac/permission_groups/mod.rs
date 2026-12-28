//! A permission group is the `group_name` its permissions share; `general` holds the rest.
mod create;
mod delete;
mod list;
mod update;

use fw_core::{Db, Error, Result, Route};

const DEFAULT: &str = "general";

/// Puts the permissions in the group; every id must exist.
async fn fill(db: &mut Db, group: &str, ids: &[i64]) -> Result<()> {
    let moved = sqlx::query_file!("src/apis/rbac/permission_groups/create/query.sql", group, ids)
        .execute(db)
        .await?;
    match moved.rows_affected() == ids.len() as u64 {
        true => Ok(()),
        false => Err(Error::BadRequest("unknown or repeated permission id".into())),
    }
}

pub fn routes() -> Vec<Route> {
    vec![list::route(), create::route(), update::route(), delete::route()]
}
