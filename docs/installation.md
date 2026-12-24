# Installation

## Cargo

```toml
[dependencies]
blackcube-dcore = "1.0"
sea-orm = { version = "2.0", features = ["sqlx-mysql", "runtime-tokio-rustls"] }
```

- The application brings the driver and the runtime of sea-orm.
- MySQL or MariaDB, with the tables the migrations of `blackcube/dcore` (PHP) create.

## Configuration

`Dcore` is built once, when the application starts. It is cheap to clone: a clone is the same CMS.

```rust,no_run
use std::sync::Arc;

use blackcube_dcore::{Dcore, DcoreConfiguration, MemoryCache, set_table_prefix};
use sea_orm::{Database, DbErr};

async fn start(url: &str) -> Result<Dcore, DbErr> {
    set_table_prefix("bc_"); // only when the tables have one, before the first query

    let database = Database::connect(url).await?;
    let configuration = DcoreConfiguration::new(database).with_cache(Arc::new(MemoryCache::new(10_000)));

    Ok(Dcore::new(configuration))
}
```

| Field of `DcoreConfiguration` | |
|---|---|
| `database` | the connection of sea-orm |
| `cache` | where the results a visitor reads are kept, `with_cache()`; without one nothing is kept |
| `cache_prefix` | what goes before each key of the cache — `rust.` by default: the PHP and the Node keep their own entries in the same server |
| `file_provider` | the files of the contents, `with_file_provider()`; see [files.md](files.md) |
| `cache_file` | what gives the public URL of a stored file, `with_cache_file()`; without one, asking for such a URL is refused |

### The scope of a request

```rust,no_run
use blackcube_dcore::models::slug;
use blackcube_dcore::{Dcore, DcoreError, PreviewData};

async fn request(dcore: &Dcore) -> Result<(), DcoreError> {
    let scope = dcore.scope(None);
    let slugs = scope.entities().query::<slug::Entity>().all().await?;
    println!("{} slugs", slugs.len());

    // The visitor previews the site as it will be on a date
    let preview = PreviewData { active: Some(true.into()), simulate_date: Some("2027-03-01".to_owned()) };
    let scope = dcore.scope(Some(&preview));
    println!("{:?}", scope.preview().simulate_date());

    Ok(())
}
```

A scope is what one request sees: the hosts, the parameters, the schemas, the URLs and the dates of the tables are read
once and kept until it is dropped. A clone is the same scope. Do not keep one longer than a request.

### The cache

`MemoryCache` lives in the memory of the process: each instance of the application has its own. A shared cache is an
implementation of `Cache`, three methods on bytes:

```rust,no_run
use std::time::Duration;

use async_trait::async_trait;
use blackcube_dcore::{Cache, CacheError};

struct RedisCache; // the client of the application

#[async_trait]
impl Cache for RedisCache {
    async fn get(&self, _key: &str) -> Result<Option<Vec<u8>>, CacheError> {
        todo!("GET")
    }

    async fn set(&self, _key: &str, _value: Vec<u8>, _ttl: Option<Duration>) -> Result<(), CacheError> {
        todo!("SET, with EX when there is a ttl")
    }

    async fn delete(&self, _key: &str) -> Result<(), CacheError> {
        todo!("DEL")
    }
}
```

An error of the cache is an error of the query (`DcoreError::Cache`): a cache that must not stop the site answers `None`
itself.

### The time zone

`dateStart` and `dateEnd` are whole days, as the editor types them in dboard: a page that starts on March 1st holds
`2027-03-01 00:00:01`, without a time zone. They are compared with `NOW()`, the clock of the MySQL session — and sqlx
opens its sessions in UTC: in Paris, the page would open one or two hours late.

The application gives the time zone of its editors to the session, from its environment (`APP_TIMEZONE=Europe/Paris`):

```rust,no_run
use sea_orm::{ConnectOptions, Database, DatabaseConnection, DbErr};

async fn connect(url: &str) -> Result<DatabaseConnection, DbErr> {
    let timezone = std::env::var("APP_TIMEZONE").ok().filter(|timezone| !timezone.is_empty());
    let mut options = ConnectOptions::new(url);

    options.map_sqlx_mysql_opts(move |options| options.timezone(timezone.clone()));

    Database::connect(options).await
}
```

Without the variable, `None` leaves the time zone of the server, as the PHP and the Node do. sqlx alone would set UTC.

- The server must know the name: `SELECT CONVERT_TZ('2027-01-01 00:00:00', 'UTC', 'Europe/Paris')` must not give `NULL`.
  An unknown name is an error of the connection.
- Only `NOW()` changes. The dates of the CMS are `DATETIME` columns read as `NaiveDateTime`: no conversion is made, and
  `dateCreate` / `dateUpdate` are still written in UTC, as in the PHP.

## Tests

```bash
cargo test
```

The tests need a MySQL / MariaDB database: `DB_URL` (`mysql://login:password@host:port/databaseName`) in a `.env` file
(see `.env.example`). They drop and create tables of their own, named `rustDcore_…`, with the rows the migrations of the
PHP write; the tests of one file take a lock and run one at a time. No mock.

`tests/support/php-*.json` is what the PHP gave for the same calls, copied from `@blackcube/dcore`. A measurement is
never edited to make a test pass: a red test means the Rust no longer agrees with the PHP. The examples of the README
and of these pages are compiled by `cargo test`.
