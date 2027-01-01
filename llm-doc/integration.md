# dcore — Integration

## Split

| Crate | Role |
|---|---|
| `sea-orm` | the connection, the entities, the statements |
| `blackcube-hazeltree` | the trees, re-exported as `blackcube_dcore::hazeltree` |
| `blackcube-dcore` | the tables of the CMS and what reads and writes them |
| `blackcube-ssr` | what answers a request, over dcore, without a framework |

The application brings: the driver and the runtime of sea-orm, the cache, the URLs of its files, the preview of a visitor, one scope for each request.

## Wiring

```toml
[dependencies]
blackcube-dcore = "1.1"
sea-orm = { version = "2.0", features = ["sqlx-mysql", "runtime-tokio-rustls"] }
```

1. `set_table_prefix("…")` when the tables have a prefix, before the first query. It gives `false` when another prefix, or none, is already in use.
2. `Dcore::new(DcoreConfiguration::new(database).with_cache(…).with_file_provider(…).with_cache_file(…))`, once, in the state of the application.
3. `dcore.scope(preview.as_ref())` for each request: in a middleware or an extractor, cloned to whoever reads.

| `DcoreConfiguration` | Default |
|---|---|
| `database: DatabaseConnection` | required |
| `cache: Option<Arc<dyn Cache>>` | `None`: nothing is kept |
| `cache_prefix: String` | `rust.` (`DEFAULT_CACHE_PREFIX`); a public field, no `with_…` |
| `file_provider: Option<FileProvider>` | `None`: `dcore.file_provider()` is refused |
| `cache_file: Option<CacheFile>` | `None`: the URL of a stored file is refused (`DcoreError::Configuration`) |

## Time zone

`dateStart` / `dateEnd` are days typed by an editor (`00:00:01`, `23:59:59`), stored without a zone and compared with `NOW()`, the clock of the session. sqlx sends `time_zone=+00:00` to each MySQL session by default, which is the wrong clock for them. The application sets the zone of its editors from its environment, `APP_TIMEZONE=Europe/Paris`: `options.map_sqlx_mysql_opts(move |options| options.timezone(timezone.clone()))` on the `ConnectOptions` of sea-orm, `timezone: Option<String>`; absent or empty, `None`: nothing is set and the zone of the server is kept, as in PHP and Node. The crate reads no environment variable itself. The zone must be a name the server knows, else the connection fails.

Only `NOW()` depends on it: the columns are `DATETIME`, read as `NaiveDateTime`, never converted. `dateCreate` / `dateUpdate` are written in UTC by `now()` (`src/entity.rs`), as in PHP: do not compare them with `NOW()`.

## Errors

`DcoreError`: `Db(DbErr)`, `Tree(HazeltreeError)`, `Translation(TranslationError)`, `Cache(…)`, `File(FileProviderError)`, `Configuration(&str)` (a file provider or a cache of files dcore was not given), `Json(serde_json::Error)`. The absence of a row is an `Option`, not an error, but for the element a translation names (`TranslationError::NotFound`).

## Tests

`cargo test`, with `DB_URL` in `.env` (`.env.example`): a MySQL / MariaDB database in which the tests drop and create the tables `rustDcore_…`. The tests of a file take a lock (`dcore()`, `tests/support/mod.rs`). No mock.

| File | Compares |
|---|---|
| `tests/relations.rs` | the rows of each table and relation with the statement measured on PHP |
| `tests/scopes.rs` | the scopes, with and without a preview |
| `tests/cache.rs` | what is kept and until when; the state of the preview |
| `tests/routes.rs` | routes, links, hosts, parameters, free properties |
| `tests/content_helper.rs` | the conversions of the texts, `strip_tags()` |
| `tests/seo.rs` | metadata, JSON-LD, robots, sitemap, markdown, llms; the files written in the cache of files |
| `tests/files.rs` | `FileService`, the 27 steps of `php-files.json`, on two local filesystems in a temporary folder |
| `tests/writing.rs` | ordered links, tags, translations, deletion, dates, search |

`tests/support/php-*.json`: the measurements of `@blackcube/dcore`, copied as they are; `php-strip-tags.json` is the one of `@blackcube/php-compat`; `node-seo-site.json`: the rows of the site the SEO was measured on. Never edit one to make a test pass. The Rust examples of `README.md` and `docs/` are compiled by the doctests (`documentation`, `src/lib.rs`).

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```
