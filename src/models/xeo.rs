//! The SEO data of a slug.

use chrono::NaiveDateTime;
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

use crate::entity::{DcoreEntity, dcore_table};

dcore_table!("xeos");

#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(rename_all = "camelCase")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub slug_id: i64,
    pub canonical_slug_id: Option<i64>,
    pub title: Option<String>,
    pub image: Option<String>,
    #[sea_orm(column_type = "Text")]
    pub description: Option<String>,
    pub noindex: Option<bool>,
    pub nofollow: Option<bool>,
    pub og: Option<bool>,
    pub og_type: Option<String>,
    pub twitter: Option<bool>,
    pub twitter_card: Option<String>,
    pub jsonld_type: Option<String>,
    pub speakable: Option<bool>,
    #[sea_orm(column_type = "Text")]
    pub keywords: Option<String>,
    pub accessible_for_free: Option<bool>,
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
