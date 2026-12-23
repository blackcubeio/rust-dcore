//! The 25 tables and their 68 relations, read for the administration and for a visitor. `php-kinds.json` holds the SQL
//! the PHP sends for each of them: it is run on the same rows, and must give the same records in the same order.

mod support;

use blackcube_dcore::models::*;
use blackcube_dcore::{DcoreEntity, Records, ScopedQuery};
use sea_orm::DatabaseConnection;
use serde_json::{Value, json};
use support::{TABLE_PREFIX, dcore, fixture, insert_rows, measured_rows, node};

/// The condition the PHP writes for a link table it read no row of: here the link table has rows.
const LINKED: [(&str, &str); 7] = [
    (
        "Content.tags",
        "`id` IN (SELECT `tagId` FROM `contents_tags` WHERE `contentId` = 12)",
    ),
    (
        "Tag.contents",
        "`id` IN (SELECT `contentId` FROM `contents_tags` WHERE `tagId` = 13)",
    ),
    (
        "Author.contents",
        "`id` IN (SELECT `contentId` FROM `contents_authors` WHERE `authorId` = 9)",
    ),
    (
        "Author.tags",
        "`id` IN (SELECT `tagId` FROM `tags_authors` WHERE `authorId` = 9)",
    ),
    (
        "Bloc.contents",
        "`id` IN (SELECT `contentId` FROM `contents_blocs` WHERE `blocId` = 6)",
    ),
    (
        "Bloc.tags",
        "`id` IN (SELECT `tagId` FROM `tags_blocs` WHERE `blocId` = 6)",
    ),
    (
        "Bloc.xeos",
        "`id` IN (SELECT `xeoId` FROM `xeos_blocs` WHERE `blocId` = 6)",
    ),
];

/// What the queries gave: how many, the ones without a row, and the ones that differ.
#[derive(Default)]
struct Report {
    compared: usize,
    without_rows: Vec<String>,
    different: Vec<String>,
}

#[tokio::test]
async fn the_tables_and_their_relations_give_the_rows_of_the_php() {
    let (dcore, _guard) = dcore().await;
    let database = dcore.database().clone();
    let scope = dcore.scope(None);
    let mut total = Report::default();

    write_rows(&database).await;
    for (kind, records) in [("Models", scope.models()), ("Entities", scope.entities())] {
        let measured: Value = fixture("php-kinds.json");
        let report = compare_all(&database, &measured[kind], &records).await;

        total.compared += report.compared;
        total.without_rows.extend(report.without_rows);
        total
            .different
            .extend(report.different.into_iter().map(|name| format!("{kind} {name}")));
    }

    assert_eq!(total.different, Vec::<String>::new());
    assert_eq!(total.compared, 2 * (25 + 68));
    assert_eq!(
        total.without_rows,
        Vec::<String>::new(),
        "a query without a row proves nothing"
    );
}

