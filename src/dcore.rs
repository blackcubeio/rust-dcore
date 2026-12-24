use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use blackcube_fileprovider::{CacheFile, FileProvider};
use chrono::NaiveDateTime;
use sea_orm::{DatabaseConnection, EntityTrait, QuerySelect};
use tokio::sync::{Mutex, OnceCell};

use crate::cache::Cache;
use crate::elastic::ElasticSchemas;
use crate::entity::DcoreEntity;
use crate::error::DcoreError;
use crate::models::{elastic_schema, host, parameter};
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
    /// The files of the contents (`@blfs`, `@bltmp`), `None` when the application stores none.
    pub file_provider: Option<FileProvider>,
    /// What gives the public URL of a stored file: asked by the JSON-LD and by the Markdown of a page.
    pub cache_file: Option<CacheFile>,
}

impl DcoreConfiguration {
    pub fn new(database: DatabaseConnection) -> Self {
        Self {
            database,
            cache: None,
            cache_prefix: DEFAULT_CACHE_PREFIX.to_owned(),
            file_provider: None,
            cache_file: None,
        }
    }

    pub fn with_file_provider(mut self, file_provider: FileProvider) -> Self {
        self.file_provider = Some(file_provider);

        self
    }

    pub fn with_cache_file(mut self, cache_file: CacheFile) -> Self {
        self.cache_file = Some(cache_file);

        self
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

    /// The files of the contents; refused when dcore was given none.
    pub fn file_provider(&self) -> Result<&FileProvider, DcoreError> {
        self.configuration
            .file_provider
            .as_ref()
            .ok_or(DcoreError::Configuration(
                "Dcore was given no file provider. Give one with DcoreConfiguration::with_file_provider() to reach the stored files.",
            ))
    }

    /// What gives the public URL of a stored file (`Blackcube\FileProvider\CacheFile`); refused when dcore was given
    /// none.
    pub fn cache_file(&self) -> Result<&CacheFile, DcoreError> {
        self.configuration.cache_file.as_ref().ok_or(DcoreError::Configuration(
            "Dcore was given no cache file. Give one with DcoreConfiguration::with_cache_file() to read the URL of a stored file.",
        ))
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
                elastic_schemas: OnceCell::new(),
                hosts: OnceCell::new(),
                parameters: OnceCell::new(),
                urls: Mutex::default(),
            }),
        }
    }
}

/// How long the schemas of the free properties are kept.
const ELASTIC_SCHEMAS_TTL: Duration = Duration::from_secs(3600);

struct ScopeContent {
    dcore: Dcore,
    preview: Preview,
    /// The latest `dateUpdate` of the tables, read once.
    table_updates: Mutex<HashMap<&'static str, Option<NaiveDateTime>>>,
    elastic_schemas: OnceCell<Arc<ElasticSchemas>>,
    hosts: OnceCell<Vec<host::Model>>,
    /// The values of the parameters, by domain and name.
    parameters: OnceCell<HashMap<(String, String), Option<String>>>,
    /// The URLs a visitor is given for the routes already asked.
    urls: Mutex<HashMap<String, Option<String>>>,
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

    /// The schemas of the free properties, read once.
    pub async fn elastic_schemas(&self) -> Result<Arc<ElasticSchemas>, DcoreError> {
        let schemas = self
            .content
            .elastic_schemas
            .get_or_try_init(async || {
                let schemas = self
                    .models()
                    .query::<elastic_schema::Entity>()
                    .cache(Some(ELASTIC_SCHEMAS_TTL));

                Ok::<_, DcoreError>(Arc::new(ElasticSchemas::new(schemas.all().await?)))
            })
            .await?;

        Ok(Arc::clone(schemas))
    }

    /// The active host of a name, else the one that answers for every other name (the host `1`).
    pub async fn host(&self, hostname: &str) -> Result<Option<&host::Model>, DcoreError> {
        let hosts = self.hosts().await?;
        let active = || hosts.iter().filter(|host| host.active);

        Ok(active()
            .find(|host| host.name == hostname)
            .or_else(|| active().find(|host| host.id == 1)))
    }

    /// A parameter of the site. Given a language, the one of the language first: `SUMMARY.FR`, then `SUMMARY`.
    pub async fn parameter(
        &self,
        domain: &str,
        name: &str,
        language_id: Option<&str>,
    ) -> Result<Option<String>, DcoreError> {
        let parameters = self
            .content
            .parameters
            .get_or_try_init(async || {
                let parameters = self.models().query::<parameter::Entity>().all().await?;
                let parameters = parameters
                    .into_iter()
                    .map(|parameter| ((parameter.domain, parameter.name), parameter.value));

                Ok::<_, DcoreError>(parameters.collect())
            })
            .await?;
        let read = |name: String| parameters.get(&(domain.to_owned(), name)).cloned().flatten();

        Ok(language_id
            .and_then(|language_id| read(format!("{name}.{}", language_id.to_ascii_uppercase())))
            .or_else(|| read(name.to_owned())))
    }

    /// The public URL of a stored file, written in the cache of files when it is not there yet; `None` without the
    /// file.
    ///
    /// * `width` — the width an image is scaled to
    pub async fn file_url(&self, path: &str, width: Option<u32>) -> Result<Option<String>, DcoreError> {
        let file = self.content.dcore.cache_file()?.from(path);
        let file = match width {
            Some(width) => file.scale(Some(width), None),
            None => file,
        };
        let url = file.get_url().await?;

        Ok(Some(url).filter(|url| url.is_empty() == false))
    }

    /// Every host, read once.
    pub(crate) async fn hosts(&self) -> Result<&[host::Model], DcoreError> {
        let hosts = self
            .content
            .hosts
            .get_or_try_init(async || self.models().query::<host::Entity>().all().await)
            .await?;

        Ok(hosts)
    }

    pub(crate) fn urls(&self) -> &Mutex<HashMap<String, Option<String>>> {
        &self.content.urls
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
