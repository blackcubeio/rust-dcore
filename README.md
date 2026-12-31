# blackcube-dcore

The data layer of the Blackcube CMS on sea-orm: the 25 tables, what a visitor may see of them, the cache of what they
read, the links and the routes of the elements, the SEO. The port of `blackcube/dcore`: it reads and writes the
database the PHP creates and migrates, and gives for the same database what the PHP gives. No web framework. MySQL and
MariaDB.

Documentation: [docs/](https://github.com/blackcubeio/rust-dcore/blob/main/docs/index.md) for developers,
[llm-doc/](https://github.com/blackcubeio/rust-dcore/blob/main/llm-doc/index.md) for LLMs — both shipped in the crate.

## Installation

```toml
[dependencies]
blackcube-dcore = "1.0"
```

It works with `sea-orm` `2.0`; the application brings the driver and the runtime of sea-orm.

## Getting started

The [Rust starter](https://github.com/blackcubeio/rust-starter) is a complete site on this crate, with
`blackcube-ssr` and `axum-cms`. The same starter exists for [Yii3](https://github.com/blackcubeio/starter),
[Slim](https://github.com/blackcubeio/slim-starter), [Laravel](https://github.com/blackcubeio/laravel-starter) and
[NestJS](https://github.com/blackcubeio/nestjs-starter).

## Usage

`Dcore` is built once and shared; a scope is what one request sees of it.

```rust,no_run
use std::sync::Arc;

use blackcube_dcore::hazeltree::HazeltreeModel;
use blackcube_dcore::models::content;
use blackcube_dcore::{Dcore, DcoreConfiguration, DcoreError, MemoryCache, Site};
use sea_orm::{ColumnTrait, DatabaseConnection};

async fn read(database: DatabaseConnection) -> Result<(), DcoreError> {
    let configuration = DcoreConfiguration::new(database).with_cache(Arc::new(MemoryCache::new(10_000)));
    let dcore = Dcore::new(configuration);

    // One HTTP request. `entities()` is what a visitor sees; `models()` is every row, for the administration
    let scope = dcore.scope(None);
    let entities = scope.entities();
    let page = entities.query::<content::Entity>().filter(content::Column::Id.eq(12)).one().await?;

    if let Some(page) = page {
        let blocs = page.blocs(&entities).all().await?;
        let schemas = scope.elastic_schemas().await?;
        for bloc in &blocs {
            println!("{:?}", schemas.read(bloc).text("title"));
        }
        let children = entities.navigate(page.relative_query().children())?.all().await?;
        println!("{} children", children.len());
    }

    println!("{:?}", entities.url("dcore-c-12").await?);
    let site = Site { scheme: "https", hostname: "www.example.com" };
    println!("{:?}", scope.llms(site, Some("fr")).await?);

    Ok(())
}
```

| | |
|---|---|
| [docs/installation.md](docs/installation.md) | Install, `Dcore`, the scope of a request, the cache, the time zone, the tests |
| [docs/models.md](docs/models.md) | The 25 tables, their relations, the free properties, the trees, what is written |
| [docs/queries.md](docs/queries.md) | The scopes, the cache of the results, the search, the pagination |
| [docs/links.md](docs/links.md) | Slugs, links, routes of the elements, hosts, parameters |
| [docs/seo.md](docs/seo.md) | Metadata, JSON-LD, robots, sitemap, markdown, llms.txt |
| [docs/files.md](docs/files.md) | The stored files and their URLs |

## Related packages

| Package | |
|---|---|
| [`blackcube/dcore`](https://packagist.org/packages/blackcube/dcore) ([GitHub](https://github.com/blackcubeio/dcore)) | the PHP original |
| [`@blackcube/dcore`](https://www.npmjs.com/package/@blackcube/dcore) ([GitHub](https://github.com/blackcubeio/nodejs-dcore)) | the port for Node |

## Tests

`cargo test`, with `DB_URL` in a `.env` file (see `.env.example`): what the PHP gave for the same calls, on a real
database. The suite drops and creates tables of its own.

## License

BSD-3-Clause, see [LICENSE.md](LICENSE.md).
