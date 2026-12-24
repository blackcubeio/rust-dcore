//! The scopes of the visibility, the preview off, on, and on at a date. `php-scopes.json` holds the SQL the PHP sends for
//! the same scopes: it is run on the same rows, and must give the same records in the same order.

mod support;

use blackcube_dcore::models::{content, tag};
use blackcube_dcore::{Dcore, DcoreConfiguration, DcoreEntity, DcoreScope, PreviewData, ScopedQuery};
use chrono::NaiveDateTime;
use sea_orm::entity::prelude::*;
use sea_orm::{DatabaseConnection, Order};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use support::{TABLE_PREFIX, connect_in, dcore, execute, fixture, insert_rows, measured_rows, node};

const DATE: &str = "2026-02-01 08:00:00";

/// A table with neither `active`, nor language, nor dates.
mod plain {
    use super::*;

    #[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize, Deserialize)]
    #[sea_orm(table_name = "rustDcore_scopePlain", rename_all = "camelCase")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub name: String,
        pub date_update: Option<NaiveDateTime>,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}

    impl DcoreEntity for Entity {
        fn date_update_column() -> Column {
            Column::DateUpdate
        }
    }
}

/// A table with `active` and a language.
mod flagged {
    use super::*;

    #[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize, Deserialize)]
    #[sea_orm(table_name = "rustDcore_scopeDated", rename_all = "camelCase")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub name: String,
        pub active: bool,
        pub language_id: Option<String>,
        pub date_update: Option<NaiveDateTime>,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}

    impl DcoreEntity for Entity {
        fn date_update_column() -> Column {
            Column::DateUpdate
        }

        fn active_column() -> Option<Column> {
            Some(Column::Active)
        }

        fn language_column() -> Option<Column> {
            Some(Column::LanguageId)
        }
    }
}

/// The same table, whose publication window is told.
mod dated {
    use super::*;

    #[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize, Deserialize)]
    #[sea_orm(table_name = "rustDcore_scopeDated", rename_all = "camelCase")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub name: String,
        pub active: bool,
        pub language_id: Option<String>,
        pub date_start: Option<NaiveDateTime>,
        pub date_end: Option<NaiveDateTime>,
        pub date_update: Option<NaiveDateTime>,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}

    impl DcoreEntity for Entity {
        fn date_update_column() -> Column {
            Column::DateUpdate
        }

        fn active_column() -> Option<Column> {
            Some(Column::Active)
        }

        fn language_column() -> Option<Column> {
            Some(Column::LanguageId)
        }

        fn date_columns() -> Option<(Column, Column)> {
            Some((Column::DateStart, Column::DateEnd))
        }
    }
}

struct Compared {
    database: DatabaseConnection,
    scope: DcoreScope,
    measured: Value,
    mode: &'static str,
    different: Vec<String>,
    compared: usize,
}

impl Compared {
    async fn case<E>(&mut self, name: &str, scopes: impl FnOnce(ScopedQuery<E>) -> ScopedQuery<E>)
    where
        E: DcoreEntity<Model: PartialEq>,
    {
        let sql = self.measured[self.mode][name]["sql"]
            .as_str()
            .unwrap_or_else(|| panic!("{name} was not measured"));
        let sql = [
            ("nodeDcoreScopePlain", "scopePlain"),
            ("nodeDcoreScopeFlagged", "scopeDated"),
            ("nodeDcoreScopeDatedNodes", "contents"),
            ("nodeDcoreScopeDated", "scopeDated"),
            ("nodeDcoreScopeNodes", "tags"),
        ]
        .iter()
        .fold(sql.to_owned(), |sql, (from, to)| {
            sql.replace(&format!("`{from}`"), &format!("`{TABLE_PREFIX}{to}`"))
        });
        let expected = measured_rows::<E>(&self.database, &sql).await;
        let given = scopes(self.scope.models().query::<E>()).all().await.expect("the rows");

        self.compared += 1;
        if given != expected {
            self.different.push(format!(
                "{} {name}: {} rows, {} expected",
                self.mode,
                given.len(),
                expected.len()
            ));
        }
    }
}

