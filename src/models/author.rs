//! An author.

use chrono::NaiveDateTime;
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

use crate::entity::{DcoreEntity, dcore_table};

dcore_table!("authors");

#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(rename_all = "camelCase")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub firstname: String,
    pub lastname: String,
    pub email: Option<String>,
    pub job_title: Option<String>,
    #[sea_orm(column_type = "Text")]
    pub works_for: Option<String>,
    #[sea_orm(column_type = "Text")]
    pub knows_about: Option<String>,
    #[sea_orm(column_type = "Text")]
    pub same_as: Option<String>,
    pub url: Option<String>,
    pub image: Option<String>,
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
