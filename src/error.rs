use blackcube_fileprovider::FileProviderError;
use blackcube_hazeltree::HazeltreeError;
use sea_orm::DbErr;

use crate::element_writing::TranslationError;

/// What dcore could not do.
#[derive(Debug, thiserror::Error)]
pub enum DcoreError {
    /// The database refused.
    #[error(transparent)]
    Db(#[from] DbErr),
    /// The tree refused.
    #[error(transparent)]
    Tree(#[from] HazeltreeError),
    /// Two elements that cannot be translations of each other, or are not.
    #[error(transparent)]
    Translation(#[from] TranslationError),
    /// The cache of the application refused.
    #[error("The cache did not answer: {0}")]
    Cache(#[source] Box<dyn std::error::Error + Send + Sync>),
    /// The files refused, under the names and with the messages of `blackcube/fileprovider`.
    #[error(transparent)]
    File(#[from] FileProviderError),
    /// What dcore was not given when the application started.
    #[error("{0}")]
    Configuration(&'static str),
    /// A value that cannot be kept in the cache, or read from it.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}