#[tokio::test]
async fn the_scopes_give_the_rows_of_the_php() {
    let (dcore, _guard) = dcore().await;
    let mut different = Vec::new();
    let mut compared = 0;
    let previews = [
        ("off", None),
        (
            "on",
            Some(PreviewData {
                active: Some(json!(true)),
                simulate_date: None,
            }),
        ),
        (
            "simulated",
            Some(PreviewData {
                active: Some(json!(true)),
                simulate_date: Some("2026-03-01 10:00:00".into()),
            }),
        ),
    ];

    write_rows(dcore.database()).await;
    for (mode, preview) in previews {
        let mut cases = Compared {
            database: dcore.database().clone(),
            scope: dcore.scope(preview.as_ref()),
            measured: fixture("php-scopes.json"),
            mode,
            different: Vec::new(),
            compared: 0,
        };

        compare_all(&mut cases).await;
        different.extend(cases.different);
        compared += cases.compared;
    }

    assert_eq!(different, Vec::<String>::new());
    assert_eq!(compared, 3 * 36);
}

/// A day typed by an editor opens at the hour of the session: the one the application gives to the connection.
#[tokio::test]
async fn a_window_opens_at_the_time_of_the_session() {
    let (dcore, _guard) = dcore().await;

    write_rows(dcore.database()).await;
    execute(
        dcore.database(),
        &format!(
            "DELETE FROM `{TABLE_PREFIX}scopeDated`;
             INSERT INTO `{TABLE_PREFIX}scopeDated` (`id`, `name`, `active`, `dateStart`)
             VALUES (1, 'in an hour, in UTC', 1, UTC_TIMESTAMP() + INTERVAL 1 HOUR)"
        ),
    )
    .await;

    // Tokyo is nine hours ahead of UTC all year, New York four or five behind
    for (timezone, expected) in [("+00:00", 0), ("Asia/Tokyo", 1), ("America/New_York", 0)] {
        let dcore = Dcore::new(DcoreConfiguration::new(connect_in(timezone).await));
        let count = dcore
            .scope(None)
            .models()
            .query::<dated::Entity>()
            .available(true)
            .count()
            .await
            .expect("a count");

        assert_eq!(count, expected, "{timezone}");
    }
}

async fn compare_all(cases: &mut Compared) {
    cases.case::<plain::Entity>("plain", |query| query).await;
    cases
        .case::<plain::Entity>("plain active", |query| query.active(true))
        .await;
    cases
        .case::<plain::Entity>("plain language", |query| query.language("fr"))
        .await;
    cases
        .case::<plain::Entity>("plain available", |query| query.available(true))
        .await;
    cases
        .case::<plain::Entity>("plain publishable", |query| query.publishable(true))
        .await;

    cases.case::<flagged::Entity>("flagged", |query| query).await;
    cases
        .case::<flagged::Entity>("flagged active", |query| query.active(true))
        .await;
    cases
        .case::<flagged::Entity>("flagged inactive", |query| query.active(false))
        .await;
    cases
        .case::<flagged::Entity>("flagged language", |query| query.language("fr"))
        .await;
    cases
        .case::<flagged::Entity>("flagged available", |query| query.available(true))
        .await;
    cases
        .case::<flagged::Entity>("flagged unavailable", |query| query.available(false))
        .await;
    cases
        .case::<flagged::Entity>("flagged publishable", |query| query.publishable(true))
        .await;
    cases
        .case::<flagged::Entity>("flagged not publishable", |query| query.publishable(false))
        .await;
    cases
        .case::<flagged::Entity>("flagged atDate", |query| query.at_date(DATE))
        .await;

    cases
        .case::<dated::Entity>("dated available", |query| query.available(true))
        .await;
    cases
        .case::<dated::Entity>("dated unavailable", |query| query.available(false))
        .await;
    cases
        .case::<dated::Entity>("dated atDate available", |query| query.at_date(DATE).available(true))
        .await;
    cases
        .case::<dated::Entity>("dated atDate unavailable", |query| query.at_date(DATE).available(false))
        .await;
    cases
        .case::<dated::Entity>("dated available then atDate", |query| {
            query.available(true).at_date(DATE)
        })
        .await;
    cases
        .case::<dated::Entity>("dated publishable", |query| query.publishable(true))
        .await;
    cases
        .case::<dated::Entity>("dated not publishable", |query| query.publishable(false))
        .await;
    cases
        .case::<dated::Entity>("dated active language", |query| query.active(true).language("fr"))
        .await;
    cases
        .case::<dated::Entity>("dated alias available", |query| query.available(true))
        .await;
    cases
        .case::<dated::Entity>("dated available twice", |query| query.available(true).available(true))
        .await;
    cases
        .case::<dated::Entity>("dated where available", |query| {
            query
                .filter(dated::Column::Name.eq("home"))
                .available(true)
                .order_by(dated::Column::Name, Order::Asc)
        })
        .await;

    cases
        .case::<tag::Entity>("node active", |query| query.active(true))
        .await;
    cases
        .case::<tag::Entity>("node available", |query| query.available(true))
        .await;
    cases
        .case::<tag::Entity>("node publishable", |query| query.publishable(true))
        .await;
    cases
        .case::<tag::Entity>("node not publishable", |query| query.publishable(false))
        .await;

    cases
        .case::<content::Entity>("datedNode available", |query| query.available(true))
        .await;
    cases
        .case::<content::Entity>("datedNode publishable", |query| query.publishable(true))
        .await;
    cases
        .case::<content::Entity>("datedNode not publishable", |query| query.publishable(false))
        .await;
    cases
        .case::<content::Entity>("datedNode atDate publishable", |query| {
            query.at_date(DATE).publishable(true)
        })
        .await;
    cases
        .case::<content::Entity>("datedNode alias publishable", |query| query.publishable(true))
        .await;
    cases
        .case::<content::Entity>("datedNode publishable active language", |query| {
            query.publishable(true).active(true).language("fr")
        })
        .await;
    cases
        .case::<content::Entity>("datedNode publishable available", |query| {
            query.publishable(true).available(true)
        })
        .await;
}

