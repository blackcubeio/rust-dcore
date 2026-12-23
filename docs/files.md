# Files

A record keeps the path of a stored file, `@blfs/contents/12/hero.png`. Where the files are, and where they are served,
is known by the application: it gives an implementation of `FileUrls`.

```rust,no_run
use std::sync::Arc;

use async_trait::async_trait;
use blackcube_dcore::{Dcore, DcoreConfiguration, FileUrlError, FileUrls};
use sea_orm::DatabaseConnection;

struct UploadUrls;

#[async_trait]
impl FileUrls for UploadUrls {
    async fn url(&self, path: &str, _width: Option<u32>) -> Result<Option<String>, FileUrlError> {
        Ok(path.strip_prefix("@blfs/").map(|path| format!("/uploads/{path}")))
    }
}

fn build(database: DatabaseConnection) -> Dcore {
    Dcore::new(DcoreConfiguration::new(database).with_file_urls(Arc::new(UploadUrls)))
}
```

`width` is asked for the images of the JSON-LD: 1200 for a page, 96 for an author. An implementation that does not scale
images gives the URL of the file as it is.

`scope.file_url(path, width)` gives the URL to a template. Without `FileUrls`, or for a file it does not know, the URL is
`None`: the JSON-LD has no image, and the markdown of a page leaves the image out.

Storing the uploaded files, moving them under their owner and deleting them is not in this crate yet.
