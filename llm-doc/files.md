# dcore — Files

The crate stores no file. It keeps paths (`@blfs/contents/12/hero.png`) and asks the application for their URL:

```rust
#[async_trait]
pub trait FileUrls: Send + Sync {
    async fn url(&self, path: &str, width: Option<u32>) -> Result<Option<String>, FileUrlError>;
}
```

| | |
|---|---|
| Given by | `DcoreConfiguration::new(database).with_file_urls(Arc::new(…))` |
| `path` | as the record keeps it, alias included |
| `width` | the width an image is scaled to: 1200 (image of a page in the JSON-LD), 96 (author); `None` for the file as it is |
| `Ok(None)` | no such file: the property is left out of the JSON-LD, the image out of the markdown |
| `Err` | `DcoreError::File`: the document is not written |
| Asked by | `json_ld()`, `markdown()`, `element_markdown()`, `llms_full()`, and `scope.file_url(path, width)` for the application |
| Without `FileUrls` | every URL is `None` |

Layout written by the PHP administration: `@blfs/contents/<id>/<file>` for a property of a content, `@blfs/contents/<id>/blocs/<bloc id>/<file>` for one of its blocs; `tags/…` for a tag. `FileService` — moving an upload from `@bltmp/`, duplicating, deleting — is not ported yet.