async fn compare_all(database: &DatabaseConnection, measured: &Value, records: &Records) -> Report {
    let mut report = Report::default();
    let database = Compared {
        database: database.clone(),
        records: records.clone(),
    };

    compare::<author::Entity>(&mut report, &database, &measured, "Author", |records| records.query()).await;
    compare::<bloc::Entity>(&mut report, &database, &measured, "Bloc", |records| records.query()).await;
    compare::<content::Entity>(&mut report, &database, &measured, "Content", |records| records.query()).await;
    compare::<content_author::Entity>(&mut report, &database, &measured, "ContentAuthor", |records| {
        records.query()
    })
    .await;
    compare::<content_bloc::Entity>(&mut report, &database, &measured, "ContentBloc", |records| {
        records.query()
    })
    .await;
    compare::<content_tag::Entity>(&mut report, &database, &measured, "ContentTag", |records| {
        records.query()
    })
    .await;
    compare::<content_translation_group::Entity>(
        &mut report,
        &database,
        &measured,
        "ContentTranslationGroup",
        |records| records.query(),
    )
    .await;
    compare::<elastic_schema::Entity>(&mut report, &database, &measured, "ElasticSchema", |records| {
        records.query()
    })
    .await;
    compare::<global_xeo::Entity>(&mut report, &database, &measured, "GlobalXeo", |records| {
        records.query()
    })
    .await;
    compare::<host::Entity>(&mut report, &database, &measured, "Host", |records| records.query()).await;
    compare::<language::Entity>(&mut report, &database, &measured, "Language", |records| records.query()).await;
    compare::<llm_menu::Entity>(&mut report, &database, &measured, "LlmMenu", |records| records.query()).await;
    compare::<menu::Entity>(&mut report, &database, &measured, "Menu", |records| records.query()).await;
    compare::<parameter::Entity>(&mut report, &database, &measured, "Parameter", |records| {
        records.query()
    })
    .await;
    compare::<schema_schema::Entity>(&mut report, &database, &measured, "SchemaSchema", |records| {
        records.query()
    })
    .await;
    compare::<sitemap::Entity>(&mut report, &database, &measured, "Sitemap", |records| records.query()).await;
    compare::<slug::Entity>(&mut report, &database, &measured, "Slug", |records| records.query()).await;
    compare::<tag::Entity>(&mut report, &database, &measured, "Tag", |records| records.query()).await;
    compare::<tag_author::Entity>(&mut report, &database, &measured, "TagAuthor", |records| {
        records.query()
    })
    .await;
    compare::<tag_bloc::Entity>(&mut report, &database, &measured, "TagBloc", |records| records.query()).await;
    compare::<tag_translation_group::Entity>(&mut report, &database, &measured, "TagTranslationGroup", |records| {
        records.query()
    })
    .await;
    compare::<r#type::Entity>(&mut report, &database, &measured, "Type", |records| records.query()).await;
    compare::<type_elastic_schema::Entity>(&mut report, &database, &measured, "TypeElasticSchema", |records| {
        records.query()
    })
    .await;
    compare::<xeo::Entity>(&mut report, &database, &measured, "Xeo", |records| records.query()).await;
    compare::<xeo_bloc::Entity>(&mut report, &database, &measured, "XeoBloc", |records| records.query()).await;

    let owner = owner_of::<content::Entity>(&database, "id = 12").await;
    compare::<slug::Entity>(&mut report, &database, &measured, "Content.slug", |records| {
        owner.slug(records)
    })
    .await;
    compare::<r#type::Entity>(&mut report, &database, &measured, "Content.type", |records| {
        owner.r#type(records)
    })
    .await;
    compare::<language::Entity>(&mut report, &database, &measured, "Content.language", |records| {
        owner.language(records)
    })
    .await;
    compare::<content_bloc::Entity>(&mut report, &database, &measured, "Content.contentBlocs", |records| {
        owner.content_blocs(records)
    })
    .await;
    compare::<bloc::Entity>(&mut report, &database, &measured, "Content.blocs", |records| {
        owner.blocs(records)
    })
    .await;
    compare::<content_tag::Entity>(&mut report, &database, &measured, "Content.contentTags", |records| {
        owner.content_tags(records)
    })
    .await;
    compare::<tag::Entity>(&mut report, &database, &measured, "Content.tags", |records| {
        owner.tags(records)
    })
    .await;
    compare::<content_translation_group::Entity>(
        &mut report,
        &database,
        &measured,
        "Content.contentTranslationGroup",
        |records| owner.translation_group(records),
    )
    .await;
    compare::<content::Entity>(&mut report, &database, &measured, "Content.translations", |records| {
        owner.translations(records)
    })
    .await;
    compare::<content_author::Entity>(&mut report, &database, &measured, "Content.contentAuthors", |records| {
        owner.content_authors(records)
    })
    .await;
    compare::<author::Entity>(&mut report, &database, &measured, "Content.authors", |records| {
        owner.authors(records)
    })
    .await;

    let owner = owner_of::<content_bloc::Entity>(&database, "contentId = 12 AND blocId = 6").await;
    compare::<content::Entity>(&mut report, &database, &measured, "ContentBloc.content", |records| {
        owner.content(records)
    })
    .await;
    compare::<bloc::Entity>(&mut report, &database, &measured, "ContentBloc.bloc", |records| {
        owner.bloc(records)
    })
    .await;

    let owner = owner_of::<content_tag::Entity>(&database, "contentId = 12 AND tagId = 13").await;
    compare::<content::Entity>(&mut report, &database, &measured, "ContentTag.content", |records| {
        owner.content(records)
    })
    .await;
    compare::<tag::Entity>(&mut report, &database, &measured, "ContentTag.tag", |records| {
        owner.tag(records)
    })
    .await;

    let owner = owner_of::<content_author::Entity>(&database, "contentId = 12 AND authorId = 9").await;
    compare::<content::Entity>(&mut report, &database, &measured, "ContentAuthor.content", |records| {
        owner.content(records)
    })
    .await;
    compare::<author::Entity>(&mut report, &database, &measured, "ContentAuthor.author", |records| {
        owner.author(records)
    })
    .await;

    let owner = owner_of::<tag::Entity>(&database, "id = 13").await;
    compare::<slug::Entity>(&mut report, &database, &measured, "Tag.slug", |records| {
        owner.slug(records)
    })
    .await;
    compare::<language::Entity>(&mut report, &database, &measured, "Tag.language", |records| {
        owner.language(records)
    })
    .await;
    compare::<r#type::Entity>(&mut report, &database, &measured, "Tag.type", |records| {
        owner.r#type(records)
    })
    .await;
    compare::<tag_bloc::Entity>(&mut report, &database, &measured, "Tag.tagBlocs", |records| {
        owner.tag_blocs(records)
    })
    .await;
    compare::<bloc::Entity>(&mut report, &database, &measured, "Tag.blocs", |records| {
        owner.blocs(records)
    })
    .await;
    compare::<content_tag::Entity>(&mut report, &database, &measured, "Tag.contentTags", |records| {
        owner.content_tags(records)
    })
    .await;
    compare::<content::Entity>(&mut report, &database, &measured, "Tag.contents", |records| {
        owner.contents(records)
    })
    .await;
    compare::<tag_author::Entity>(&mut report, &database, &measured, "Tag.tagAuthors", |records| {
        owner.tag_authors(records)
    })
    .await;
    compare::<author::Entity>(&mut report, &database, &measured, "Tag.authors", |records| {
        owner.authors(records)
    })
    .await;
    compare::<tag_translation_group::Entity>(
        &mut report,
        &database,
        &measured,
        "Tag.tagTranslationGroup",
        |records| owner.translation_group(records),
    )
    .await;
    compare::<tag::Entity>(&mut report, &database, &measured, "Tag.translations", |records| {
        owner.translations(records)
    })
    .await;

    let owner = owner_of::<tag_bloc::Entity>(&database, "tagId = 13 AND blocId = 6").await;
    compare::<tag::Entity>(&mut report, &database, &measured, "TagBloc.tag", |records| {
        owner.tag(records)
    })
    .await;
    compare::<bloc::Entity>(&mut report, &database, &measured, "TagBloc.bloc", |records| {
        owner.bloc(records)
    })
    .await;

    let owner = owner_of::<tag_author::Entity>(&database, "tagId = 13 AND authorId = 9").await;
    compare::<tag::Entity>(&mut report, &database, &measured, "TagAuthor.tag", |records| {
        owner.tag(records)
    })
    .await;
    compare::<author::Entity>(&mut report, &database, &measured, "TagAuthor.author", |records| {
        owner.author(records)
    })
    .await;

    let owner = owner_of::<slug::Entity>(&database, "id = 5").await;
    compare::<host::Entity>(&mut report, &database, &measured, "Slug.host", |records| {
        owner.host(records)
    })
    .await;
    compare::<xeo::Entity>(&mut report, &database, &measured, "Slug.xeo", |records| {
        owner.xeo(records)
    })
    .await;
    compare::<sitemap::Entity>(&mut report, &database, &measured, "Slug.sitemap", |records| {
        owner.sitemap(records)
    })
    .await;
    compare::<content::Entity>(&mut report, &database, &measured, "Slug.content", |records| {
        owner.content(records)
    })
    .await;
    compare::<tag::Entity>(&mut report, &database, &measured, "Slug.tag", |records| {
        owner.tag(records)
    })
    .await;

    let owner = owner_of::<sitemap::Entity>(&database, "id = 7").await;
    compare::<slug::Entity>(&mut report, &database, &measured, "Sitemap.slug", |records| {
        owner.slug(records)
    })
    .await;

    let owner = owner_of::<xeo::Entity>(&database, "id = 8").await;
    compare::<slug::Entity>(&mut report, &database, &measured, "Xeo.slug", |records| {
        owner.slug(records)
    })
    .await;
    compare::<xeo_bloc::Entity>(&mut report, &database, &measured, "Xeo.xeoBlocs", |records| {
        owner.xeo_blocs(records)
    })
    .await;
    compare::<bloc::Entity>(&mut report, &database, &measured, "Xeo.blocs", |records| {
        owner.blocs(records)
    })
    .await;

    let owner = owner_of::<r#type::Entity>(&database, "id = 3").await;
    compare::<type_elastic_schema::Entity>(
        &mut report,
        &database,
        &measured,
        "Type.typeElasticSchemas",
        |records| owner.type_elastic_schemas(records),
    )
    .await;

    let owner = owner_of::<type_elastic_schema::Entity>(&database, "typeId = 3 AND elasticSchemaId = 4").await;
    compare::<r#type::Entity>(&mut report, &database, &measured, "TypeElasticSchema.type", |records| {
        owner.r#type(records)
    })
    .await;
    compare::<elastic_schema::Entity>(
        &mut report,
        &database,
        &measured,
        "TypeElasticSchema.elasticSchema",
        |records| owner.elastic_schema(records),
    )
    .await;

    let owner = owner_of::<elastic_schema::Entity>(&database, "id = 4").await;
    compare::<type_elastic_schema::Entity>(
        &mut report,
        &database,
        &measured,
        "ElasticSchema.typeElasticSchemas",
        |records| owner.type_elastic_schemas(records),
    )
    .await;
    compare::<schema_schema::Entity>(
        &mut report,
        &database,
        &measured,
        "ElasticSchema.schemasSchemas",
        |records| owner.regular_schema_schemas(records),
    )
    .await;
    compare::<schema_schema::Entity>(
        &mut report,
        &database,
        &measured,
        "ElasticSchema.xeoSchemasSchemas",
        |records| owner.xeo_schema_schemas(records),
    )
    .await;

    let owner = owner_of::<schema_schema::Entity>(&database, "regularElasticSchemaId = 4").await;
    compare::<elastic_schema::Entity>(
        &mut report,
        &database,
        &measured,
        "SchemaSchema.regularElasticSchema",
        |records| owner.regular_elastic_schema(records),
    )
    .await;
    compare::<elastic_schema::Entity>(
        &mut report,
        &database,
        &measured,
        "SchemaSchema.xeoElasticSchema",
        |records| owner.xeo_elastic_schema(records),
    )
    .await;

    let owner = owner_of::<author::Entity>(&database, "id = 9").await;
    compare::<content_author::Entity>(&mut report, &database, &measured, "Author.contentAuthors", |records| {
        owner.content_authors(records)
    })
    .await;
    compare::<content::Entity>(&mut report, &database, &measured, "Author.contents", |records| {
        owner.contents(records)
    })
    .await;
    compare::<tag_author::Entity>(&mut report, &database, &measured, "Author.tagAuthors", |records| {
        owner.tag_authors(records)
    })
    .await;
    compare::<tag::Entity>(&mut report, &database, &measured, "Author.tags", |records| {
        owner.tags(records)
    })
    .await;

    let owner = owner_of::<xeo_bloc::Entity>(&database, "xeoId = 8 AND blocId = 6").await;
    compare::<xeo::Entity>(&mut report, &database, &measured, "XeoBloc.xeo", |records| {
        owner.xeo(records)
    })
    .await;
    compare::<bloc::Entity>(&mut report, &database, &measured, "XeoBloc.bloc", |records| {
        owner.bloc(records)
    })
    .await;

    let owner = owner_of::<bloc::Entity>(&database, "id = 6").await;
    compare::<elastic_schema::Entity>(&mut report, &database, &measured, "Bloc.elasticSchema", |records| {
        owner.elastic_schema(records)
    })
    .await;
    compare::<content_bloc::Entity>(&mut report, &database, &measured, "Bloc.contentBlocs", |records| {
        owner.content_blocs(records)
    })
    .await;
    compare::<content::Entity>(&mut report, &database, &measured, "Bloc.contents", |records| {
        owner.contents(records)
    })
    .await;
    compare::<tag_bloc::Entity>(&mut report, &database, &measured, "Bloc.tagBlocs", |records| {
        owner.tag_blocs(records)
    })
    .await;
    compare::<tag::Entity>(&mut report, &database, &measured, "Bloc.tags", |records| {
        owner.tags(records)
    })
    .await;
    compare::<xeo_bloc::Entity>(&mut report, &database, &measured, "Bloc.xeoBlocs", |records| {
        owner.xeo_blocs(records)
    })
    .await;
    compare::<xeo::Entity>(&mut report, &database, &measured, "Bloc.xeos", |records| {
        owner.xeos(records)
    })
    .await;

    let owner = owner_of::<global_xeo::Entity>(&database, "hostId = 2").await;
    compare::<host::Entity>(&mut report, &database, &measured, "GlobalXeo.host", |records| {
        owner.host(records)
    })
    .await;
    compare::<elastic_schema::Entity>(
        &mut report,
        &database,
        &measured,
        "GlobalXeo.elasticSchema",
        |records| owner.elastic_schema(records),
    )
    .await;

    let owner = owner_of::<menu::Entity>(&database, "id = 10").await;
    compare::<host::Entity>(&mut report, &database, &measured, "Menu.host", |records| {
        owner.host(records)
    })
    .await;
    compare::<language::Entity>(&mut report, &database, &measured, "Menu.language", |records| {
        owner.language(records)
    })
    .await;

    let owner = owner_of::<llm_menu::Entity>(&database, "id = 11").await;
    compare::<content::Entity>(&mut report, &database, &measured, "LlmMenu.content", |records| {
        owner.content(records)
    })
    .await;
    compare::<tag::Entity>(&mut report, &database, &measured, "LlmMenu.tag", |records| {
        owner.tag(records)
    })
    .await;

    report
}

