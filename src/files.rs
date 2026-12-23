use async_trait::async_trait;

/// What the files of the application raise.
pub type FileUrlError = Box<dyn std::error::Error + Send + Sync>;

/// What gives the public URL of a stored file: the application knows where its files are and where they are served.
#[async_trait]
pub trait FileUrls: Send + Sync {
    /// The URL of a file, `None` when there is no such file.
    ///
    /// * `path` — the file as a record keeps it: `@blfs/contents/12/hero.png`
    /// * `width` — the width an image is scaled to, `None` for the file as it is
    async fn url(&self, path: &str, width: Option<u32>) -> Result<Option<String>, FileUrlError>;
}
