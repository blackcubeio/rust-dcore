//! The JSON Schema of the free properties of an element.

use chrono::NaiveDateTime;
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

use crate::entity::{DcoreEntity, dcore_table};

dcore_table!("elasticSchemas");

#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(rename_all = "camelCase")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub name: String,
    #[sea_orm(column_type = "Text")]
    pub schema: Option<String>,
    #[sea_orm(column_type = "Text")]
    pub md_mapping: Option<String>,
    pub view: Option<String>,
    pub kind: String,
    pub builtin: bool,
    pub hidden: bool,
    pub order: i32,
    pub active: bool,
    pub date_create: NaiveDateTime,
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
