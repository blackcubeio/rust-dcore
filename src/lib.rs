//! The data layer of the Blackcube CMS on sea-orm: the tables, what a visitor may see of them, their cache, the links and
//! the routes of the elements, the SEO. The port of `blackcube/dcore`: it reads and writes the database the PHP creates
//! and migrates, and gives for the same database what the PHP gives.

mod cache;
pub mod content_helper;
mod dcore;
mod elastic;
mod element;
mod element_writing;
mod entity;
mod error;
mod files;
mod link;
pub mod models;
mod ordered;
mod php;
mod preview;
mod records;
mod relations;
mod scoped_query;
mod search;
mod seo;

/// The trees of the contents, of the tags and of the menus.
pub use blackcube_hazeltree as hazeltree;
pub use cache::{Cache, CacheError, MemoryCache};
pub use dcore::{DEFAULT_CACHE_PREFIX, Dcore, DcoreConfiguration, DcoreScope};
pub use elastic::{Elastic, ElasticRecord, ElasticSchema, ElasticSchemas};
pub use element::{Element, ElementKind, ElementRoute, NotARoute};
pub use element_writing::TranslationError;
pub use entity::{DcoreEntity, set_table_prefix};
pub use error::DcoreError;
pub use files::{FileUrlError, FileUrls};
pub use link::Link;
pub use ordered::{OrderedLink, OrderedLinks};
pub use preview::{Preview, PreviewData};
pub use records::{Records, RecordsKind};
pub use scoped_query::ScopedQuery;
pub use seo::{Alternate, Site, Xeo};

/// The examples of the README, compiled by the tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
