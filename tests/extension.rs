//! A table of the application, read with the scopes and the cache of the CMS: the example of `llm-doc/extension.md`.

mod support;

use blackcube_dcore::DcoreEntity;
use chrono::NaiveDateTime;
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};
use support::{dcore, execute};

#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "rustDcore_products", rename_all = "camelCase")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub name: String,
    pub active: bool,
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
}

#[tokio::test]
async fn a_table_of_the_application_has_the_scopes() {
    let (dcore, _guard) = dcore().await;

    execute(
        dcore.database(),
        "DROP TABLE IF EXISTS `rustDcore_products`;
         CREATE TABLE `rustDcore_products` (`id` BIGINT PRIMARY KEY, `name` VARCHAR(190) NOT NULL, `active` TINYINT(1) NOT NULL, `dateUpdate` DATETIME NULL);
         INSERT INTO `rustDcore_products` VALUES (1, 'Shown', 1, NOW()), (2, 'Hidden', 0, NOW())",
    )
    .await;
    let scope = dcore.scope(None);
    let shown = scope.entities().query::<Entity>().all().await.expect("the products");
    let count = scope.models().query::<Entity>().count().await.expect("a count");
    execute(dcore.database(), "DROP TABLE `rustDcore_products`").await;

    assert_eq!((shown.len(), shown[0].name.as_str(), count), (1, "Shown", 2));
}
