# Documentation — blackcube-dcore

The data layer of the Blackcube CMS on sea-orm: the 25 tables, what a visitor may see of them, the cache of what they
read, the links and the routes of the elements, the SEO. The port of `blackcube/dcore`: it reads and writes the
database the PHP creates and migrates, and gives for the same database what the PHP gives. No web framework. MySQL and
MariaDB.

## What this crate gives you

```text
  Dcore::new(DcoreConfiguration)                              once, when the application starts
        │
        └─ dcore.scope(preview)                               one HTTP request
              │
              ├─ entities().query::<content::Entity>()        what a visitor may see, cached
              ├─ models().query::<content::Entity>()          every row, to administrate
              ├─ entities().url("dcore-c-12")                 the URL of a page
              ├─ xeo(slug_id), json_ld(slug_id, hostname)     the SEO of a page
              └─ robots, sitemap, markdown, llms, llms_full   the documents of the site
```

## Contents

| File | Topic |
|---|---|
| [installation.md](installation.md) | Install, `Dcore`, the scope of a request, the cache, the time zone, the tests |
| [models.md](models.md) | The 25 tables, their relations, the free properties, the trees, what is written |
| [queries.md](queries.md) | The scopes, the cache of the results, the search, the pagination |
| [links.md](links.md) | Slugs, links, routes of the elements, hosts, parameters |
| [seo.md](seo.md) | Metadata, JSON-LD, robots, sitemap, markdown, llms.txt |
| [files.md](files.md) | The stored files and their URLs |

## When to use what

| You want to… | Use |
|---|---|
| Show a page to a visitor | `scope.entities()` |
| Create, change or list everything | `scope.models()`, and the active models of sea-orm |
| Preview a date | `dcore.scope(Some(&preview))`, or `at_date()` before `publishable()` |
| Link to a page | `records.url(route)`, never a URL written by hand |
| Read the title or the text of a bloc | `schemas.read(&bloc).text("title")` |
| Delete a page | `delete_with_belongings()`, not the `delete()` of sea-orm |
| Write the head of a page | `blackcube-ssr`, which writes the tags |

## Conventions

- **`entities()` is what a visitor may see.** Its queries are already published and cached: no condition on `active` or
  on the dates is written by hand.
- **A relation reads as its record was read.** It is given the `Records` to read with: `page.blocs(&entities)`.
- **One request, one scope.** What is read once for a request — the hosts, the parameters, the schemas — is kept until
  the scope is dropped.
- **sea-orm does the rest.** The tables are entities of sea-orm: its columns, its conditions, its active models.
- **The PHP owns the schema.** This crate has no migration.

## Differences with the PHP package

| | PHP | Here |
|---|---|---|
| Kinds | two classes for each table, `Models\Content` and `Entities\Content` | one entity of sea-orm, read by `models()` or by `entities()` |
| What the package is given | `Blackcube\Injector\Injector` | `DcoreConfiguration` |
| What is read once for a request | static properties | the scope |
| Free properties | properties of the record | `ElasticSchemas::read()`, which gives an `Elastic` |
| Stored files | `CacheFile::from($path)`, `FileService` | `CacheFile` of `blackcube-fileprovider`, `FileService`; see [files.md](files.md) |
| Preview | a context read by a manager | `PreviewData`, given to `scope()` |
| Relevance of a search | read on the record | orders the results, is not given |
| Pagination | `ActiveQueryPaginator` | `count()`, `limit()`, `offset()`, or the paginator of sea-orm |
| Clock of the publication windows | the session the application opens | the session the application opens (`APP_TIMEZONE`), the time zone of the server without it; see [installation.md](installation.md#the-time-zone) |
| Errors of the translations | messages | `TranslationError` |

Not ported: the migrations and the upgrade of the database, done by the PHP;
the import and the export; the refresh of the Xeo; the generation of the slugs; the add-ons.
