//! What is written: the blocs and the authors in their order, the tags, the translations, what goes with a deleted
//! element, against the state the PHP left after each gesture (`php-ordered.json`, `php-tags.json`,
//! `php-translations.json`, `php-cascade.json`).

mod support;

use blackcube_dcore::hazeltree::HazeltreeActiveModel;
use blackcube_dcore::models::*;
use blackcube_dcore::{Dcore, DcoreEntity, DcoreError, DcoreScope};
use sea_orm::{ActiveModelTrait, ActiveValue::Set, ColumnTrait, Order, TryIntoModel};
use serde_json::{Value, json};
use support::{dcore, execute, fixture, insert_rows, node};

const CREATED: &str = "2026-01-01 00:00:00";

async fn write_rows(dcore: &Dcore, table: &str, rows: Vec<Value>) {
    let rows = rows.into_iter().map(|mut row| {
        row["dateCreate"] = CREATED.into();

        row
    });

    insert_rows(dcore.database(), table, &rows.collect::<Vec<Value>>()).await;
}

async fn find<E>(scope: &DcoreScope, id: i64) -> E::Model
where
    E: DcoreEntity<PrimaryKey: sea_orm::PrimaryKeyTrait<ValueType = i64>>,
{
    E::find_by_id(id)
        .one(scope.database())
        .await
        .expect("a row")
        .expect("a row")
}

/// The positions, in a list of ids, of the rows that are still in a table.
async fn living<E: DcoreEntity>(scope: &DcoreScope, id: E::Column, ids: &[i64]) -> Vec<usize> {
    let mut living = Vec::new();

    for (position, value) in ids.iter().enumerate() {
        if scope
            .models()
            .query::<E>()
            .filter(id.eq(*value))
            .exists()
            .await
            .expect("a row")
        {
            living.push(position);
        }
    }

    living
}

#[tokio::test]
async fn the_blocs_and_the_authors_stay_in_the_order_of_the_php() {
    let (dcore, _guard) = dcore().await;
    let scope = dcore.scope(None);
    let measured: Value = fixture("php-ordered.json");
    let bloc_ids = (1..=6).collect::<Vec<i64>>();
    let author_ids = (1..=3).collect::<Vec<i64>>();

    write_rows(&dcore, "contents", vec![node("1", json!({"id": 1, "name": "Holder"}))]).await;
    write_rows(
        &dcore,
        "blocs",
        bloc_ids
            .iter()
            .map(|id| json!({"id": id, "elasticSchemaId": 1}))
            .collect(),
    )
    .await;
    write_rows(
        &dcore,
        "authors",
        author_ids
            .iter()
            .map(|id| json!({"id": id, "firstname": "A", "lastname": "B"}))
            .collect(),
    )
    .await;

    let holder = find::<content::Entity>(&scope, 1).await;
    let blocs = holder.ordered_blocs(&scope);
    let authors = holder.ordered_authors(&scope);

    for gesture in measured["gestures"].as_array().expect("the gestures") {
        let id = gesture["target"].as_i64().unwrap_or_default() + 1;
        let place = gesture["position"]
            .as_i64()
            .map(|place| i32::try_from(place).expect("a place"));

        match gesture["method"].as_str().expect("a method") {
            "attachBloc" => blocs.attach(id, place).await,
            "moveBloc" => blocs.move_to(id, place.expect("a place")).await,
            "moveBlocUp" => blocs.move_up(id).await,
            "moveBlocDown" => blocs.move_down(id).await,
            "detachBloc" => blocs.detach(id).await,
            "reorderBlocs" => blocs.renumber().await,
            "attachAuthor" => authors.attach(id, place).await,
            "moveAuthor" => authors.move_to(id, place.expect("a place")).await,
            "moveAuthorUp" => authors.move_up(id).await,
            "moveAuthorDown" => authors.move_down(id).await,
            "detachAuthor" => authors.detach(id).await,
            "reorderAuthors" => authors.renumber().await,
            // The gesture of the measure itself: each place is ten times what it was
            "scatterBlocs" => {
                execute(
                    dcore.database(),
                    "UPDATE `rustDcore_contents_blocs` SET `order` = `order` * 10",
                )
                .await;

                Ok(())
            }
            "scatterAuthors" => {
                execute(
                    dcore.database(),
                    "UPDATE `rustDcore_contents_authors` SET `order` = `order` * 10",
                )
                .await;

                Ok(())
            }
            other => panic!("the gesture {other} is not played"),
        }
        .expect("the gesture");

        let models = scope.models();
        let held_blocs = holder
            .content_blocs(&models)
            .order_by(content_bloc::Column::Order, Order::Asc)
            .all()
            .await
            .expect("the blocs");
        let held_authors = holder
            .content_authors(&models)
            .order_by(content_author::Column::Order, Order::Asc)
            .all()
            .await
            .expect("the authors");
        let mut has_author = Vec::new();
        for id in &author_ids {
            has_author.push(authors.contains(*id).await.expect("an author"));
        }
        let state = json!({
            "blocs": held_blocs.iter().map(|link| json!([link.bloc_id - 1, link.order])).collect::<Vec<Value>>(),
            "authors": held_authors.iter().map(|link| json!([link.author_id - 1, link.order])).collect::<Vec<Value>>(),
            "blocCount": blocs.count().await.expect("a count"),
            "authorCount": authors.count().await.expect("a count"),
            "hasAuthor": has_author,
            "livingBlocs": living::<bloc::Entity>(&scope, bloc::Column::Id, &bloc_ids).await,
            "livingAuthors": living::<author::Entity>(&scope, author::Column::Id, &author_ids).await,
        });

        assert_eq!(
            state, gesture["state"],
            "{} {} {}",
            gesture["method"], gesture["target"], gesture["position"]
        );
    }
}

