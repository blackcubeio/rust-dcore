//! What dcore needs to know of a table: its prefix and the columns the visibility is read from.

use std::collections::HashMap;
use std::sync::{LazyLock, OnceLock, RwLock};

use chrono::{NaiveDateTime, SubsecRound, Utc};
use sea_orm::{EntityTrait, QueryOrder, Select};
use serde::Serialize;
use serde::de::DeserializeOwned;

static TABLE_PREFIX: OnceLock<String> = OnceLock::new();

static TABLE_NAMES: LazyLock<RwLock<HashMap<&'static str, &'static str>>> = LazyLock::new(RwLock::default);

/// Gives the prefix of the tables of the site (`DB_TABLE_PREFIX`), once, before the first query. A process works on one
/// prefix: `false` when another one was already given, or when a table was already named without one.
pub fn set_table_prefix(prefix: &str) -> bool {
    TABLE_PREFIX.get_or_init(|| prefix.to_owned()) == prefix
}

/// The name of a table with the prefix of the site. sea-orm asks for a `&'static str`: a name is built once.
pub(crate) fn table_name(name: &'static str) -> &'static str {
    let prefix = TABLE_PREFIX.get_or_init(String::new);
    let known = match prefix.is_empty() {
        true => Some(name),
        false => TABLE_NAMES.read().expect("the names of the tables").get(name).copied(),
    };

    known.unwrap_or_else(|| {
        TABLE_NAMES
            .write()
            .expect("the names of the tables")
            .entry(name)
            .or_insert_with(|| Box::leak(format!("{prefix}{name}").into_boxed_str()))
    })
}

/// The name of a table without the prefix of the site: `contents` for `site_contents`.
pub(crate) fn bare_table_name(name: &str) -> &str {
    let prefix = TABLE_PREFIX.get().map(String::as_str).unwrap_or_default();

    name.strip_prefix(prefix).unwrap_or(name)
}

/// Declares the `Entity` of a table whose name carries the prefix of the site.
macro_rules! dcore_table {
    ($name:literal) => {
        #[derive(Copy, Clone, Default, Debug, DeriveEntity)]
        pub struct Entity;

        impl EntityName for Entity {
            fn table_name(&self) -> &'static str {
                $crate::entity::table_name($name)
            }
        }
    };
}

pub(crate) use dcore_table;

/// Now, as the `DATETIME` columns keep it: in UTC, to the second.
pub(crate) fn now() -> NaiveDateTime {
    Utc::now().naive_utc().trunc_subsecs(0)
}

/// The dates of a row that is written: the one of its creation, and the one of its update the cache is checked against.
macro_rules! with_dates {
    () => {
        fn dated(mut model: ActiveModel, is_new: bool) -> ActiveModel {
            let now = $crate::entity::now();

            if is_new && model.date_create.is_not_set() {
                model.date_create = sea_orm::ActiveValue::Set(now);
            }
            model.date_update = sea_orm::ActiveValue::Set(Some(now));

            model
        }
    };
}

pub(crate) use with_dates;

/// A table whose rows carry their dates, and nothing else to do when they are written.
macro_rules! dated_model {
    () => {
        $crate::entity::with_dates!();

        #[async_trait::async_trait]
        impl ActiveModelBehavior for ActiveModel {
            async fn before_save<C>(self, _db: &C, insert: bool) -> Result<Self, DbErr>
            where
                C: ConnectionTrait,
            {
                Ok(dated(self, insert))
            }
        }
    };
}

pub(crate) use dated_model;

/// A table of the CMS. A column a table does not have makes the scope that reads it do nothing.
pub trait DcoreEntity: EntityTrait<Model: Clone + DeserializeOwned + Serialize + Send + Sync> {
    /// The column the cache of the table is checked against.
    fn date_update_column() -> Self::Column;

    fn active_column() -> Option<Self::Column> {
        None
    }

    fn language_column() -> Option<Self::Column> {
        None
    }

    /// The publication window: its start and its end.
    fn date_columns() -> Option<(Self::Column, Self::Column)> {
        None
    }

    /// The two bounds of a node of a tree.
    fn tree_columns() -> Option<(Self::Column, Self::Column)> {
        None
    }

    /// Whether a visitor is shown the visible rows only.
    fn is_publishable() -> bool {
        true
    }

    /// Every row, a tree in its own order.
    fn base_select() -> Select<Self> {
        match Self::tree_columns() {
            Some((left, _)) => Self::find().order_by_asc(left),
            None => Self::find(),
        }
    }
}