struct Compared {
    database: DatabaseConnection,
    records: Records,
}

async fn owner_of<E: DcoreEntity>(compared: &Compared, condition: &str) -> E::Model {
    let table = E::default().table_name().to_owned();
    let sql = format!("SELECT * FROM `{table}` WHERE {condition}");

    measured_rows::<E>(&compared.database, &sql).await.remove(0)
}

async fn compare<E: DcoreEntity<Model: PartialEq>>(
    report: &mut Report,
    compared: &Compared,
    measured: &Value,
    name: &str,
    query: impl FnOnce(&Records) -> ScopedQuery<E>,
) {
    let kind = if name.contains('.') { "relations" } else { "queries" };
    let linked = LINKED
        .iter()
        .find(|(relation, _)| *relation == name)
        .map_or("1=1", |(_, linked)| linked);
    let sql = measured[kind][name]["sql"]
        .as_str()
        .expect("the SQL of the PHP")
        .replace("1=0", linked);
    let expected = measured_rows::<E>(&compared.database, &with_prefix(&sql)).await;
    let given = query(&compared.records).all().await.expect("the rows");

    report.compared += 1;
    if expected.is_empty() {
        report.without_rows.push(name.to_owned());
    }
    if given != expected {
        report
            .different
            .push(format!("{name}: {} rows, {} expected", given.len(), expected.len()));
    }
}

