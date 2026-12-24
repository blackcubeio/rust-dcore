//! The files of the records: the steps measured on the `FileService` of the PHP (`php-files.json`), replayed on a real
//! database and on two local filesystems made in a temporary folder.

mod support;

use blackcube_dcore::models::*;
use blackcube_dcore::{DcoreScope, ElasticModel, ElasticRecord, FileService, FileValues};
use sea_orm::ActiveValue::Set;
use sea_orm::EntityTrait;
use serde_json::{Value, json};
use support::{Files, dcore, execute, files, fixture, insert_rows, node};

const CREATED: &str = "2026-01-01 00:00:00";

const BLOC_SCHEMA: &str = r#"{"type":"object","properties":{"image":{"type":"string","format":"file"},"title":{"type":"string"},"gallery":{"type":"string","format":"files"},"legal":{"type":"string","format":"textarea"},"count":{"type":"integer"}}}"#;
const PAGE_SCHEMA: &str =
    r#"{"type":"object","properties":{"title":{"type":"string"},"cover":{"type":"string","format":"file"}}}"#;
const PLAIN_SCHEMA: &str = r#"{"type":"object","properties":{"title":{"type":"string"}}}"#;
const LATE_SCHEMA: &str =
    r#"{"type":"object","properties":{"title":{"type":"string"},"late":{"type":"string","format":"file"}}}"#;
const BARE_SCHEMA: &str = r#"{"type":"object"}"#;

/// The rows of the measure: the PHP let the database number them, they are written here under ids of their own and
/// read in the measure by their label.
const CONTENT: i64 = 7001;
const TAG: i64 = 7002;
const BLOC: i64 = 7003;
const PLAIN_BLOC: i64 = 7004;
const SLUG: i64 = 7005;
const BLOC_SCHEMA_ID: i64 = 7011;
const PAGE_SCHEMA_ID: i64 = 7012;
const PLAIN_SCHEMA_ID: i64 = 7013;
const BARE_SCHEMA_ID: i64 = 7014;

const LABELS: [(&str, &str, i64); 6] = [
    ("content", "contents", CONTENT),
    ("tag", "tags", TAG),
    ("bloc", "blocs", BLOC),
    ("plainBloc", "blocs", PLAIN_BLOC),
    ("slug", "slugs", SLUG),
    ("schema", "elasticschemas", BLOC_SCHEMA_ID),
];

/// The steps replayed: what each call gave, and the files of the two filesystems after it.
struct Steps {
    files: Files,
    steps: Vec<Value>,
}

impl Steps {
    fn step(&mut self, label: &str, given: Value) {
        let mut tree = Vec::new();

        for (alias, folder) in [("@blfs", "fs"), ("@bltmp", "tmp")] {
            for path in self.files.tree(folder) {
                let content = std::fs::read(self.files.root.path().join(folder).join(&path)).expect("a file");

                tree.push(format!("{alias}/{path} = {}", String::from_utf8_lossy(&content)));
            }
        }
        tree.sort();
        self.steps
            .push(labelled(json!({"label": label, "given": given, "files": tree})));
    }
}

/// A value of a step, the ids of the rows written by their label: `contents/7001` is `contents/<content>`.
fn labelled(value: Value) -> Value {
    match value {
        Value::Array(values) => values.into_iter().map(labelled).collect(),
        Value::Object(values) => Value::Object(values.into_iter().map(|(key, value)| (key, labelled(value))).collect()),
        Value::String(text) => {
            let labelled = LABELS.iter().fold(text, |text, (label, directory, id)| {
                text.replace(&format!("{directory}/{id}"), &format!("{directory}/<{label}>"))
            });

            labelled.into()
        }
        value => value,
    }
}

/// The values of the file properties as the PHP gives them: an object, a list when there is none.
fn file_values(values: &FileValues) -> Value {
    match values.is_empty() {
        true => json!([]),
        false => Value::Object(
            values
                .iter()
                .map(|(name, value)| (name.clone(), json!(value)))
                .collect(),
        ),
    }
}

/// A free property of a record, as it is in memory.
async fn property(scope: &DcoreScope, record: &impl ElasticRecord, name: &str) -> Value {
    let schemas = scope.elastic_schemas().await.expect("the schemas");

    json!(schemas.read(record).get(name))
}

async fn content(scope: &DcoreScope, id: i64) -> content::Model {
    let found = content::Entity::find_by_id(id).one(scope.database()).await;

    found.expect("a content").expect("a content")
}

async fn tag(scope: &DcoreScope, id: i64) -> tag::Model {
    let found = tag::Entity::find_by_id(id).one(scope.database()).await;

    found.expect("a tag").expect("a tag")
}

