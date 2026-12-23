use std::collections::HashMap;
use std::sync::Arc;

use chrono::NaiveDateTime;
use sea_orm::{DatabaseConnection, EntityTrait, QuerySelect};
use tokio::sync::Mutex;

use crate::cache::Cache;
use crate::entity::DcoreEntity;
use crate::error::DcoreError;
use crate::preview::{Preview, PreviewData};
use crate::records::{Records, RecordsKind};

/// What goes before each key of the cache by default: PHP and Node keep their own entries in the same server.
pub const DEFAULT_CACHE_PREFIX: &str = "rust.";

/// What dcore is given when the application starts.
pub struct DcoreConfiguration {
    pub database: DatabaseConnection,
    /// Where the results a visitor reads are kept, `None` to read them each time.
    pub cache: Option<Arc<dyn Cache>>,
    pub cache_prefix: String,
}

impl DcoreConfiguration {
    pub fn new(database: DatabaseConnection) -> Self {
        Self {
            database,
            cache: None,
            cache_prefix: DEFAULT_CACHE_PREFIX.to_owned(),
        }
    }

    pub fn with_cache(mut self, cache: Arc<dyn Cache>) -> Self {
        self.cache = Some(cache);

        self
    }
}

/// The CMS of an application: built once, shared by its requests.
#[derive(Clone)]
pub struct Dcore {
    configuration: Arc<DcoreConfiguration>,
}

impl Dcore {
    pub fn new(configuration: DcoreConfiguration) -> Self {
        Self {
            configuration: Arc::new(configuration),
        }
    }

    pub fn database(&self) -> &DatabaseConnection {
        &self.configuration.database
    }

    /// The CMS as one request sees it: what is read once for a request is kept until the scope is dropped.
    ///
    /// * `preview` — the preview of the visitor, `None` without one
    pub fn scope(&self, preview: Option<&PreviewData>) -> DcoreScope {
        DcoreScope {
            content: Arc::new(ScopeContent {
                dcore: self.clone(),
                preview: Preview::new(preview),
                table_updates: Mutex::default(),
            }),
        }
    }
}

struct ScopeContent {
    dcore: Dcore,
    preview: Preview,
    /// The latest `dateUpdate` of the tables, read once.
    table_updates: Mutex<HashMap<&'static str, Option<NaiveDateTime>>>,
}

/// The CMS as one request sees it. A clone is the same scope.
#[derive(Clone)]
pub struct DcoreScope {
    content: Arc<ScopeContent>,
}

impl DcoreScope {
    pub fn dcore(&self) -> &Dcore {
        &self.content.dcore
    }

    pub fn database(&self) -> &DatabaseConnection {
        self.content.dcore.database()
    }

    pub fn preview(&self) -> &Preview {
        &self.content.preview
    }

    /// What a visitor reads: the visible rows, kept in the cache for an hour.
    pub fn entities(&self) -> Records {
        Records::new(self.clone(), RecordsKind::Entities)
    }

    /// What the administration reads: every row, never from the cache.
    pub fn models(&self) -> Records {
        Records::new(self.clone(), RecordsKind::Models)
    }

    /// Reads the latest updates of the tables again: to call after a write, before what it changed is read.
    pub async fn forget_table_updates(&self) {
        self.content.table_updates.lock().await.clear();
    }

    pub(crate) fn cache(&self) -> Option<(&dyn Cache, &str)> {
        let configuration = &self.content.dcore.configuration;

        configuration
            .cache
            .as_deref()
            .map(|cache| (cache, configuration.cache_prefix.as_str()))
    }

    /// The latest `dateUpdate` of a table: a kept result is good as long as it does not change.
    pub(crate) async fn table_update<E: DcoreEntity>(&self) -> Result<Option<NaiveDateTime>, DcoreError> {
        let table_name = E::default().table_name();
        let mut table_updates = self.content.table_updates.lock().await;

        let table_update = match table_updates.get(table_name) {
            Some(known) => *known,
            None => {
                let read: Option<Option<NaiveDateTime>> = <E as EntityTrait>::find()
                    .select_only()
                    .column_as(sea_orm::ColumnTrait::max(&E::date_update_column()), "dateUpdate")
                    .into_tuple()
                    .one(self.database())
                    .await?;
                let read = read.flatten();

                table_updates.insert(table_name, read);

                read
            }
        };

        Ok(table_update)
    }
}
