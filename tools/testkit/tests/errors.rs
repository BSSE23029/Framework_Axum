//! Constraint violations answer with clear 4xx errors that never echo the offending value.
use fw_core::{sqlx, validators, Error};
use fw_testkit::Env;

#[tokio::test]
async fn constraint_violations_are_client_errors() {
    let env = Env::new().await;
    for (sql, status, message) in [
        (
            "insert into tenants (name) values ('second')",
            409,
            "name already exists",
        ),
        (
            "insert into items (tenant_id, name) values (999, 'x')",
            400,
            "tenant_id does not refer to an existing record",
        ),
        ("delete from tenants where id = 1", 409, "id is still in use"),
        ("insert into items (tenant_id) values (1)", 400, "name is required"),
        (
            "insert into transactions (tenant_id, user_id, plan_id, reference, gateway, amount_cents, currency, status)
          values (1, 1, 1, 'r', 'g', -1, 'PKR', 'paid')",
            400,
            "value is not allowed",
        ),
        ("select 'x'::int", 400, "invalid value"),
    ] {
        if sql.starts_with("delete") {
            env.sql("insert into items (tenant_id, name) values (1, 'keeps the tenant')")
                .await;
        }
        let error: Error = sqlx::query(sql).execute(&env.app.main).await.expect_err(sql).into();
        assert_eq!(
            (error.status().as_u16(), error.to_string().as_str()),
            (status, message),
            "{sql}"
        );
    }
}

#[test]
fn reusable_validators() {
    assert!(validators::not_blank("a").is_ok() && validators::not_blank("  ").is_err());
    assert!(validators::phone("+923001234567").is_ok() && validators::phone("0300-abc").is_err());
    assert!(validators::currency("PKR").is_ok() && validators::currency("pkr").is_err());
    assert!(validators::slug("a-b_2").is_ok() && validators::slug("A b").is_err());
}
