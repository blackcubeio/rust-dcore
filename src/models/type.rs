//! The type of an element: the route of its handler.

use chrono::NaiveDateTime;
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

use crate::entity::{DcoreEntity, dated_model, dcore_table};

dcore_table!("types");

#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(rename_all = "camelCase")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub name: String,
    pub handler: Option<String>,
    pub content_allowed: bool,
    pub tag_allowed: bool,
    pub date_create: NaiveDateTime,
    pub date_update: Option<NaiveDateTime>,
    /// Whether the language of an element of this type is left out of the request.
    pub no_language: bool,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

dated_model!();

impl DcoreEntity for Entity {
    fn date_update_column() -> Column {
        Column::DateUpdate
    }
}