#[tokio::test]
async fn the_tags_of_a_content_are_the_ones_of_the_php() {
    let (dcore, _guard) = dcore().await;
    let scope = dcore.scope(None);
    let measured: Value = fixture("php-tags.json");

    write_rows(&dcore, "contents", vec![node("1", json!({"id": 1, "name": "Holder"}))]).await;
    write_rows(
        &dcore,
        "tags",
        (1..=5)
            .map(|id| node(&id.to_string(), json!({"id": id, "name": "Tag"})))
            .collect(),
    )
    .await;

    let holder = find::<content::Entity>(&scope, 1).await;

    for gesture in measured["gestures"].as_array().expect("the gestures") {
        let ids = gesture["targets"]
            .as_array()
            .expect("the targets")
            .iter()
            .map(|target| target.as_i64().expect("a tag") + 1);
        let ids = ids.collect::<Vec<i64>>();

        match gesture["method"].as_str().expect("a method") {
            "attachTag" => holder.attach_tag(&scope, ids[0]).await,
            "detachTag" => holder.detach_tag(&scope, ids[0]).await,
            _ => holder.sync_tags(&scope, &ids).await,
        }
        .expect("the gesture");

        let links = holder
            .content_tags(&scope.models())
            .order_by(content_tag::Column::TagId, Order::Asc)
            .all()
            .await
            .expect("the tags");
        let mut has_tag = Vec::new();
        for id in 1..=5 {
            has_tag.push(holder.has_tag(&scope, id).await.expect("a tag"));
        }
        let state = json!({
            "tags": links.iter().map(|link| link.tag_id - 1).collect::<Vec<i64>>(),
            "tagCount": links.len(),
            "hasTag": has_tag,
            "livingTags": living::<tag::Entity>(&scope, tag::Column::Id, &[1, 2, 3, 4, 5]).await,
        });

        assert_eq!(state, gesture["state"], "{} {}", gesture["method"], gesture["targets"]);
    }
}

/// The gestures the PHP plays on a record whose group is out of date in its memory: here the record is read again.
const STALE: [usize; 3] = [14, 18, 19];

