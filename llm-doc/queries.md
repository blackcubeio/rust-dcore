# dcore — Queries

## `Records` (`src/records.rs`)

| Method | Behaviour |
|---|---|
| `query::<E>() -> ScopedQuery<E>` | the rows of a table; with `entities()`, `publishable(true)` and `cache(Some(3600 s))` — `llm_menu` is cached and not filtered (`DcoreEntity::is_publishable()`) |
| `navigate(select: HazeltreeSelect<E>) -> Result<ScopedQuery<E>>` | the same on a navigation of a tree: `records.navigate(page.relative_query().children())?` |
| `element`, `url`, `urls`, `first_url`, `element_of_handler` | `links.md` |
| `search_contents`, `search_tags` | below |
| `scope()`, `kind()` | |

## `ScopedQuery<E>` (`src/scoped_query.rs`)

Consumed and given back by each method; `Clone`. A scope that reads a column the table does not have does nothing.

| Scope | Condition |
|---|---|
| `active(v)` | `active = v` |
| `language(id)` | `languageId = id` |
| `at_date(date)` | none: the date `available` / `publishable` compare with, `Y-m-d` or `Y-m-d H:i:s`, in place of `NOW()` |
| `available(true)` | `active = true AND (dateStart IS NULL OR dateStart <= date) AND (dateEnd IS NULL OR dateEnd >= date)` |
| `available(false)` | `active = false AND (dateStart > date OR dateEnd < date)` |
| `publishable(v)` | in a tree, `NOT EXISTS` (`EXISTS` for `false`) an ancestor, the row itself included, that is not active or outside its dates; otherwise `available(v)` |
| `cache(ttl: Option<Duration>)` | none: `one()` and `all()` go through the cache |

Preview (`dcore.scope(Some(&PreviewData))`): on for any `active` but `false`, `null` and none. On without a date, the visibility filters nothing; on with `simulate_date`, `active` is not looked at and the windows are compared with that date, which wins over `at_date()`.

Other methods: `filter(condition)`, `order_by(expression, Order)` (the first call removes the order of the tree), `limit`, `offset`, `none()` (reads nothing), `modify(|select| …)`, `into_select()` (the `Select` of sea-orm; the cache is lost). Reading: `all()`, `one()`, `count()`, `exists()`.

`NOW()` is the clock of the session: the application must set its time zone, sqlx opens it in UTC (`integration.md`).

Pagination: `query.clone().count()`, then `limit()` / `offset()`; or `into_select().paginate(…)` of sea-orm. `ActiveQueryPaginator` of PHP is not ported.

## Cache

- Only with a `cache` in the configuration. `one()` and `all()` only; the absence of a row is not kept.
- Key: `<cache_prefix>dcore.<table with its prefix>.<sha1 of "<method>:<SQL>">`; `cache_prefix` is `rust.` by default.
- Value: JSON, the result and the `MAX(dateUpdate)` of the table when it was read. Served while that date is the same. An entry that does not read — another version of the application — is read again from the database.
- `MAX(dateUpdate)` is read once for a table and a scope. `forget_table_updates()` clears it.
- Not seen before the ttl is over, as in PHP: a row written without its date, the deletion of a row that did not carry the latest date, two writes within the same second.
- The dependency is the table read alone: a condition on another table (`modify()` with a join) is not followed.
- The `simulate_date` of a preview and the date of `at_date()` are in the SQL, so in the key; `NOW()` is not: a page whose window opens is seen at most one ttl later.

## Search (`src/search.rs`)

`records.search_contents(text).await? -> ScopedQuery<content::Entity>`, `search_tags(text)`. Relevance = the number of times the text is in the name, in the text properties of the schemas of kind `page` and `common`, and in the ones of kind `bloc` and `common` of its blocs; lower case on both sides. A text property has the type `string` and no format, or the format `textarea` or `wysiwyg`, in an active schema. Rows of relevance 0 are left out, the others come the most relevant first; two of the same relevance come in no given order. The relevance is not given. Needs `JSON_VALUE` (MySQL 8.0.21, MariaDB 10.2.3).
