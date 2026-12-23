use blackcube_hazeltree::HazeltreeError;
use sea_orm::DbErr;

/// What dcore could not do.
#[derive(Debug, thiserror::Error)]
pub enum DcoreError {
    /// The database refused.
    #[error(transparent)]
    Db(#[from] DbErr),
    /// The tree refused.
    #[error(transparent)]
    Tree(#[from] HazeltreeError),
    /// The cache of the application refused.
    #[error("The cache did not answer: {0}")]
    Cache(#[source] Box<dyn std::error::Error + Send + Sync>),
    /// The files of the application refused.
    #[error("The files did not answer: {0}")]
    File(#[source] Box<dyn std::error::Error + Send + Sync>),
    /// A value that cannot be kept in the cache, or read from it.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}