macro_rules! play_translations {
    ($scope:expr, $measured:expr, $module:ident, $group:ident, $stale:expr) => {
        let scope: &DcoreScope = $scope;
        let mut seen: Vec<i64> = Vec::new();

        for (index, gesture) in $measured["gestures"]
            .as_array()
            .expect("the gestures")
            .iter()
            .enumerate()
        {
            if $stale.contains(&index) == false {
                let on = gesture["on"].as_i64().expect("a record") + 1;
                let record = find::<$module::Entity>(scope, on).await;
                let value = &gesture["target"]["value"];
                let target = match gesture["target"]["kind"].as_str().expect("a kind") {
                    "none" => on,
                    "missingId" => 999_999_999,
                    "language" | "languageObject" => {
                        let translations = record
                            .translations(&scope.models())
                            .language(value.as_str().expect("a language"));

                        translations
                            .one()
                            .await
                            .expect("a translation")
                            .map_or(999_999_999, |translation| translation.id)
                    }
                    _ => value.as_i64().expect("a record") + 1,
                };
                let result = match gesture["method"] == "linkTranslation" {
                    true => record.link_translation(scope, target).await,
                    false => record.unlink_translation(scope, target).await,
                };
                let expected = gesture["error"]["message"].as_str().map(|message| match message {
                    message if message.contains("is not in a") => "The element has no translation",
                    message if message.contains("not found") => "The translation was not found",
                    message if message.contains("same language") => "The two elements have the same language",
                    message if message.contains("already exists") => "There already is a translation in this language",
                    message if message.contains("both") => {
                        "Each of the two elements already has translations of its own"
                    }
                    message if message.contains("tree levels") => "The two tags are not at the same level of the tree",
                    _ => "The two elements are not translations of each other",
                });
                let raised = result.err().map(|error| error.to_string());
                assert_eq!(raised.as_deref(), expected, "{index}: {gesture}");

                let mut stored = Vec::new();
                for id in 1..=6 {
                    let group_id = find::<$module::Entity>(scope, id).await.translation_group_id;

                    stored.push(group_id.map(|group_id| {
                        seen.iter().position(|known| *known == group_id).unwrap_or_else(|| {
                            seen.push(group_id);

                            seen.len() - 1
                        })
                    }));
                }
                assert_eq!(json!(stored), gesture["state"]["stored"], "{index}: {gesture}");
                let groups = living::<$group::Entity>(scope, $group::Column::Id, &seen).await;
                assert_eq!(json!(groups), gesture["state"]["groups"], "{index}: {gesture}");
            }
        }
    };
}

#[tokio::test]
async fn the_translations_are_linked_as_the_php_does() {
    let (dcore, _guard) = dcore().await;
    let scope = dcore.scope(None);
    let measured: Value = fixture("php-translations.json");
    let languages = ["fr", "fr", "en", "es", "de", "it"];
    let contents = (1..=6).map(|id: usize| {
        node(
            &id.to_string(),
            json!({"id": id, "name": "C", "languageId": languages[id - 1]}),
        )
    });
    // The fifth tag is under the first one, the others are roots
    let tags = [
        ("1", "fr"),
        ("2", "fr"),
        ("3", "en"),
        ("4", "es"),
        ("1.1", "de"),
        ("5", "it"),
    ];
    let tags = tags.iter().enumerate().map(|(position, (path, language_id))| {
        node(
            path,
            json!({"id": position + 1, "name": "T", "languageId": language_id}),
        )
    });

    write_rows(&dcore, "contents", contents.collect()).await;
    write_rows(&dcore, "tags", tags.collect()).await;

    play_translations!(&scope, measured["contents"], content, content_translation_group, STALE);
    play_translations!(&scope, measured["tags"], tag, tag_translation_group, [usize::MAX]);
}