/// Every mix of active, start and end, the dates on both sides of the ones compared: `DATE`, the one of the preview,
/// now. In the trees each mix is a root, a child of a visible root and the parent of a visible child.
async fn write_rows(database: &DatabaseConnection) {
    let created = "2026-01-01 00:00:00";
    let dates = [
        Value::Null,
        json!("2026-01-15 00:00:00"),
        json!("2026-02-15 00:00:00"),
        json!("2026-06-01 00:00:00"),
        json!("2999-01-01 00:00:00"),
    ];
    let mut mixes = Vec::new();

    for active in [1, 0] {
        for start in &dates {
            for end in &dates {
                mixes.push((active, start.clone(), end.clone()));
            }
        }
    }

    execute(
        database,
        "DROP TABLE IF EXISTS `rustDcore_scopePlain`;
         CREATE TABLE `rustDcore_scopePlain` (`id` bigint PRIMARY KEY, `name` varchar(255) NOT NULL, `dateUpdate` datetime);
         INSERT INTO `rustDcore_scopePlain` VALUES (1, 'home', NULL), (2, 'about', NULL);
         DROP TABLE IF EXISTS `rustDcore_scopeDated`;
         CREATE TABLE `rustDcore_scopeDated` (`id` bigint PRIMARY KEY, `name` varchar(255) NOT NULL, `active` bit(1) NOT NULL,
             `languageId` varchar(6), `dateStart` datetime, `dateEnd` datetime, `dateUpdate` datetime)",
    )
    .await;

    let sql = |value: &Value| value.as_str().map_or("NULL".to_owned(), |value| format!("'{value}'"));
    let language = |position: usize| ["fr", "en"][position % 2];
    let flat = mixes.iter().enumerate().map(|(position, (active, start, end))| {
        let name = ["home", "about", "contact"][position % 3];

        format!(
            "({position}, '{name}', {active}, '{}', {}, {}, NULL)",
            language(position),
            sql(start),
            sql(end)
        )
    });
    let flat = flat.collect::<Vec<String>>().join(", ");
    execute(database, &format!("INSERT INTO `rustDcore_scopeDated` VALUES {flat}")).await;

    let mut contents = vec![json!({"path": "1", "active": 1, "dateStart": null, "dateEnd": null})];
    for (position, (active, start, end)) in mixes.iter().enumerate() {
        let mix = |path: String| json!({"path": path, "active": active, "dateStart": start, "dateEnd": end});

        contents.push(mix(format!("1.{}", position + 1)));
        contents.push(mix(format!("{}", position + 2)));
        contents.push(json!({"path": format!("{}.1", position + 2), "active": 1, "dateStart": null, "dateEnd": null}));
    }
    let contents = contents.into_iter().enumerate().map(|(position, mut row)| {
        let path = row["path"].as_str().expect("a path").to_owned();

        row["languageId"] = language(position).into();
        row["name"] = format!("node {path}").into();
        row["dateCreate"] = created.into();

        node(&path, row)
    });
    let contents = contents.collect::<Vec<Value>>();
    let tags = contents.iter().cloned().map(|mut row| {
        row.as_object_mut()
            .expect("a row")
            .retain(|column, _| column != "dateStart" && column != "dateEnd");

        row
    });
    let tags = tags.collect::<Vec<Value>>();

    insert_rows(database, "contents", &contents).await;
    insert_rows(database, "tags", &tags).await;
}
