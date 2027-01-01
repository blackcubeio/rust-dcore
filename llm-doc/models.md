# dcore — Models

`blackcube_dcore::models::<module>`: `Entity`, `Model`, `ActiveModel`, `Column`, as sea-orm names them. Field names are the columns in snake_case (`slugId` → `slug_id`); `extras` is the column `_extras`. Every table has `date_create: NaiveDateTime` and `date_update: Option<NaiveDateTime>`, set in `before_save()`.

## Tables

| Module | Table | Fields | Relations |
|---|---|---|---|
| `content` | `contents` | `id`, `name: Option`, `slug_id`, `language_id`, `translation_group_id`, `type_id`, `elastic_schema_id` (all `Option`), `path`, `left`, `right`, `level`, `active`, `date_start`, `date_end`, `extras` | `slug`, `r#type`, `language`, `translation_group`, `blocs`, `authors` (both in their order), `tags`, `translations`, `content_blocs`, `content_authors`, `content_tags` |
| `tag` | `tags` | the ones of `content` without the dates; `name: String` | `slug`, `r#type`, `language`, `translation_group`, `blocs`, `authors`, `contents`, `translations`, `tag_blocs`, `tag_authors`, `content_tags` |
| `bloc` | `blocs` | `id`, `elastic_schema_id`, `extras`, `active` | `elastic_schema`, `contents`, `tags`, `xeos`, `content_blocs`, `tag_blocs`, `xeo_blocs` |
| `slug` | `slugs` | `id`, `host_id`, `path`, `target_url`, `http_code`, `active` | `host`, `content`, `tag`, `xeo`, `sitemap` |
| `xeo` | `xeos` | `id`, `slug_id`, `canonical_slug_id`, `title`, `image`, `description`, `noindex`, `nofollow`, `og`, `og_type`, `twitter`, `twitter_card`, `jsonld_type`, `speakable`, `keywords`, `accessible_for_free`, `active` | `slug`, `blocs`, `xeo_blocs` |
| `sitemap` | `sitemaps` | `id`, `slug_id`, `frequency`, `priority: Option<f32>`, `active` | `slug` |
| `global_xeo` | `globalXeos` | key `host_id` + `kind`; `name`, `elastic_schema_id`, `active`, `extras` | `elastic_schema`, `host` |
| `host` | `hosts` | `id`, `name`, `site_name`, `site_alternate_name`, `site_description`, `active` | `global_xeos` |
| `language` | `languages` | `id: String`, `name`, `main`, `active` | |
| `parameter` | `parameters` | key `domain` + `name`; `value` | |
| `menu` | `menus` | `id`, `name`, `host_id`, `language_id`, tree, `route`, `query_string`, `active` | `host`, `language` |
| `llm_menu` | `llmMenus` | `id`, `name`, `description`, `content_id`, `tag_id`, tree | `content`, `tag` |
| `r#type` | `types` | `id`, `name`, `handler`, `content_allowed`, `tag_allowed`, `no_language` (the language of an element of this type is left out of the request) | `type_elastic_schemas`, `elastic_schemas` |
| `elastic_schema` | `elasticSchemas` | `id`, `name`, `schema`, `md_mapping`, `view`, `kind`, `builtin`, `hidden`, `order`, `active` | `type_elastic_schemas`, `regular_schema_schemas`, `xeo_schema_schemas`, `types` |
| `author` | `authors` | `id`, `firstname`, `lastname`, `email`, `job_title`, `works_for`, `knows_about`, `same_as`, `url`, `image`, `active` | `contents`, `tags`, `content_authors`, `tag_authors` |
| `content_bloc`, `tag_bloc`, `xeo_bloc` | `contents_blocs`, `tags_blocs`, `xeos_blocs` | the two ids, `order` | the two records |
| `content_author`, `tag_author` | `contents_authors`, `tags_authors` | the two ids, `order` | the two records |
| `content_tag` | `contents_tags` | the two ids | the two records |
| `content_translation_group`, `tag_translation_group` | `contentTranslationGroups`, `tagTranslationGroups` | `id` | |
| `type_elastic_schema` | `types_elasticSchemas` | the two ids, `allowed` | the two records |
| `schema_schema` | `schemas_schemas` | `regular_elastic_schema_id`, `xeo_elastic_schema_id`, `mapping` | `regular_elastic_schema`, `xeo_elastic_schema` |

