# Models

One module for each table, under `blackcube_dcore::models`, with the names of sea-orm: `Entity`, `Model`, `ActiveModel`,
`Column`.

`author`, `bloc`, `content`, `content_author`, `content_bloc`, `content_tag`, `content_translation_group`,
`elastic_schema`, `global_xeo`, `host`, `language`, `llm_menu`, `menu`, `parameter`, `schema_schema`, `sitemap`, `slug`,
`tag`, `tag_author`, `tag_bloc`, `tag_translation_group`, `type`, `type_elastic_schema`, `xeo`, `xeo_bloc`.

`type` is a word of Rust: the module is written `r#type`.

## Read for a visitor, or for the administration

```rust,no_run
use blackcube_dcore::models::content;
use blackcube_dcore::{DcoreError, DcoreScope};
use sea_orm::ColumnTrait;

async fn read(scope: &DcoreScope) -> Result<(), DcoreError> {
    // administration: every row, never cached
    let drafts = scope.models().query::<content::Entity>().active(false).all().await?;

    // public: what a visitor may see, cached for an hour
    let entities = scope.entities();
    let page = entities.query::<content::Entity>().filter(content::Column::SlugId.eq(12)).one().await?;

    if let Some(page) = page {
        let blocs = page.blocs(&entities).all().await?;
        let tags = page.tags(&entities).all().await?;
        println!("{} drafts, {} blocs, {} tags", drafts.len(), blocs.len(), tags.len());
    }

    Ok(())
}
```

A relation is a method of the model. It is given the `Records` to read with: a relation read with `entities()` gives
what a visitor may see. It is a query, to filter and to order as any other, and is not cached.

`Element` holds a content or a tag, for what does not depend on which: `name()`, `slug_id()`, `language_id()`, `blocs()`,
`authors()`, `translations()`, `link()`, `handler()`.

## Free properties

A content, a tag, a bloc and a global Xeo carry properties described by a JSON Schema, kept in a JSON column (`extras`).

```rust,no_run
use blackcube_dcore::models::bloc;
use blackcube_dcore::{DcoreError, DcoreScope};
use sea_orm::{ActiveModelTrait, ActiveValue::Set};

async fn retitle(scope: &DcoreScope, bloc: bloc::Model) -> Result<(), DcoreError> {
    let schemas = scope.elastic_schemas().await?;
    let mut elastic = schemas.read(&bloc);

    println!("{:?}", elastic.text("title"));

    if elastic.set("title", "Another title") {
        let mut bloc = bloc::ActiveModel::from(bloc);

        bloc.extras = Set(Some(elastic.to_json()));
        bloc.update(scope.database()).await?;
        scope.forget_table_updates().await;
    }

    Ok(())
}
```

`get()` gives the JSON value, `text()` the value as the PHP writes it in a text. Only the properties of the schema are
read, their name in any case; `set()` answers `false` for a property the schema does not have. The values are not
validated against the schema.

## Writing

A row is written by the active model of sea-orm. `date_create` and `date_update` are set by the crate.

Content, Tag, Menu and LlmMenu are trees, kept by `blackcube-hazeltree`, which the crate gives as
`blackcube_dcore::hazeltree`: a new row saved alone is a root, `save_into()`, `save_before()` and `save_after()` place it
or move it with its subtree.

```rust,no_run
use blackcube_dcore::hazeltree::HazeltreeActiveModel;
use blackcube_dcore::models::content;
use blackcube_dcore::{DcoreError, DcoreScope};
use sea_orm::{ActiveModelTrait, ActiveValue::Set, TryIntoModel};

async fn write(scope: &DcoreScope, bloc_id: i64, author_id: i64, french_id: i64) -> Result<(), DcoreError> {
    let database = scope.database();
    let root = content::ActiveModel { name: Set(Some("Root".to_owned())), active: Set(true), ..Default::default() };
    let mut root = content::ActiveModel::from(root.insert(database).await?);
    let mut about = content::ActiveModel {
        name: Set(Some("About".to_owned())),
        language_id: Set(Some("en".to_owned())),
        active: Set(true),
        ..Default::default()
    };

    about.save_into(database, &mut root).await?;

    let about = about.try_into_model()?;
    let blocs = about.ordered_blocs(scope);
    blocs.attach(bloc_id, None).await?; // the last one; Some(1) puts it first
    blocs.move_up(bloc_id).await?;

    about.ordered_authors(scope).attach(author_id, None).await?;
    about.sync_tags(scope, &[3, 7]).await?; // these tags, and no other
    about.link_translation(scope, french_id).await?;

    // With its descendants, its slug, the blocs nothing else holds, and its translation group when it is left empty
    let deleted = about.delete_with_belongings(scope).await?;
    println!("{deleted} contents deleted");

    Ok(())
}
```

| | |
|---|---|
| `ordered_blocs()` of a content, a tag, a Xeo; `ordered_authors()` of a content, a tag | `attach()`, `detach()`, `move_to()`, `move_up()`, `move_down()`, `renumber()`, `count()`, `contains()`. The places go from 1 to the count. Detaching a bloc deletes it; an author stays |
| `attach_tag()`, `detach_tag()`, `has_tag()`, `sync_tags()` of a content | the tags of the content |
| `link_translation()`, `unlink_translation()` of a content, a tag | one group for the translations, one element for each language; a refusal is a `TranslationError` |
| `delete_with_belongings()` of a content, a tag | the element, its subtree and what belongs to it. The slugs of its descendants stay, as in the PHP |

Each of these writes is a transaction, `sync_tags()` apart: it attaches and detaches the tags one by one. After a write made with sea-orm itself, call
`scope.forget_table_updates()` when the same request reads with `entities()` again.
