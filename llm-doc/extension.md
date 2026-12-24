# dcore — Extension

| Need | Point |
|---|---|
| a table of the application, with the scopes and the cache | `DcoreEntity` on its entity |
| another cache | the trait `Cache` |
| another storage of the files (S3…), another cache folder | the `FileProvider` and the `CacheFile` given to `DcoreConfiguration` (`files.md`) |
| a condition of the application | `filter()`, `modify()` on a `ScopedQuery` |
| what `ScopedQuery` does not do | `into_select()`, then sea-orm |
| an ordered link table | the trait `OrderedLink` can be implemented, but `OrderedLinks` is only built by the methods of the crate |

## A table of the application

```rust
use blackcube_dcore::DcoreEntity;
use chrono::NaiveDateTime;
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "products", rename_all = "camelCase")]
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
```

`scope.entities().query::<Entity>()` then gives its active rows, cached. Compiled by `tests/extension.rs`.

| Method of `DcoreEntity` | Default | Read by |
|---|---|---|
| `date_update_column()` | required | the cache |
| `active_column()` | `None` | `active`, `available`, `publishable` |
| `language_column()` | `None` | `language` |
| `date_columns()` | `None` | `available`, `publishable` |
| `tree_columns()` | `None` | `publishable`, the order |
| `is_publishable()` | `true` | `entities()` |

The model is `Clone + Serialize + DeserializeOwned`: the cache keeps it in JSON. The application sets `date_update` when it writes: without it the cache does not see the write. The prefix of the CMS is not given to its table: the name is the one of `table_name`.

## A cache

`get`, `set(key, Vec<u8>, ttl)`, `delete`, all `async`, on bytes. An `Err` stops the query (`DcoreError::Cache`): answer `Ok(None)` for a cache that must not stop the site. Several applications can share a server: give each its `cache_prefix`.

## Changing the crate

1. A change of what is read or written is a change of `blackcube/dcore` first; `@blackcube/dcore` and this crate follow.
2. Measure it on the PHP, copy the measurement in `tests/support/`.
3. Change `src/`, `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt`.
4. Update the page of `docs/`, the part of `llm-doc/`, `CHANGELOG.md`.

Conventions of the code: explicit comparisons (`== false`, `bool_comparison` allowed in `Cargo.toml`), a result built then returned, full names, private modules re-exported from `lib.rs`, doc comments that state the rule.

## Not extensible

| Element | Reason |
|---|---|
| the prefix of the tables | one for the process: `sea-orm` asks for a static name |
| the lifetime of `entities()` | one hour; `models().query().publishable(true).cache(…)` for another |
| the format of the routes | shared with the PHP and the Node packages |
| the markdown templates, the graph of the JSON-LD | the outputs are the ones of the PHP |