#[tokio::test]
async fn a_deleted_element_takes_with_it_what_the_php_deletes() {
    let (dcore, _guard) = dcore().await;
    let scope = dcore.scope(None);
    let measured: Value = fixture("php-cascade.json");
    let names = ["parent", "deleted", "child", "sibling"];
    let slug_names = ["deleted", "child", "sibling"];
    let bloc_names = [
        "content own",
        "content shared",
        "content child",
        "both trees",
        "tag own",
        "tag shared",
        "tag child",
    ];
    // The slugs 1 to 3 are the ones of the contents, 11 to 13 the ones of the tags
    let slug_ids = [1, 2, 3, 11, 12, 13];
    let elements = |first_slug: i64| {
        vec![
            node("1", json!({"id": 1, "name": "parent", "languageId": "fr"})),
            node(
                "1.1",
                json!({"id": 2, "name": "deleted", "languageId": "fr", "slugId": first_slug, "translationGroupId": 1}),
            ),
            node(
                "1.1.1",
                json!({"id": 3, "name": "child", "languageId": "fr", "slugId": first_slug + 1, "translationGroupId": 2}),
            ),
            node(
                "1.2",
                json!({"id": 4, "name": "sibling", "languageId": "en", "slugId": first_slug + 2, "translationGroupId": 1}),
            ),
        ]
    };

    write_rows(
        &dcore,
        "slugs",
        slug_ids
            .iter()
            .map(|id| json!({"id": id, "path": format!("/{id}")}))
            .collect(),
    )
    .await;
    write_rows(
        &dcore,
        "xeos",
        slug_ids
            .iter()
            .map(|id| json!({"id": id, "slugId": id, "active": 1}))
            .collect(),
    )
    .await;
    write_rows(
        &dcore,
        "sitemaps",
        slug_ids
            .iter()
            .map(|id| json!({"id": id, "slugId": id, "active": 1}))
            .collect(),
    )
    .await;
    write_rows(
        &dcore,
        "contentTranslationGroups",
        vec![json!({"id": 1}), json!({"id": 2})],
    )
    .await;
    write_rows(&dcore, "tagTranslationGroups", vec![json!({"id": 1}), json!({"id": 2})]).await;
    write_rows(&dcore, "contents", elements(1)).await;
    write_rows(&dcore, "tags", elements(11)).await;
    write_rows(
        &dcore,
        "blocs",
        (1..=7).map(|id| json!({"id": id, "elasticSchemaId": 1})).collect(),
    )
    .await;
    let links = |owner: &str, links: [(i64, i64, i32); 5]| {
        links
            .iter()
            .map(|(id, bloc_id, order)| json!({owner: id, "blocId": bloc_id, "order": order}))
            .collect::<Vec<Value>>()
    };
    write_rows(
        &dcore,
        "contents_blocs",
        links("contentId", [(2, 1, 1), (2, 2, 2), (2, 4, 3), (4, 2, 1), (3, 3, 1)]),
    )
    .await;
    write_rows(
        &dcore,
        "tags_blocs",
        links("tagId", [(2, 5, 1), (2, 6, 2), (2, 4, 3), (4, 6, 1), (3, 7, 1)]),
    )
    .await;
    write_rows(&dcore, "contents_tags", vec![json!({"contentId": 2, "tagId": 2})]).await;

    let state = async || {
        let named = |positions: Vec<usize>, names: &[&str]| {
            positions
                .into_iter()
                .map(|position| json!(names[position]))
                .collect::<Vec<Value>>()
        };
        let (content_slugs, tag_slugs) = slug_ids.split_at(3);
        let models = scope.models();

        json!({
            "contents": named(living::<content::Entity>(&scope, content::Column::Id, &[1, 2, 3, 4]).await, &names),
            "contentSlugs": named(living::<slug::Entity>(&scope, slug::Column::Id, content_slugs).await, &slug_names),
            "contentXeos": named(living::<xeo::Entity>(&scope, xeo::Column::SlugId, content_slugs).await, &slug_names),
            "contentSitemaps": named(living::<sitemap::Entity>(&scope, sitemap::Column::SlugId, content_slugs).await, &slug_names),
            "contentGroups": named(living::<content_translation_group::Entity>(&scope, content_translation_group::Column::Id, &[1, 2]).await, &["shared", "alone"]),
            "tags": named(living::<tag::Entity>(&scope, tag::Column::Id, &[1, 2, 3, 4]).await, &names),
            "tagSlugs": named(living::<slug::Entity>(&scope, slug::Column::Id, tag_slugs).await, &slug_names),
            "tagXeos": named(living::<xeo::Entity>(&scope, xeo::Column::SlugId, tag_slugs).await, &slug_names),
            "tagSitemaps": named(living::<sitemap::Entity>(&scope, sitemap::Column::SlugId, tag_slugs).await, &slug_names),
            "tagGroups": named(living::<tag_translation_group::Entity>(&scope, tag_translation_group::Column::Id, &[1, 2]).await, &["shared", "alone"]),
            "blocs": named(living::<bloc::Entity>(&scope, bloc::Column::Id, &[1, 2, 3, 4, 5, 6, 7]).await, &bloc_names),
            "contentBlocs": models.query::<content_bloc::Entity>().count().await.expect("a count"),
            "tagBlocs": models.query::<tag_bloc::Entity>().count().await.expect("a count"),
            "contentTags": models.query::<content_tag::Entity>().count().await.expect("a count"),
        })
    };

    assert_eq!(state().await, measured["initial"]);
    let deleted = find::<content::Entity>(&scope, 2)
        .await
        .delete_with_belongings(&scope)
        .await
        .expect("the deletion");
    assert_eq!(
        json!({"returned": deleted, "state": state().await}),
        measured["content"]
    );
    let deleted = find::<tag::Entity>(&scope, 2)
        .await
        .delete_with_belongings(&scope)
        .await
        .expect("the deletion");
    assert_eq!(json!({"returned": deleted, "state": state().await}), measured["tag"]);
}

