//! The list builder: ranges, IN, commas in values, fetch-all, and its plan on a 10k-row join.
use fw_core::list::{ListInput, ListSpec};
use fw_core::sqlx;
use fw_testkit::Env;

const SPEC: ListSpec = ListSpec {
    base: "select i.id, i.name, i.price_cents, i.created_at, t.name as tenant
           from items i join tenants t on t.id = i.tenant_id where i.tenant_id = $1",
    columns: &["id", "name", "price_cents", "created_at", "tenant"],
};

async fn env() -> Env {
    let env = Env::new().await;
    env.sql(
        "insert into items (tenant_id, name, price_cents) select 1, 'item ' || g, g from generate_series(1, 10000) g;
         insert into items (tenant_id, name, price_cents) values (1, 'nuts, bolts | screws', 0), (2, 'theirs', 5);
         analyze",
    )
    .await;
    env
}

fn filter(text: &str) -> ListInput {
    ListInput {
        filter: Some(text.into()),
        ..ListInput::default()
    }
}

#[tokio::test]
async fn filters_compare_in_the_columns_own_type() {
    let env = env().await;
    let run = |input: ListInput| {
        let db = env.app.main.clone();
        async move { SPEC.run(&db, 1, &input).await }
    };
    for (text, total) in [
        ("price_cents>=9,price_cents<11", 2),
        ("price_cents>9998", 2),
        ("id:1|2|3", 3),
        ("name:nuts\\, bolts \\| screws", 1),
        ("price_cents!=0", 10000),
        ("created_at>=2000-01-01", 10001),
    ] {
        let page = run(filter(text)).await.expect(text);
        assert_eq!(page["total"], total, "{text}");
    }
    let bad = run(filter("price_cents>abc")).await.expect_err("not a number");
    assert_eq!(bad.status(), 400, "{bad}");

    let past = run(ListInput {
        page: Some(999),
        ..ListInput::default()
    })
    .await
    .unwrap();
    assert_eq!(past["total"], 10001, "the total survives a page past the end");
    let all = run(ListInput {
        all: Some(true),
        ..ListInput::default()
    })
    .await
    .unwrap();
    assert_eq!(all["rows"].as_array().unwrap().len(), 10000);
    assert_eq!(
        (all["total"].as_i64(), all["truncated"].as_bool()),
        (Some(10001), Some(true))
    );
}

#[tokio::test]
async fn explain_a_page_of_the_join() {
    let env = env().await;
    let input = ListInput {
        sort_by: Some("id".into()),
        ..ListInput::default()
    };
    let plan = SPEC.explain(&env.app.main, 1, &input).await.unwrap();
    println!("{plan}");
    // Before: the same page with count(*) over() and row_to_json over every row.
    let old: Vec<String> = sqlx::query_scalar(&format!(
        "explain analyze select row_to_json(t), count(*) over() from ({}) t order by t.id limit 100",
        SPEC.base.replace("$1", "1")
    ))
    .fetch_all(&env.app.main)
    .await
    .unwrap();
    println!("OLD\n{}", old.join("\n"));
    assert!(!plan.contains("WindowAgg"), "{plan}");
}
