//! What dcore needs to know of a table: its prefix and the columns the visibility is read from.

use std::collections::HashMap;
use std::sync::{LazyLock, OnceLock, RwLock};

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