async fn bloc(scope: &DcoreScope, id: i64) -> bloc::Model {
    let found = bloc::Entity::find_by_id(id).one(scope.database()).await;

    found.expect("a bloc").expect("a bloc")
}

#[tokio::test]
async fn the_file_service_gives_what_the_php_gives_step_by_step() {
    let (dcore, _guard) = dcore().await;
    let database = dcore.database();
    let measured: Value = fixture("php-files.json");
    let files = files();
    let service = FileService::new(files.file_provider.clone());
    let mut steps = Steps {
        files,
        steps: Vec::new(),
    };
    let scope = dcore.scope(None);

    // The wrappers of the provider.
    service.write("@bltmp/note.txt", b"hello").await.expect("a file");
    steps.step(
        "write, fileExists, read, mimeType",
        json!([
            service.file_exists("@bltmp/note.txt").await.expect("an answer"),
            service.file_exists("@bltmp/none.txt").await.expect("an answer"),
            String::from_utf8(service.read("@bltmp/note.txt").await.expect("a file")).expect("a text"),
            service.mime_type("@bltmp/note.txt").await.expect("a type"),
        ]),
    );
    steps.step(
        "isTempPath, canHandle, aliases",
        json!([
            service.is_temp_path("@bltmp/x"),
            service.is_temp_path("@blfs/x"),
            service.is_temp_path("plain/x"),
            service.can_handle("@blfs/x"),
            service.can_handle("@bltmp/x"),
            service.can_handle("@other/x"),
            service.can_handle("http://x/y"),
            service.can_handle("plain/x"),
            service.get_default_alias(),
            service.get_temp_alias(),
        ]),
    );
    service.delete("@bltmp/note.txt").await.expect("a deletion");
    steps.step(
        "delete",
        json!(service.file_exists("@bltmp/note.txt").await.expect("an answer")),
    );
    service.delete_directory("@blfs/nowhere").await.expect("nothing");
    service.write("@blfs/dir/a.txt", b"a").await.expect("a file");
    service.write("@blfs/dir/sub/b.txt", b"b").await.expect("a file");
    steps.step("write in a directory", Value::Null);
    service.delete_directory("@blfs/dir").await.expect("a deletion");
    steps.step("deleteDirectory", Value::Null);

    // The file fields of a schema.
    let schema = |id: i64, name: &str, kind: &str, schema: &str| json!({"id": id, "name": name, "kind": kind, "active": 1, "schema": schema, "dateCreate": CREATED});

    insert_rows(
        database,
        "elasticSchemas",
        &[
            schema(BLOC_SCHEMA_ID, "measured-files-bloc", "bloc", BLOC_SCHEMA),
            schema(PAGE_SCHEMA_ID, "measured-files-page", "page", PAGE_SCHEMA),
            schema(PLAIN_SCHEMA_ID, "measured-files-plain", "bloc", PLAIN_SCHEMA),
            schema(BARE_SCHEMA_ID, "measured-files-bare", "bloc", BARE_SCHEMA),
        ],
    )
    .await;
    steps.step(
        "fileFields",
        json!({
            "bloc": service.file_fields(&scope, BLOC_SCHEMA_ID).await.expect("the fields"),
            "page": service.file_fields(&scope, PAGE_SCHEMA_ID).await.expect("the fields"),
            "plain": service.file_fields(&scope, PLAIN_SCHEMA_ID).await.expect("the fields"),
            "bare": service.file_fields(&scope, BARE_SCHEMA_ID).await.expect("the fields"),
            "unknown": service.file_fields(&scope, 999_999_999).await.expect("the fields"),
        }),
    );
    execute(
        database,
        &format!("UPDATE `rustDcore_elasticSchemas` SET `schema` = '{LATE_SCHEMA}' WHERE `id` = {PLAIN_SCHEMA_ID}"),
    )
    .await;
    steps.step(
        "fileFields, read once",
        json!(service.file_fields(&scope, PLAIN_SCHEMA_ID).await.expect("the fields")),
    );

    // The path of a model.
    insert_rows(
        database,
        "contents",
        &[node(
            "1",
            json!({
                "id": CONTENT, "name": "Measured content", "elasticSchemaId": PAGE_SCHEMA_ID,
                "_extras": r#"{"title":"A title","cover":"@bltmp/cover.jpg"}"#, "dateCreate": CREATED,
            }),
        )],
    )
    .await;
    insert_rows(
        database,
        "tags",
        &[node(
            "1",
            json!({
                "id": TAG, "name": "Measured tag", "elasticSchemaId": PAGE_SCHEMA_ID,
                "_extras": r#"{"cover":"@bltmp/missing.jpg"}"#, "dateCreate": CREATED,
            }),
        )],
    )
    .await;
    insert_rows(
        database,
        "blocs",
        &[
            json!({
                "id": BLOC, "elasticSchemaId": BLOC_SCHEMA_ID, "dateCreate": CREATED,
                "_extras": r#"{"image":"@bltmp/a.png","title":"A bloc","gallery":"@bltmp/g1.jpg , @bltmp/missing.jpg,@blfs/already/there.jpg, ,http://x/y.png"}"#,
            }),
            json!({"id": PLAIN_BLOC, "elasticSchemaId": BARE_SCHEMA_ID, "dateCreate": CREATED}),
        ],
    )
    .await;
    insert_rows(
        database,
        "contents_blocs",
        &[json!({"contentId": CONTENT, "blocId": BLOC, "order": 1, "dateCreate": CREATED})],
    )
    .await;
    insert_rows(
        database,
        "slugs",
        &[json!({"id": SLUG, "hostId": 1, "path": "measured-files", "dateCreate": CREATED})],
    )
    .await;

    let mut measured_content = content(&scope, CONTENT).await;
    let mut measured_tag = tag(&scope, TAG).await;
    let mut measured_bloc = bloc(&scope, BLOC).await;
    let mut plain_bloc = bloc(&scope, PLAIN_BLOC).await;
    let slug = slug::Entity::find_by_id(SLUG).one(database).await;
    let slug = slug.expect("a slug").expect("a slug");
    let bloc_schema = elastic_schema::Entity::find_by_id(BLOC_SCHEMA_ID).one(database).await;
    let bloc_schema = bloc_schema.expect("a schema").expect("a schema");
    let pivot = content_bloc::Entity::find_by_id((CONTENT, BLOC)).one(database).await;
    let pivot = pivot.expect("a pivot").expect("a pivot");
    // A GlobalXeo that is not written: its path is read from its key
    let global_xeo = global_xeo::Model {
        host_id: 1,
        name: String::new(),
        kind: "Organization".to_owned(),
        elastic_schema_id: 1,
        active: true,
        extras: None,
        date_create: measured_content.date_create,
        date_update: None,
    };

    steps.step(
        "buildEntityPath",
        json!({
            "content": FileService::build_entity_path(&measured_content),
            "tag": FileService::build_entity_path(&measured_tag),
            "bloc": FileService::build_entity_path(&measured_bloc),
            "slug": FileService::build_entity_path(&slug),
            "schema": FileService::build_entity_path(&bloc_schema),
            "globalXeo": FileService::build_entity_path(&global_xeo),
            "pivot": FileService::build_entity_path(&pivot),
        }),
    );

    // The files of an entity.
    service.write("@bltmp/cover.jpg", b"cover").await.expect("a file");
    for label in ["processEntityFiles", "processEntityFiles, again"] {
        service
            .process_entity_files(&scope, &mut measured_content)
            .await
            .expect("the files of the content");
        steps.step(
            label,
            json!([
                property(&scope, &measured_content, "cover").await,
                property(&scope, &content(&scope, CONTENT).await, "cover").await,
            ]),
        );
    }
    service
        .process_entity_files(&scope, &mut measured_tag)
        .await
        .expect("the files of the tag");
    steps.step(
        "processEntityFiles, the file is missing",
        json!([
            property(&scope, &measured_tag, "cover").await,
            property(&scope, &tag(&scope, TAG).await, "cover").await,
        ]),
    );
    measured_tag.set_extras(r#"{"cover":""}"#.to_owned());
    service
        .process_entity_files(&scope, &mut measured_tag)
        .await
        .expect("the files of the tag");
    steps.step(
        "processEntityFiles, no value",
        json!([property(&scope, &measured_tag, "cover").await]),
    );
    // The PHP is given a slug here, a record without free properties: the compiler refuses one. A tag without a schema
    // stands for it
    let mut bare_tag = tag::Model {
        elastic_schema_id: None,
        ..measured_tag.clone()
    };

    service
        .process_entity_files(&scope, &mut bare_tag)
        .await
        .expect("nothing");
    steps.step("processEntityFiles, no schema", Value::Null);

    // The files of a bloc.
    service.write("@bltmp/a.png", b"a").await.expect("a file");
    service.write("@bltmp/g1.jpg", b"g1").await.expect("a file");
    service
        .write("@blfs/already/there.jpg", b"there")
        .await
        .expect("a file");
    steps.step(
        "extractFileValues, before",
        file_values(
            &service
                .extract_file_values(&scope, &measured_bloc)
                .await
                .expect("the values"),
        ),
    );
    service
        .process_bloc_files(&scope, &mut measured_bloc, &measured_content)
        .await
        .expect("the files of the bloc");
    steps.step(
        "processBlocFiles",
        json!([
            [
                property(&scope, &measured_bloc, "image").await,
                property(&scope, &measured_bloc, "gallery").await,
                property(&scope, &measured_bloc, "title").await,
            ],
            [
                property(&scope, &bloc(&scope, BLOC).await, "image").await,
                property(&scope, &bloc(&scope, BLOC).await, "gallery").await,
            ],
        ]),
    );
    service
        .process_bloc_files(&scope, &mut measured_bloc, &measured_content)
        .await
        .expect("the files of the bloc");
    steps.step(
        "processBlocFiles, again",
        json!([
            property(&scope, &measured_bloc, "image").await,
            property(&scope, &measured_bloc, "gallery").await,
        ]),
    );
    service
        .process_bloc_files(&scope, &mut plain_bloc, &measured_tag)
        .await
        .expect("nothing");
    steps.step(
        "processBlocFiles, no file field",
        file_values(
            &service
                .extract_file_values(&scope, &plain_bloc)
                .await
                .expect("the values"),
        ),
    );

    let initial = service
        .extract_file_values(&scope, &measured_bloc)
        .await
        .expect("the values");

    steps.step("extractFileValues", file_values(&initial));

    service
        .duplicate_bloc_files(&scope, &mut measured_bloc, "contents/99/blocs/77")
        .await
        .expect("the copies");
    steps.step(
        "duplicateBlocFiles",
        json!([
            [
                property(&scope, &measured_bloc, "image").await,
                property(&scope, &measured_bloc, "gallery").await,
            ],
            [
                property(&scope, &bloc(&scope, BLOC).await, "image").await,
                property(&scope, &bloc(&scope, BLOC).await, "gallery").await,
            ],
        ]),
    );
    service
        .duplicate_bloc_files(&scope, &mut plain_bloc, "contents/99/blocs/78")
        .await
        .expect("nothing");
    steps.step("duplicateBlocFiles, no file field", Value::Null);

    let kept: FileValues = vec![
        ("image".to_owned(), None),
        ("gallery".to_owned(), Some("@blfs/already/there.jpg".to_owned())),
    ];

    service
        .delete_removed_files(&initial, &kept)
        .await
        .expect("the deletions");
    steps.step("deleteRemovedFiles", Value::Null);

    let nothing_stored: FileValues = vec![
        (
            "a".to_owned(),
            Some("@bltmp/missing.jpg, http://x/y.png ,@blfs/none.jpg".to_owned()),
        ),
        ("b".to_owned(), Some(String::new())),
        ("c".to_owned(), None),
    ];

    service
        .delete_removed_files(&nothing_stored, &Vec::new())
        .await
        .expect("nothing");
    steps.step("deleteRemovedFiles, nothing stored", Value::Null);

    service
        .write(&format!("@blfs/contents/{CONTENT}/blocs/{BLOC}/left.txt"), b"left")
        .await
        .expect("a file");
    steps.step("a file under the bloc", Value::Null);
    for label in ["deleteBlocFiles", "deleteBlocFiles, again"] {
        service
            .delete_bloc_files(&measured_bloc, &measured_content)
            .await
            .expect("the deletion");
        steps.step(label, Value::Null);
    }

    // The files of a model without free properties.
    let mut measured_xeo = xeo::ActiveModel {
        image: Set(Some("@bltmp/x.png".to_owned())),
        title: Set(Some("A title, kept".to_owned())),
        ..Default::default()
    };

    service.write("@bltmp/x.png", b"x").await.expect("a file");
    service
        .process_regular_files(
            &mut measured_xeo,
            &["image", "title", "description", "nope"],
            "tags/3/xeo/5",
        )
        .await
        .expect("the files of the xeo");
    steps.step(
        "processRegularFiles",
        json!([
            measured_xeo.image.clone().take().flatten(),
            measured_xeo.title.clone().take().flatten(),
            measured_xeo.description.clone().take().flatten(),
        ]),
    );
    service
        .process_regular_files(&mut measured_xeo, &["image"], "tags/3/xeo/6")
        .await
        .expect("the files of the xeo");
    steps.step(
        "processRegularFiles, again",
        json!([measured_xeo.image.clone().take().flatten()]),
    );

    let expected = measured["steps"].as_array().expect("the steps");

    assert_eq!(steps.steps.len(), expected.len());
    for (given, expected) in steps.steps.iter().zip(expected) {
        assert_eq!(given, expected, "{}", expected["label"]);
    }

    // In another scope the schemas are read again: the schema changed meanwhile gives its new field
    let fields = service.file_fields(&dcore.scope(None), PLAIN_SCHEMA_ID).await;

    assert_eq!(fields.expect("the fields"), ["late"]);
}