/// The SQL of the PHP, measured without a prefix, on the tables of the suite.
fn with_prefix(sql: &str) -> String {
    let measured: Value = fixture("php-tables.json");
    let tables = measured["tables"].as_array().expect("the tables");

    tables.iter().fold(sql.to_owned(), |sql, table| {
        let name = table["name"].as_str().expect("a name").trim_start_matches("nodeDcore_");

        sql.replace(&format!("`{name}`"), &format!("`{TABLE_PREFIX}{name}`"))
    })
}

/// The rows the relations are read from, each with visible and hidden rows beside it: inactive, out of their
/// publication window, or under an ancestor that is.
async fn write_rows(database: &DatabaseConnection) {
    let date = "2026-01-01 00:00:00";
    let dated = |mut row: Value| {
        row["dateCreate"] = date.into();

        row
    };
    let rows = |values: Vec<Value>| values.into_iter().map(dated).collect::<Vec<Value>>();

    insert_rows(
        database,
        "hosts",
        &rows(vec![
            json!({"id": 2, "name": "www.example.com", "active": 1}),
            json!({"id": 3, "name": "off.example.com", "active": 0}),
        ]),
    )
    .await;
    insert_rows(
        database,
        "slugs",
        &rows(
            (1..=14)
                .map(|id| json!({"id": id, "hostId": 2, "path": format!("p{id}"), "active": u8::from(id % 4 != 0)}))
                .collect(),
        ),
    )
    .await;
    insert_rows(
        database,
        "types",
        &rows(vec![json!({"id": 3, "name": "page"}), json!({"id": 4, "name": "news"})]),
    )
    .await;
    insert_rows(
        database,
        "types_elasticSchemas",
        &rows(
            (1..=6)
                .map(|id| json!({"typeId": 3 + id % 2, "elasticSchemaId": id, "allowed": 1}))
                .collect(),
        ),
    )
    .await;
    insert_rows(
        database,
        "schemas_schemas",
        &rows(vec![
            json!({"regularElasticSchemaId": 17, "xeoElasticSchemaId": 4, "mapping": "{}"}),
        ]),
    )
    .await;
    insert_rows(database, "contentTranslationGroups", &rows(vec![json!({"id": 14})])).await;
    insert_rows(database, "tagTranslationGroups", &rows(vec![json!({"id": 15})])).await;

    let paths = [
        "1", "1.1", "1.1.1", "1.2", "2", "2.1", "2.1.1", "3", "3.1", "4", "4.1", "5", "5.1", "5.1.1",
    ];
    let languages = ["fr", "en", "de", "es", "it"];
    let contents = (1..=14)
        .map(|id: usize| {
            let row = json!({
                "id": id, "name": format!("content {id}"), "slugId": if id == 12 { 5 } else { 20 + id }, "languageId": languages[(id + 3) % 5],
                "translationGroupId": if id >= 10 { json!(14) } else { Value::Null }, "typeId": 3 + id % 2,
                "elasticSchemaId": 4, "active": u8::from(id != 5),
                "dateStart": if id == 8 { json!("2999-01-01 00:00:00") } else { json!("2020-01-01 00:00:00") },
                "dateEnd": if id == 2 { json!("2021-01-01 00:00:00") } else { Value::Null },
                "_extras": "{}",
            });

            dated(node(paths[id - 1], row))
        })
        .collect::<Vec<Value>>();
    let tags = (1..=14)
        .map(|id: usize| {
            let row = json!({
                "id": id, "name": format!("tag {id}"), "slugId": if id == 13 { 5 } else { 20 + id }, "languageId": languages[(id + 2) % 5],
                "translationGroupId": if id >= 10 { json!(15) } else { Value::Null }, "typeId": 3, "elasticSchemaId": 4,
                "active": u8::from(id != 5 && id != 2), "_extras": "{}",
            });

            dated(node(paths[id - 1], row))
        })
        .collect::<Vec<Value>>();
    insert_rows(database, "contents", &contents).await;
    insert_rows(database, "tags", &tags).await;

    let ordered = |owner: &str, id: usize, linked: &str, ids: [usize; 4]| {
        ids.iter()
            .enumerate()
            .map(|(position, linked_id)| json!({owner: id, linked: linked_id, "order": 5 - position}))
            .collect::<Vec<Value>>()
    };
    let linked = |owner: &str, linked: &str, id: usize| {
        (1..=14)
            .filter(|owner_id| *owner_id != 12 && *owner_id != 13 && *owner_id != 8)
            .map(|owner_id| json!({owner: owner_id, linked: id, "order": 1}))
            .collect::<Vec<Value>>()
    };

    insert_rows(
        database,
        "blocs",
        &rows(
            (1..=8)
                .map(|id| json!({"id": id, "elasticSchemaId": 4, "active": u8::from(id != 7), "_extras": "{}"}))
                .collect(),
        ),
    )
    .await;
    insert_rows(
        database,
        "authors",
        &rows(
            (8..=12)
                .map(|id| json!({"id": id, "firstname": "A", "lastname": "B", "active": u8::from(id != 10)}))
                .collect(),
        ),
    )
    .await;
    insert_rows(
        database,
        "xeos",
        &rows(
            (7..=9)
                .map(|id| json!({"id": id, "slugId": id - 3, "active": u8::from(id != 9)}))
                .collect(),
        ),
    )
    .await;
    insert_rows(
        database,
        "sitemaps",
        &rows(vec![
            json!({"id": 7, "slugId": 5, "active": 1}),
            json!({"id": 8, "slugId": 6, "active": 0}),
        ]),
    )
    .await;
    insert_rows(database, "globalXeos", &rows(vec![json!({"hostId": 2, "name": "o", "kind": "Organization", "elasticSchemaId": 17, "active": 1, "_extras": "{}"}), json!({"hostId": 3, "name": "o", "kind": "Organization", "elasticSchemaId": 17, "active": 0, "_extras": "{}"})])).await;
    for (table, owner, id) in [
        ("contents_blocs", "contentId", 12),
        ("tags_blocs", "tagId", 13),
        ("xeos_blocs", "xeoId", 8),
    ] {
        let mut links = ordered(owner, id, "blocId", [6, 7, 3, 1]);

        links.extend(
            linked(owner, "blocId", 6)
                .into_iter()
                .filter(|link| owner != "xeoId" || link[owner].as_u64().is_some_and(|id| id == 7 || id == 9)),
        );
        insert_rows(database, table, &rows(links)).await;
    }
    for (table, owner, id) in [("contents_authors", "contentId", 12), ("tags_authors", "tagId", 13)] {
        let mut links = ordered(owner, id, "authorId", [9, 10, 12, 8]);

        links.extend(linked(owner, "authorId", 9));
        insert_rows(database, table, &rows(links)).await;
    }
    let contents_tags = (1..=14)
        .map(|id| json!({"contentId": 12, "tagId": id}))
        .chain((1..=11).map(|id| json!({"contentId": id, "tagId": 13})));
    insert_rows(database, "contents_tags", &rows(contents_tags.collect())).await;
    insert_rows(
        database,
        "parameters",
        &rows(vec![json!({"domain": "PROJECT", "name": "NAME", "value": "Blackcube"})]),
    )
    .await;
    let menus = [("1", 1), ("1.1", 1), ("2", 0), ("2.1", 1)];
    let menus = menus
        .iter()
        .enumerate()
        .map(|(position, (path, active))| {
            dated(node(
                path,
                json!({"id": 9 + position, "name": "m", "hostId": 2, "languageId": "fr", "active": active}),
            ))
        })
        .collect::<Vec<Value>>();
    insert_rows(database, "menus", &menus).await;
    let llm_menus = [("1", 12, Value::Null), ("1.1", 12, json!(13)), ("2", 1, Value::Null)];
    let llm_menus = llm_menus
        .iter()
        .enumerate()
        .map(|(position, (path, content, tag))| {
            dated(node(
                path,
                json!({"id": 10 + position, "name": "l", "contentId": content, "tagId": tag}),
            ))
        })
        .collect::<Vec<Value>>();
    insert_rows(database, "llmMenus", &llm_menus).await;
}
