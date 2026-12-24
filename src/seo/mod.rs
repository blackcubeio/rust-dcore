//! What the search engines and the language models read: the metadata of a page, its structured data, `robots.txt`,
//! `sitemap.xml`, the markdown of a page, `llms.txt`.

mod json_ld;
mod llms;
mod markdown;
mod sitemap;
mod xeo;

pub use xeo::{Alternate, Xeo};

use sea_orm::ColumnTrait;

use crate::dcore::DcoreScope;
use crate::error::DcoreError;
use crate::models::{global_xeo, host};

/// How the pages of a request are addressed.
#[derive(Debug, Clone, Copy)]
pub struct Site<'a> {
    /// `http`, `https`
    pub scheme: &'a str,
    /// The host of the request: the one the links that have none are given.
    pub hostname: &'a str,
}

impl DcoreScope {
    /// The `robots.txt` of a host, `None` when none is active.
    pub async fn robots(&self, host: &host::Model) -> Result<Option<String>, DcoreError> {
        let robots = self
            .entities()
            .query::<global_xeo::Entity>()
            .filter(global_xeo::Column::HostId.eq(host.id))
            .filter(global_xeo::Column::Kind.eq("Robots"))
            .one()
            .await?;
        let schemas = self.elastic_schemas().await?;

        Ok(robots.map(|robots| schemas.read(&robots).text("rawData").unwrap_or_default()))
    }
}
