# dcore — Files

The files go through `blackcube-fileprovider` (re-exported: `blackcube_dcore::fileprovider`; its `llm-doc` describes the aliases, the filesystems, `CacheFile`). dcore depends on it without its default features: the image driver (feature `image`) is the application's choice.

## What dcore is given

| | |
|---|---|
| `DcoreConfiguration::with_file_provider(FileProvider)` | the filesystems under their aliases (`@blfs`, `@bltmp`) |
| `DcoreConfiguration::with_cache_file(CacheFile)` | what gives the public URL of a stored file |
| `dcore.file_provider() -> Result<&FileProvider, DcoreError>` | `DcoreError::Configuration` when none was given |
| `dcore.cache_file() -> Result<&CacheFile, DcoreError>` | `DcoreError::Configuration` when none was given |

## The URL of a stored file

`scope.file_url(path, width) -> Result<Option<String>, DcoreError>` (`src/dcore.rs`): `cache_file.from(path)`, `.scale(Some(width), None)` when a width is given, `.get_url()`.

| | |
|---|---|
| `path` | as the record keeps it, alias included |
| `width` | 1200 (image of a page in the JSON-LD), 96 (author); `None` for the file as it is |
| `Ok(None)` | no such file: the property is left out of the JSON-LD, the image out of the markdown |
| `Err(DcoreError::File(FileProviderError))` | the files refused: the document is not written |
| `Err(DcoreError::Configuration)` | dcore was given no cache of files |
| Asked by | `json_ld()`, `markdown()`, `element_markdown()`, `llms_full()`, `XeoInjection` of ssr, and the application |

The URL is the one `CacheFile` gives (`/cache/seo/hero-c000ed.png`): relative to `cache_url`, the derived file written once in `cache_path`, under the name the PHP gives it. Another rendering: `dcore.cache_file()?.from(path).cover(640, 360).get_url().await?`.

## `FileService` (`src/file_service.rs`)

`FileService::new(file_provider: FileProvider)`, `Clone`. Pass-through: `file_exists(path)`, `read(path) -> Vec<u8>`, `write(path, &[u8])`, `delete(path)`, `delete_directory(path)` (only when the directory exists), `mime_type(path)`, `is_temp_path(path)`, `can_handle(path)`, `get_default_alias()`, `get_temp_alias()`. Every `async` one gives `Result<_, DcoreError>`.

### Storage layout

`FileService::build_entity_path(&model) -> String` for any `sea_orm::ModelTrait`: `<table>/<key>` for a single key (`contents/42`), `<table>/<column without Id>s/<value>/…` for a composite key (`globalxeos/hosts/1/kinds/Organization`, `contents_blocs/contents/12/blocs/40`). The table name is lowercased, without the prefix of the site.

| File of | Path under the default alias (`@blfs/`) |
|---|---|
| a free property of a Content / Tag / GlobalXeo | `<entity path>/<filename>` (`process_entity_files()`) |
| a bloc of a Content / Tag | `<parent path>/blocs/<bloc id>/<filename>` (`process_bloc_files()`), e.g. `contents/12/blocs/40/photo.jpg` |

### File fields

A file field is a property of the schema whose `format` is `file` or `files` (`ElasticSchema::file_fields()`). A value holds one path, or several separated by a comma — the spaces around it are left out when read, and `", "` is written back. `file_fields(&scope, schema_id) -> Vec<String>` reads a schema by id; the schemas are read once for a scope.

### Operations

| Method | Behaviour |
|---|---|
| `process_entity_files(&scope, &mut entity)` | `entity: ElasticModel` (content, tag, GlobalXeo, bloc). Each `@bltmp/…` value of a file field is moved to `<entity path>/<basename>`; a value already stored, or a temporary file that does not exist, is kept; the row is written when something changed |
| `process_bloc_files(&scope, &mut bloc, &parent)` | the same under `<parent path>/blocs/<bloc id>/`; the bloc is written when something changed |
| `process_regular_files(&mut active_model, &["image"], base_path)` | the same on the columns of an `ActiveModel` (the image of a Xeo); a name the table does not have and a column without a text are skipped; **not** saved |
| `duplicate_bloc_files(&scope, &mut bloc, base_path)` | each stored file (handled, not temporary, existing) is copied to `<base_path>/<basename>` and the values rewritten; the bloc is written when something was copied |
| `delete_bloc_files(&bloc, &parent)` | deletes the directory `<parent path>/blocs/<bloc id>` |
| `extract_file_values(&scope, &bloc) -> FileValues` | `Vec<(field, Option<value>)>`, to compare before and after a save |
| `delete_removed_files(&initial, &kept)` | deletes the stored files present before and absent after |

`ElasticModel` (`src/elastic.rs`): `set_extras(json)` gives the record the JSON of its properties (`Elastic::to_json()`), `save_extras(&scope)` writes the column `_extras` and reads the record back.

### The rule of an upload

```rust
let files = FileService::new(scope.dcore().file_provider()?.clone());

// the content is saved with `@bltmp/cover.jpg`, what the upload posted
files.process_entity_files(&scope, &mut content).await?;       // → @blfs/contents/12/cover.jpg, written again

let before = files.extract_file_values(&scope, &bloc).await?;
// … the bloc is changed and saved …
files.process_bloc_files(&scope, &mut bloc, &content).await?;  // → @blfs/contents/12/blocs/40/photo.jpg
files.delete_removed_files(&before, &files.extract_file_values(&scope, &bloc).await?).await?;
```

The record is saved first: its path needs its key. A value that is not a temporary path is never moved.

Measured: the 27 steps of `tests/support/php-files.json` (the `FileService` of the PHP on two local filesystems) give the same values and leave the same files (`tests/files.rs`); the SEO of the measured site writes the cached files under the names of the PHP (`tests/seo.rs`, `cached`).
