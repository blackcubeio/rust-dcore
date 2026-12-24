# blackcube-dcore — LLM index

**Role:** the data layer of the Blackcube CMS on sea-orm 2: 25 tables as entities of sea-orm, read as a visitor (`entities()`: published rows, cached) or as the administration (`models()`: every row, never cached), the visibility scopes, a cache of the results by table, links and element routes, SEO (metadata, JSON-LD, sitemap, robots, markdown, llms), ordered links, translations, search. No web framework, no migration. It reads and writes the database the PHP package creates and migrates, and gives for the same database what PHP gives.

## Crate card

| | |
|---|---|
| Crate | `blackcube-dcore`, edition 2024, `rust-version` 1.99 |
| Configuration | `DcoreConfiguration` (`new`, `with_cache`, `with_file_provider`, `with_cache_file`), `Dcore` (`new`, `database`, `scope`, `file_provider`, `cache_file`), `DcoreScope`, `set_table_prefix`, `DEFAULT_CACHE_PREFIX` |
| Records | `Records` (`entities()` / `models()` of a scope), `RecordsKind`, `ScopedQuery`, `DcoreEntity`; `models::*`, a module for each table |
| Free properties | `ElasticSchemas`, `ElasticSchema`, `Elastic`, traits `ElasticRecord` and `ElasticModel` |
| Files | `FileService`, `FileValues`, `scope.file_url()`, `blackcube_dcore::fileprovider` |
| Writing | `OrderedLinks`, trait `OrderedLink`, `TranslationError`; `hazeltree`, the crate `blackcube-hazeltree` re-exported |
| Links | `Link`, `Element`, `ElementKind`, `ElementRoute`, `NotARoute` |
| SEO | `Site`, `Xeo`, `Alternate`; methods of `DcoreScope` |
| Given by the application | trait `Cache` (`CacheError`, `MemoryCache` ready made), `FileProvider` and `CacheFile` of `blackcube-fileprovider` (`blackcube_dcore::fileprovider`), `PreviewData` (`Preview`) |
| Other | module `content_helper`, `DcoreError` |
| Requires | `sea-orm` 2.0 without default features: the application brings the driver and the runtime |
| PHP counterpart | `blackcube/dcore` |
| License | BSD-3-Clause |

## Rules

- `Dcore` is built once; `dcore.scope(preview)` is made for each HTTP request and dropped with it. `Dcore` and `DcoreScope` are cheap to clone; a clone of a scope is the same scope.
- `scope.entities()` for what a visitor reads: already `publishable(true).cache(1 h)`. Never add `active` or date conditions by hand. `scope.models()` for the administration.
- A relation takes the `Records` to read with: `page.blocs(&entities)`. Give it the ones its record was read with.
- `at_date()` is called before `available()` / `publishable()`.
- A row is written by the active model of sea-orm; `date_create` and `date_update` are set by the crate, never by hand. The tree columns (`path`, `left`, `right`, `level`) are written by `hazeltree` alone.
- Delete a content or a tag with `delete_with_belongings()`; `delete()` of sea-orm leaves its descendants, its slug and its blocs.
- After a write made with sea-orm, `scope.forget_table_updates().await` before the same scope reads `entities()` again. The writing methods of this crate do it.
- Link to a page by its route (`records.url("dcore-c-12")`), never by a URL kept in a record.
- `set_table_prefix()` before the first query, once for the process.
- Everything that reads the database, the cache or a file is `async` and gives a `Result<_, DcoreError>`.

## Parts

| File | Content | Read when |
|---|---|---|
| `models.md` | The tables, their fields and relations, `Element`, the free properties, the writing methods. | before reading or writing a record |
| `queries.md` | `ScopedQuery`, the condition of each scope, `navigate()`, the cache, the search. | before writing a query |
| `links.md` | `Slug`, `Link`, `ElementRoute`, `Records::url()`, hosts, parameters, handlers. | before writing a URL |
| `xeo.md` | `xeo()`, `json_ld()`, `robots()`, `sitemap()`, `markdown()`, `llms()`: sources and rules. | before touching the SEO |
| `files.md` | The URL of a stored file, `FileService`, the paths of the files. | before showing or storing a file |
| `integration.md` | Cargo, wiring, time zone, tests and measurements. | before plugging the crate in or running its tests |
| `extension.md` | A table of the application, a cache, how the crate is changed. | before extending |
