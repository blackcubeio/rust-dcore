//! What a visitor reads is kept until a row of its table is written; what the administration reads is not.

mod support;

use std::sync::Arc;

use blackcube_dcore::models::slug;
use blackcube_dcore::{Dcore, DcoreConfiguration, MemoryCache, Preview, PreviewData, Records};
use sea_orm::ColumnTrait;
use serde_json::{Value, json};
use support::{dcore, execute, fixture, insert_rows};

async fn path(records: &Records) -> Option<String> {
    let slug = records
        .query::<slug::Entity>()
        .filter(slug::Column::Id.eq(1))
        .one()
        .await
        .expect("a slug");

    slug.map(|slug| slug.path)
}

async fn paths(records: &Records) -> Vec<String> {
    let slugs = records.query::<slug::Entity>().all().await.expect("the slugs");

    slugs.into_iter().map(|slug| slug.path).collect()
}

#[tokio::test]
async fn what_a_visitor_reads_is_kept_until_the_table_is_written() {
    let (uncached, _guard) = dcore().await;
    let database = uncached.database().clone();
    let dcore = Dcore::new(DcoreConfiguration::new(database.clone()).with_cache(Arc::new(MemoryCache::new(100))));
    let row = json!({"id": 1, "path": "a", "active": 1, "dateCreate": "2026-01-01 00:00:00", "dateUpdate": "2026-01-01 00:00:00"});

    // The absence of a row is not kept
    assert_eq!(path(&dcore.scope(None).entities()).await, None);
    insert_rows(&database, "slugs", &[row]).await;
    assert_eq!(path(&dcore.scope(None).entities()).await.as_deref(), Some("a"));
    assert_eq!(paths(&dcore.scope(None).entities()).await, ["a"]);

    // Written behind the back of the CMS: the date of the table did not change
    execute(&database, "UPDATE `rustDcore_slugs` SET `path` = 'b'").await;
    assert_eq!(path(&dcore.scope(None).entities()).await.as_deref(), Some("a"));
    assert_eq!(paths(&dcore.scope(None).entities()).await, ["a"]);
    assert_eq!(path(&dcore.scope(None).models()).await.as_deref(), Some("b"));
    assert_eq!(path(&uncached.scope(None).entities()).await.as_deref(), Some("b"));

    // Written: a request that already read the date of the table keeps it, unless it is told to forget it
    let scope = dcore.scope(None);
    assert_eq!(path(&scope.entities()).await.as_deref(), Some("a"));
    execute(
        &database,
        "UPDATE `rustDcore_slugs` SET `path` = 'c', `dateUpdate` = '2026-01-02 00:00:00'",
    )
    .await;
    assert_eq!(path(&scope.entities()).await.as_deref(), Some("a"));
    assert_eq!(path(&dcore.scope(None).entities()).await.as_deref(), Some("c"));
    scope.forget_table_updates().await;
    assert_eq!(path(&scope.entities()).await.as_deref(), Some("c"));
    assert_eq!(paths(&scope.entities()).await, ["c"]);
}

#[test]
fn the_preview_reads_its_state_as_the_php_does() {
    let measured: Value = fixture("php-foundation.json");

    for case in measured["preview"].as_array().expect("the cases") {
        let data = case["data"].as_object().map(|data| PreviewData {
            active: data.get("active").cloned(),
            simulate_date: data.get("simulateDate").and_then(Value::as_str).map(str::to_owned),
        });
        let preview = Preview::new(data.as_ref());

        assert_eq!(json!(preview.is_active()), case["active"][0], "{}", case["name"]);
        assert_eq!(json!(preview.simulate_date()), case["simulateDate"], "{}", case["name"]);
    }
}
