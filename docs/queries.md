# Queries: scopes, cache, search

`records.query::<content::Entity>()` gives a `ScopedQuery`: a `Select` of sea-orm with the scopes of the CMS.

## Scopes

| Scope | |
|---|---|
| `active(bool)` | the rows whose `active` is the value given; no effect when the table has no such column |
| `language(id)` | the rows of a language; no effect when the table has no such column |
| `at_date(date)` | the date the publication windows are compared with, instead of now |
| `available(bool)` | active and inside its dates; `active` alone when the table has no dates |
| `publishable(bool)` | none of its ancestors in the tree, itself included, is hidden; `available` when the table is not a tree |
| `cache(ttl)` | `one()` and `all()` go through the cache |

```rust,no_run
use blackcube_dcore::models::content;
use blackcube_dcore::{DcoreError, DcoreScope};
use sea_orm::{ColumnTrait, Order};

async fn news(scope: &DcoreScope) -> Result<Vec<content::Model>, DcoreError> {
    scope
        .models()
        .query::<content::Entity>()
        .at_date("2026-12-24 00:00:00")
        .publishable(true)
        .language("fr")
        .filter(content::Column::TypeId.eq(4))
        .order_by(content::Column::DateCreate, Order::Desc)
        .limit(10)
        .all()
        .await
}
```

A scope is applied when it is called: `at_date()` goes before `available()` or `publishable()`, which read the date it
set. A query of `entities()` is already `publishable(true)` and cached for an hour — cached alone for `llm_menu`.

`filter()`, `order_by()`, `limit()`, `offset()` are the ones of sea-orm; `modify()` changes the `Select` itself, a join
for instance; `into_select()` gives it back. A tree is read in its own order until `order_by()` gives another.
`one()`, `all()`, `count()` and `exists()` read.

## The trees

```rust,no_run
use blackcube_dcore::hazeltree::HazeltreeModel;
use blackcube_dcore::models::content;
use blackcube_dcore::{DcoreError, DcoreScope};

async fn breadcrumb(scope: &DcoreScope, page: &content::Model) -> Result<Vec<content::Model>, DcoreError> {
    let ancestors = page.relative_query().parent().include_ancestors();

    scope.entities().navigate(ancestors)?.all().await
}
```

`navigate()` reads a navigation of `blackcube-hazeltree` — children, parent, siblings — with the visibility and the cache
of the records.

## Cache

`one()` and `all()` of a query that carries `cache()` are kept in the cache dcore was given; `count()` and `exists()`
never are, nor the absence of a row.

- Key: `<cache_prefix>dcore.<table>.<sha1 of the method and the SQL>`.
- A kept result is good as long as `MAX(dateUpdate)` of its table does not change; the date is read once in a scope.
- The writes of this crate forget the dates its scope has read; `scope.forget_table_updates()` does it after a write of
  the application.

As in the PHP, a write the date does not show is not seen before the hour is over: a row changed by hand in the
database, or the deletion of a row that was not the last one updated.

## Search

```rust,no_run
use blackcube_dcore::{DcoreError, DcoreScope};

async fn search(scope: &DcoreScope) -> Result<(), DcoreError> {
    let found = scope.entities().search_contents("unicorn").await?;
    let count = found.clone().count().await?;
    let page = found.limit(20).offset(20).all().await?;

    println!("{} of {count}", page.len());

    Ok(())
}
```

`search_contents()` and `search_tags()` give the contents and the tags that hold a text, the ones that hold it the most
first: in their name, in the texts of their schema and in the ones of their blocs, whatever the case. The text is taken
as it is: `%` and `_` are characters.