#[tokio::test]
async fn a_gesture_that_fails_leaves_the_rows_as_they_were() {
    let (dcore, _guard) = dcore().await;
    let scope = dcore.scope(None);

    write_rows(&dcore, "contents", vec![node("1", json!({"id": 1, "name": "Holder"}))]).await;
    write_rows(
        &dcore,
        "blocs",
        vec![
            json!({"id": 1, "elasticSchemaId": 1}),
            json!({"id": 2, "elasticSchemaId": 1}),
        ],
    )
    .await;

    let blocs = find::<content::Entity>(&scope, 1).await.ordered_blocs(&scope);
    blocs.attach(1, None).await.expect("a bloc");
    blocs.attach(2, None).await.expect("a bloc");

    // The two rows are moved down, then the base refuses a bloc that does not exist
    assert!(matches!(blocs.attach(3, Some(1)).await, Err(DcoreError::Db(_))));
    let links = scope
        .models()
        .query::<content_bloc::Entity>()
        .order_by(content_bloc::Column::Order, Order::Asc)
        .all()
        .await;
    let links = links
        .expect("the blocs")
        .iter()
        .map(|link| (link.bloc_id, link.order))
        .collect::<Vec<(i64, i32)>>();
    assert_eq!(links, [(1, 1), (2, 2)]);
}

#[tokio::test]
async fn a_written_row_carries_its_dates() {
    let (dcore, _guard) = dcore().await;
    let new = slug::ActiveModel {
        host_id: Set(1),
        path: Set("a".to_owned()),
        active: Set(true),
        ..Default::default()
    };
    let inserted = new.insert(dcore.database()).await.expect("a slug");
    assert_eq!(inserted.date_update, Some(inserted.date_create));

    execute(
        dcore.database(),
        "UPDATE `rustDcore_slugs` SET `dateCreate` = '2020-01-01', `dateUpdate` = '2020-01-01'",
    )
    .await;
    let slug = find::<slug::Entity>(&dcore.scope(None), inserted.id).await;
    let mut slug = slug::ActiveModel::from(slug);
    slug.path = Set("b".to_owned());
    let updated = slug.update(dcore.database()).await.expect("a slug");
    assert_eq!(updated.date_create.to_string(), "2020-01-01 00:00:00");
    assert!(updated.date_update > Some(updated.date_create));

    let root = content::ActiveModel {
        name: Set(Some("Root".to_owned())),
        active: Set(true),
        ..Default::default()
    };
    let root = root.insert(dcore.database()).await.expect("a content");
    assert_eq!((root.path.as_str(), root.date_update), ("1", Some(root.date_create)));
}

