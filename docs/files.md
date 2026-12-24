# Files

A record keeps the path of a stored file, `@blfs/contents/12/hero.png`. The files are reached through
[`blackcube-fileprovider`](https://crates.io/crates/blackcube-fileprovider), given when the application starts: the
filesystems under their aliases, and the cache of files that gives the public URL of a stored file.

```rust,no_run
use blackcube_dcore::fileprovider::{
    CacheFile, CacheFileOptions, FileProvider, FileProviderOptions, FilesystemConfig,
};
use blackcube_dcore::{Dcore, DcoreConfiguration, DcoreError};
use sea_orm::DatabaseConnection;

fn build(database: DatabaseConnection) -> Result<Dcore, DcoreError> {
    let file_provider = FileProvider::new(FileProviderOptions {
        filesystems: vec![
            ("@blfs".to_owned(), FilesystemConfig::Local { path: "/var/app/storage".to_owned() }),
            ("@bltmp".to_owned(), FilesystemConfig::Local { path: "/var/app/runtime/tmp".to_owned() }),
        ],
        ..FileProviderOptions::default()
    })?;
    let cache_file = CacheFile::new(CacheFileOptions {
        file_provider: file_provider.clone(),
        cache_path: Some("/var/app/public/cache".to_owned()),
        cache_url: Some("/cache".to_owned()),
    });
    let configuration = DcoreConfiguration::new(database)
        .with_file_provider(file_provider)
        .with_cache_file(cache_file);

    Ok(Dcore::new(configuration))
}
```

`blackcube_dcore::fileprovider` is the crate itself. Its image driver is a feature of its own, left to the application:
with `blackcube-fileprovider = "1.2"` among its dependencies an image is rendered, without it an image comes out as it
was stored.

## The URL of a stored file

```rust,no_run
use blackcube_dcore::{DcoreError, DcoreScope};

async fn urls(scope: &DcoreScope) -> Result<(), DcoreError> {
    let hero = scope.file_url("@blfs/contents/12/hero.png", None).await?; // Some("/cache/contents/12/hero-c000ed.png")
    let card = scope.dcore().cache_file()?.from("@blfs/contents/12/hero.png").cover(640, 360).get_url().await?;

    Ok(())
}
```

`scope.file_url(path, width)` is what the JSON-LD and the markdown of a page ask: the URL of the file, of an image scaled
to a width (1200 for the image of a page, 96 for an author), `None` when the file is not there — the JSON-LD has no
image then, and the markdown leaves the image out. A template that needs another rendering asks the cache of files
itself: `cover()`, `scale()`, `webp()`, `thumbnail()`…

Without a cache of files, asking for the URL of a stored file is refused (`DcoreError::Configuration`).

## Storing the files

`FileService` stores the files of the free properties of format `file` and `files`. An upload lands in the temporary
filesystem; saving the record moves it under the path of its owner:

```rust,no_run
use blackcube_dcore::models::{bloc, content};
use blackcube_dcore::{DcoreError, DcoreScope, FileService};

async fn store(
    scope: &DcoreScope,
    content: &mut content::Model,
    bloc: &mut bloc::Model,
    copy: &mut bloc::Model,
) -> Result<(), DcoreError> {
    let files = FileService::new(scope.dcore().file_provider()?.clone());
    let before = files.extract_file_values(scope, bloc).await?;

    files.process_entity_files(scope, content).await?; // @bltmp/cover.jpg → @blfs/contents/12/cover.jpg
    files.process_bloc_files(scope, bloc, content).await?; // → @blfs/contents/12/blocs/40/photo.jpg
    files.duplicate_bloc_files(scope, copy, "contents/13/blocs/41").await?;

    let after = files.extract_file_values(scope, bloc).await?;

    files.delete_removed_files(&before, &after).await?; // stored files present before and gone after
    files.delete_bloc_files(bloc, content).await?;

    Ok(())
}
```

`process_regular_files(model, attributes, path)` does the same for plain columns such as the image of a Xeo, on its
`ActiveModel`, and `FileService::build_entity_path(&model)` gives the path of a record: `contents/12`,
`globalxeos/hosts/1/kinds/Organization`.
