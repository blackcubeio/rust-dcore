//! A content of the tree of the site.

use blackcube_hazeltree::{HazeltreeActiveModel, HazeltreeEntity};
use chrono::NaiveDateTime;
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

use crate::entity::{DcoreEntity, dcore_table, with_dates};

dcore_table!("contents");

#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(rename_all = "camelCase")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub name: Option<String>,
    pub slug_id: Option<i64>,
    pub language_id: Option<String>,
    pub translation_group_id: Option<i64>,
    pub type_id: Option<i64>,
    pub elastic_schema_id: Option<i64>,
    pub path: String,
    #[sea_orm(column_type = "Decimal(Some((25, 22)))")]
    pub left: Decimal,
    #[sea_orm(column_type = "Decimal(Some((25, 22)))")]
    pub right: Decimal,
    pub level: i32,
    pub active: bool,
    pub date_start: Option<NaiveDateTime>,
    pub date_end: Option<NaiveDateTime>,
    #[sea_orm(column_name = "_extras", column_type = "Text")]
    pub extras: Option<String>,
    pub date_create: NaiveDateTime,
    pub date_update: Option<NaiveDateTime>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

with_dates!();

#[async_trait::async_trait]
impl ActiveModelBehavior for ActiveModel {
    async fn before_save<C>(self, db: &C, insert: bool) -> Result<Self, DbErr>
    where
        C: ConnectionTrait,
    {
        dated(self, insert).before_hazeltree_save(db, insert).await
    }
}

impl HazeltreeEntity for Entity {
    fn left_column() -> Column {
        Column::Left
    }

    fn right_column() -> Column {
        Column::Right
    }

    fn path_column() -> Column {
        Column::Path
    }

    fn level_column() -> Column {
        Column::Level
    }
}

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

    fn tree_columns() -> Option<(Column, Column)> {
        Some((Column::Left, Column::Right))
    }
}