#[tokio::test]
async fn a_search_finds_what_the_php_finds() {
    let (dcore, _guard) = dcore().await;
    let measured: Value = fixture("php-search.json");
    let schemas = measured["schemas"].as_array().expect("the schemas").iter().enumerate().map(|(position, schema)| {
        json!({"id": 101 + position, "name": schema[0], "kind": schema[1], "active": schema[2], "schema": schema[3]})
    });

    // The schemas the tables already hold are set aside, as the measure did
    execute(dcore.database(), "UPDATE `rustDcore_elasticSchemas` SET `active` = 0").await;
    write_rows(&dcore, "elasticSchemas", schemas.collect()).await;
    write_rows(
        &dcore,
        "blocs",
        vec![
            json!({"id": 1, "elasticSchemaId": 102, "_extras": {"blocTitle": "lumen heading", "blocBody": "lumen\nlumen"}}),
            json!({"id": 2, "elasticSchemaId": 102, "_extras": {"blocTitle": "nothing", "blocBody": "lumenlumen"}}),
        ],
    )
    .await;
    for (table, blocs, owner) in [
        ("contents", "contents_blocs", "contentId"),
        ("tags", "tags_blocs", "tagId"),
    ] {
        let elements = [
            json!({"name": "Lumen once"}),
            json!({"name": "Lumen and lumen again"}),
            json!({"name": "Plain title holder", "elasticSchemaId": 101, "_extras": {"title": "A LUMEN title", "description": "<p>lumen, Lumen and lUmEn</p>"}}),
            json!({"name": "Plain bloc holder"}),
            json!({"name": "Plain file holder", "elasticSchemaId": 103, "_extras": {"image": "/uploads/lumen.jpg", "caption": "no match here"}}),
            json!({"name": "Plain common holder", "elasticSchemaId": 104, "_extras": {"note": "lumen in a common schema", "count": 3, "when": "2026-01-01"}}),
            json!({"name": "Lumen hidden", "active": 0}),
            json!({"name": "100% of_it's \\here"}),
            json!({"name": "Nothing to find"}),
        ];
        let elements = elements.into_iter().zip(1..).map(|(mut row, id)| {
            row["id"] = id.into();

            node(&i32::to_string(&id), row)
        });

        write_rows(&dcore, table, elements.collect()).await;
        write_rows(
            &dcore,
            blocs,
            vec![
                json!({owner: 4, "blocId": 1, "order": 1}),
                json!({owner: 4, "blocId": 2, "order": 2}),
            ],
        )
        .await;
    }

    // Two elements found as many times come in an order nothing tells: the names are compared sorted
    let sorted = |mut names: Vec<String>| {
        names.sort();

        names
    };
    let scope = dcore.scope(None);
    for case in measured["searches"].as_array().expect("the searches") {
        let search = case["search"].as_str().expect("a text");
        let expected = |name: &str| {
            case[name]
                .as_array()
                .expect("the rows")
                .iter()
                .map(|row| row[0].as_str().expect("a name").to_owned())
                .collect::<Vec<String>>()
        };

        for (kind, records) in [("Entity", scope.entities()), ("Model", scope.models())] {
            let contents = records
                .search_contents(search)
                .await
                .expect("a query")
                .all()
                .await
                .expect("the contents");
            let contents = contents
                .into_iter()
                .filter_map(|content| content.name)
                .collect::<Vec<String>>();
            let tags = records
                .search_tags(search)
                .await
                .expect("a query")
                .all()
                .await
                .expect("the tags");
            let tags = tags.into_iter().map(|tag| tag.name).collect::<Vec<String>>();

            let found = records.search_contents(search).await.expect("a query");
            assert_eq!(found.count().await.expect("a count"), contents.len() as u64, "{search}");
            assert_eq!(
                contents.first(),
                expected(&format!("content, {kind}")).first(),
                "{search}"
            );
            assert_eq!(
                sorted(contents),
                sorted(expected(&format!("content, {kind}"))),
                "{search}"
            );
            assert_eq!(sorted(tags), sorted(expected(&format!("tag, {kind}"))), "{search}");
        }
    }
}

#[tokio::test]
async fn an_element_is_written_under_another() {
    let (dcore, _guard) = dcore().await;
    let database = dcore.database();
    let root = content::ActiveModel {
        name: Set(Some("Root".to_owned())),
        ..Default::default()
    };
    let mut root = content::ActiveModel::from(root.insert(database).await.expect("a content"));
    let mut about = content::ActiveModel {
        name: Set(Some("About".to_owned())),
        ..Default::default()
    };

    about.save_into(database, &mut root).await.expect("a child");
    let about = about.try_into_model().expect("a content");
    assert_eq!((about.path.as_str(), about.level), ("1.1", 2));
    assert_eq!(about.date_update, Some(about.date_create));
}