- A relation is `fn name(&self, records: &Records) -> ScopedQuery<…>` (`src/relations.rs`): not read until `one()` / `all()`; `publishable(true)` when `records` are the ones of `entities()`; not cached. Exception: `translations()` of a content and of a tag starts from `records.query()`, so it is cached with `entities()`; it gives nothing without a group, and never the element itself.
- Trees: `content`, `tag`, `menu`, `llm_menu`. A query of a tree is ordered by `left`.
- The Rust enums `Relation` are empty: the joins of sea-orm (`find_also_related`) are not declared.

## `Element` (`src/element.rs`)

`enum Element { Content(content::Model), Tag(tag::Model) }`, `From` both. `route()`, `id()`, `name() -> &str` (empty for a content without a name), `slug_id()`, `type_id()`, `language_id()`, `level()`, `tree_path()`, `date_update()`; relations `slug`, `r#type`, `language`, `blocs`, `authors`; `await translations(&records) -> Vec<Element>`, `await link(&records) -> Option<Link>`, `await handler(&records) -> Option<String>`.

## Free properties (`src/elastic.rs`)

`scope.elastic_schemas().await? -> Arc<ElasticSchemas>`, read once for a scope, every schema, active or not.

| Call | Result |
|---|---|
| `schemas.read(&record) -> Elastic` | the properties of a `content`, `tag`, `bloc`, `global_xeo` model or of an `Element` (trait `ElasticRecord`) |
| `schemas.get(id)`, `schemas.iter()` | `ElasticSchema`: `record`, `names()`, `json()` |
| `elastic.get(name) -> Option<&Value>` | `None` without a value, for `null`, and for a name the schema does not have; the case of the name does not matter |
| `elastic.text(name) -> Option<String>` | as PHP casts it: `2.0` → `2`, `true` → `1`, `false` → an empty text; `None` for a list and an object |
| `elastic.set(name, value) -> bool` | `false`, and nothing set, when the schema does not have the name |
| `elastic.to_json() -> String` | what to write in `extras`: the properties of the schema that have a value, in its order; without a schema, what was read |

Nothing validates a value against the schema.

## Writing

Insert and update: the `ActiveModel` of sea-orm on `scope.database()`. `insert()` sets both dates, unless `date_create` is given; `update()` sets `date_update`. A tree row inserted alone is a root; `hazeltree::HazeltreeActiveModel` gives `save_into()`, `save_before()`, `save_after()`, `delete_node()`.

### Ordered links (`src/ordered.rs`)

`content.ordered_blocs(&scope)`, `tag.ordered_blocs(&scope)`, `xeo.ordered_blocs(&scope)`, `content.ordered_authors(&scope)`, `tag.ordered_authors(&scope)` → `OrderedLinks`. The ids are the ones of the blocs or of the authors.

| Method | Behaviour |
|---|---|
| `attach(id, place: Option<i32>)` | at the place, the others moved down; last without a place or with one outside `1..=count + 1`; nothing when already linked |
| `detach(id)` | the others move up; a bloc is deleted, an author is not |
| `move_to(id, place)` | the place is kept between 1 and the count; nothing when not linked |
| `move_up(id)`, `move_down(id)` | exchanges with the neighbour; nothing at an end |
| `renumber()` | 1, 2, 3… in the present order |
| `count()`, `contains(id)` | |

### Tags, translations, deletion (`src/element_writing.rs`)

| Method | Behaviour |
|---|---|
| `content.attach_tag(&scope, tag_id)`, `detach_tag`, `has_tag`, `sync_tags(&scope, &[i64])` | `sync_tags` leaves these tags and no other; it is not one transaction |
| `link_translation(&scope, id)` (content, tag) | the two share a group, made when neither has one; both are read again first |
| `unlink_translation(&scope, id)` | takes the element `id` out of the group of `self`; `self.id` for itself. A group left with one element is deleted |
| `delete_with_belongings(self, &scope) -> u64` | the element and its subtree, the slug of the element (its Xeo and its sitemap go by the foreign keys), the blocs of the subtree no other content or tag holds, its translation group when it is left empty. The slugs of the descendants stay, as in PHP. Gives how many elements were deleted |

`TranslationError`: `NotFound`, `SameLanguage`, `DifferentLevels` (two tags at different levels of the tree), `BothHaveTranslations`, `LanguageTaken`, `NoTranslation`, `NotATranslation`; in `DcoreError::Translation`. The messages are not the ones of PHP.

Each method is a transaction, `sync_tags` apart, and ends with `scope.forget_table_updates()`.
