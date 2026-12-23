//! The data layer of the Blackcube CMS on sea-orm: the tables, what a visitor may see of them, their cache, the links and
//! the routes of the elements, the SEO. The port of `blackcube/dcore`: it reads and writes the database the PHP creates
//! and migrates, and gives for the same database what the PHP gives.

mod cache;
mod dcore;
mod entity;
mod error;
pub mod models;
mod preview;
mod records;
mod relations;
mod scoped_query;

pub use cache::{Cache, CacheError, MemoryCache};
pub use dcore::{DEFAULT_CACHE_PREFIX, Dcore, DcoreConfiguration, DcoreScope};
pub use entity::{DcoreEntity, set_table_prefix};
pub use error::DcoreError;
pub use preview::{Preview, PreviewData};
pub use records::{Records, RecordsKind};
pub use scoped_query::ScopedQuery;
