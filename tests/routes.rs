//! The links and the routes of the elements, the hosts and the parameters, against what the PHP gave
//! (`php-routes.json`, `php-link.json`, `php-content.json`) for the same rows.

mod support;

use std::collections::BTreeMap;

use blackcube_dcore::models::{content, slug, r#type};
use blackcube_dcore::{DcoreScope, Element, ElementKind, ElementRoute, Link, Records};
use sea_orm::{ColumnTrait, DatabaseConnection};
use serde_json::{Value, json};
use support::{dcore, fixture, insert_rows, measured_rows, node};

type MeasuredContent = (&'static str, &'static str, Option<i64>, Option<i64>, &'static str, bool);

/// The contents of the measure: their label, name, slug, type, language and whether they are active.
const CONTENTS: [MeasuredContent; 11] = [
    ("about", "About", Some(1), Some(1), "fr", true),
    ("contact", "Contact", Some(2), Some(2), "fr", true),
    ("noSlug", "No slug", None, Some(1), "fr", true),
    ("redirect", "Redirect", Some(3), None, "fr", true),
    ("hiddenSlug", "Hidden slug", Some(4), Some(5), "fr", true),
    ("inactive", "Inactive", Some(5), Some(1), "fr", false),
    ("unknown", "Unknown", Some(6), Some(6), "fr", true),
    ("bare", "Bare", None, Some(4), "fr", true),
    ("wrong", "Wrong", None, Some(3), "fr", true),
    ("errorFr", "Error fr", None, Some(7), "fr", true),
    ("errorEn", "Error en", None, Some(7), "en", true),
];

const TAGS: [(&str, &str, Option<i64>, i64, &str); 2] = [
    ("tag:news", "News", Some(7), 3, "fr"),
    ("tag:error", "Tag error", None, 8, "en"),
];

fn route(label: &str) -> String {
    let content = CONTENTS
        .iter()
        .position(|content| content.0 == label)
        .map(|position| format!("dcore-c-{}", position + 1));
    let tag = TAGS
        .iter()
        .position(|tag| tag.0 == label)
        .map(|position| format!("dcore-t-{}", position + 1));

    content.or(tag).unwrap_or_else(|| match label {
        "missing" => "dcore-c-999999999".to_owned(),
        "missingTag" => "dcore-t-999999999".to_owned(),
        "number" => "123".to_owned(),
        other => other.to_owned(),
    })
}

fn described(link: &Link) -> Value {
    json!({"href": link.href(), "templated": link.is_templated(), "rels": link.rels(), "attributes": link.attributes()})
}

async fn write_rows(database: &DatabaseConnection) {
    let created = "2026-01-01 00:00:00";
    let created_at = |mut row: Value| {
        row["dateCreate"] = created.into();

        row
    };
    let rows = |rows: Vec<Value>| rows.into_iter().map(created_at).collect::<Vec<Value>>();
    let slug = |id: i64, host_id: i64, path: &str, active: i64| json!({"id": id, "hostId": host_id, "path": path, "active": active});
    let mut redirection = slug(3, 1, "/old", 1);

    redirection["targetUrl"] = "https://example.org/new".into();
    redirection["httpCode"] = 301.into();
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
        &rows(vec![
            slug(1, 1, "/about", 1),
            slug(2, 2, "/contact", 1),
            redirection,
            slug(4, 1, "/hidden", 0),
            slug(5, 1, "/inactive", 1),
            slug(6, 1, "/unknown", 1),
            slug(7, 1, "/tags/news", 1),
        ]),
    )
    .await;

    let types = [
        "page",
        "any",
        "tag",
        "bare",
        "",
        "not-routed",
        "error-404",
        "error-tag",
        "error-empty",
    ];
    let types = types.iter().enumerate().map(|(position, handler)| {
        let handler = if handler.is_empty() { Value::Null } else { json!(handler) };

        json!({"id": position + 1, "name": format!("type {position}"), "handler": handler, "contentAllowed": u8::from(position != 7), "tagAllowed": 1})
    });
    insert_rows(database, "types", &rows(types.collect())).await;

    let contents = CONTENTS.iter().enumerate().map(|(position, (_, name, slug_id, type_id, language_id, active))| {
        let row = json!({"id": position + 1, "name": name, "slugId": slug_id, "typeId": type_id, "languageId": language_id, "active": u8::from(*active)});

        node(&(position + 1).to_string(), row)
    });
    insert_rows(database, "contents", &rows(contents.collect())).await;

    let tags = TAGS.iter().enumerate().map(|(position, (_, name, slug_id, type_id, language_id))| {
        node(&(position + 1).to_string(), json!({"id": position + 1, "name": name, "slugId": slug_id, "typeId": type_id, "languageId": language_id, "active": 1}))
    });
    insert_rows(database, "tags", &rows(tags.collect())).await;

    let parameters = [
        ("SITE", "TITLE", Some("Title")),
        ("SITE", "TITLE.FR", Some("Titre")),
        ("SITE", "ONLY.FR", Some("Seulement")),
        ("SITE", "EMPTY", None),
        ("SITE", "EMPTY.FR", None),
        ("OTHER", "TITLE", Some("Other")),
    ];
    let parameters = parameters
        .iter()
        .map(|(domain, name, value)| json!({"domain": domain, "name": name, "value": value}));
    insert_rows(database, "parameters", &rows(parameters.collect())).await;
}

#[test]
fn a_link_gives_what_the_php_gives() {
    let measured: Value = fixture("php-link.json");
    let base = || Link::new("//{host}/about/team").with_rel("canonical");
    let links = [
        ("empty", Link::default()),
        ("path behind the host", Link::new("//{host}/about/team")),
        ("with a relation", base()),
        ("absolute", Link::new("https://www.blackcube.io/new")),
        ("host given", base().with_template("host", "www.example.com")),
        ("unknown template", base().with_template("lang", "fr")),
        (
            "other template",
            Link::new("//{host}/{lang}/a").with_template("lang", "fr"),
        ),
        (
            "both templates",
            Link::new("//{host}/{lang}/a")
                .with_template("lang", "fr")
                .with_template("host", "h"),
        ),
        (
            "same token twice",
            Link::new("/{lang}/{lang}").with_template("lang", "fr"),
        ),
        ("closing brace alone", Link::new("/a}b")),
        ("href replaced", base().with_href("/other")),
        (
            "relations added",
            base().with_rel("alternate").with_rel("canonical").with_rel("next"),
        ),
        (
            "relation removed",
            base().with_rel("alternate").without_rel("canonical"),
        ),
        ("unknown relation removed", base().without_rel("next")),
        (
            "attributes",
            base()
                .with_attribute("hreflang", "fr")
                .with_attribute("title", "Team")
                .with_attribute("templated", true),
        ),
        (
            "attribute replaced",
            base().with_attribute("hreflang", "fr").with_attribute("hreflang", "en"),
        ),
        (
            "attribute removed",
            base()
                .with_attribute("hreflang", "fr")
                .with_attribute("title", "Team")
                .without_attribute("hreflang"),
        ),
    ];

    for (name, link) in links {
        assert_eq!(described(&link), measured["links"][name], "{name}");
    }
}

#[test]
fn a_route_is_read_and_written_as_the_php_does() {
    let measured: Value = fixture("php-routes.json");

    for case in measured["mapped"].as_array().expect("the cases") {
        let given = case["route"].as_str().expect("a route").parse::<ElementRoute>().ok();
        let given = given.map(|route| {
            let kind = if route.kind == ElementKind::Content {
                "content"
            } else {
                "tag"
            };

            json!({"type": kind, "id": route.id})
        });
        // The PHP keeps the text of the id, `0012`: here it is a number
        let expected = case["given"].as_object().map(|expected| {
            json!({"type": expected["type"], "id": expected["id"].as_str().and_then(|id| id.parse::<i64>().ok())})
        });

        assert_eq!(given, expected, "{}", case["route"]);
    }
    assert_eq!(
        ElementRoute {
            kind: ElementKind::Content,
            id: 12
        }
        .to_string(),
        "dcore-c-12"
    );
    assert_eq!(
        ElementRoute {
            kind: ElementKind::Tag,
            id: 5
        }
        .to_string(),
        "dcore-t-5"
    );
}

#[tokio::test]
async fn the_routes_and_the_links_give_what_the_php_gives() {
    let (dcore, _guard) = dcore().await;
    let measured: Value = fixture("php-routes.json");

    write_rows(dcore.database()).await;
    compare_urls(&dcore.scope(None), &measured).await;
    compare_elements(&dcore.scope(None), &measured).await;
    compare_hosts_and_parameters(&dcore.scope(None), &measured).await;
    compare_handlers(&dcore.scope(None).entities(), &measured).await;
}

async fn compare_urls(scope: &DcoreScope, measured: &Value) {
    let records = scope.entities();

    for case in measured["urls"].as_array().expect("the cases") {
        // The PHP leaves a route made of digits out of its answer; asked with a query, the labels are in the answer
        let labels = case["urls"]
            .as_array()
            .expect("the urls")
            .iter()
            .map(|url| url[0].as_str().expect("a label"));
        let expected = case["urls"].as_array().expect("the urls").iter().map(|url| {
            (
                route(url[0].as_str().expect("a label")),
                url[1].as_str().map(str::to_owned),
            )
        });
        let routes = labels.map(route).collect::<Vec<String>>();
        let routes = routes.iter().map(String::as_str).collect::<Vec<&str>>();
        let given = records
            .urls(&routes)
            .await
            .expect("the urls")
            .into_iter()
            .collect::<BTreeMap<_, _>>();

        assert_eq!(given, expected.collect::<BTreeMap<_, _>>(), "{}", case["asked"]);
    }
    for (label, expected) in measured["links"].as_object().expect("the links") {
        assert_eq!(
            json!(records.url(&route(label)).await.expect("a url")),
            *expected,
            "{label}"
        );
    }

    let about = route("about");
    let no_slug = route("noSlug");
    let news = route("tag:news");
    let contact = route("contact");
    let extracted = [
        ("first field", vec![Some(about.as_str()), Some("https://example.org")]),
        ("second field", vec![Some(""), Some("https://example.org")]),
        ("null then url", vec![None, Some("/plain")]),
        ("nothing", vec![Some(""), None]),
        ("no fields", vec![]),
        (
            "route without a slug then url",
            vec![Some(no_slug.as_str()), Some("/plain")],
        ),
        ("tag", vec![Some(news.as_str())]),
        ("on a host", vec![Some(contact.as_str())]),
    ];

    for (name, values) in extracted {
        assert_eq!(
            json!(records.first_url(&values).await.expect("a url")),
            measured["extracted"][name],
            "{name}"
        );
    }
}

async fn compare_elements(scope: &DcoreScope, measured: &Value) {
    for (name, label, records) in [
        ("from a content route", "about", scope.entities()),
        ("from a tag route", "tag:news", scope.entities()),
        ("from a route, as a Model", "inactive", scope.models()),
        ("from the route of an inactive content", "inactive", scope.entities()),
        ("from a missing route", "missing", scope.entities()),
    ] {
        let asked = route(label).parse::<ElementRoute>().expect("a route");
        let element = records.element(asked).await.expect("an element");

        assert_eq!(
            element.is_some(),
            measured["elements"][name]["model"].is_string(),
            "{name}"
        );
        assert!(element.is_none_or(|element| element.route() == asked), "{name}");
    }

    let slug = async |records: &Records, id: i64| {
        let slug = records
            .query::<slug::Entity>()
            .filter(slug::Column::Id.eq(id))
            .one()
            .await
            .expect("a slug")
            .expect("a slug");

        slug.element(records)
            .await
            .expect("an element")
            .map(|element| element.route().to_string())
    };
    assert_eq!(slug(&scope.models(), 1).await, Some(route("about")));
    assert_eq!(slug(&scope.entities(), 7).await, Some(route("tag:news")));
    assert_eq!(slug(&scope.entities(), 5).await, None);
    assert_eq!(slug(&scope.models(), 5).await, Some(route("inactive")));
}

async fn compare_hosts_and_parameters(scope: &DcoreScope, measured: &Value) {
    for (name, hostname) in [
        ("known", "www.example.com"),
        ("unknown", "nowhere.example.com"),
        ("inactive", "off.example.com"),
        ("empty", ""),
    ] {
        let host = scope.host(hostname).await.expect("a host").expect("a host");

        assert_eq!(json!(host.name), measured["hosts"][name]["name"], "{name}");
    }
    for case in measured["parameters"].as_array().expect("the cases") {
        let text = |key: &str| case[key].as_str();
        let given = scope
            .parameter(
                text("domain").expect("a domain"),
                text("name").expect("a name"),
                text("languageId"),
            )
            .await;

        assert_eq!(json!(given.expect("a parameter")), case["given"], "{case}");
    }
}

/// The PHP gives a descriptor: its handler, then its data. Here dcore gives the element and the name of its handler.
async fn compare_handlers(records: &Records, measured: &Value) {
    for (name, handler, language_id) in [
        ("error in fr", "error-404", Some("fr")),
        ("error in en", "error-404", Some("en")),
        ("error in de", "error-404", Some("de")),
        ("error of a type for tags", "error-tag", Some("fr")),
        ("error of a type without an element", "error-empty", Some("fr")),
        ("error of no type", "error-unknown", Some("fr")),
    ] {
        let element = records
            .element_of_handler(handler, language_id)
            .await
            .expect("an element");
        let given = element.as_ref().map(|element| json!(element.name()));

        assert_eq!(
            given.unwrap_or_default(),
            measured["descriptors"][name]["data"][0][1],
            "{name}"
        );
        if let Some(element) = element {
            assert_eq!(
                element.handler(records).await.expect("a handler").as_deref(),
                Some(handler),
                "{name}"
            );
        }
    }
}

#[tokio::test]
async fn the_link_of_a_slug_and_of_a_content_is_the_one_of_the_php() {
    let (dcore, _guard) = dcore().await;
    let records = dcore.scope(None).models();
    let measured: Value = fixture("php-link.json");
    let created = "2026-01-01 00:00:00";

    for (position, (name, case)) in measured["slugs"].as_object().expect("the slugs").iter().enumerate() {
        let mut row = case["row"].clone();

        row["id"] = (position + 1).into();
        // One path by host: the ones of the measure repeat
        row["dateCreate"] = created.into();
        support::execute(dcore.database(), "DELETE FROM `rustDcore_slugs`").await;
        insert_rows(dcore.database(), "slugs", &[row]).await;
        let slug = records
            .query::<slug::Entity>()
            .one()
            .await
            .expect("a slug")
            .expect("a slug");

        assert_eq!(
            described(&slug.link(&records).await.expect("a link")),
            case["link"],
            "{name}"
        );
    }

    let measured: Value = fixture("php-content.json");
    let content = |id: i64, slug_id: Option<i64>| {
        node(
            &id.to_string(),
            json!({"id": id, "slugId": slug_id, "languageId": "fr", "dateCreate": created}),
        )
    };
    support::execute(dcore.database(), "DELETE FROM `rustDcore_slugs`").await;
    insert_rows(
        dcore.database(),
        "hosts",
        &[json!({"id": 2, "name": "www.example.com", "dateCreate": created})],
    )
    .await;
    insert_rows(
        dcore.database(),
        "slugs",
        &[
            json!({"id": 1, "path": "/about/team", "dateCreate": created}),
            json!({"id": 2, "hostId": 2, "path": "/contact", "dateCreate": created}),
        ],
    )
    .await;
    insert_rows(
        dcore.database(),
        "contents",
        &[content(1, None), content(2, Some(1)), content(3, Some(2))],
    )
    .await;
    let records = dcore.scope(None).models();
    for (id, name) in [(1, "without a slug"), (2, "everywhere"), (3, "on a host")] {
        let content = records
            .query::<content::Entity>()
            .filter(content::Column::Id.eq(id))
            .one()
            .await
            .expect("a content");
        let link = Element::from(content.expect("a content"))
            .link(&records)
            .await
            .expect("a link");

        assert_eq!(
            link.as_ref().map(described).unwrap_or_default(),
            measured["links"][name],
            "{name}"
        );
    }
}

#[tokio::test]
async fn the_free_properties_of_a_row_of_the_php_are_read() {
    let (dcore, _guard) = dcore().await;
    let measured: Value = fixture("php-content.json");
    let row = &measured["row"];

    for table in ["elasticSchemas", "contents"] {
        insert_rows(
            dcore.database(),
            table,
            row["rows"][table].as_array().expect("the rows"),
        )
        .await;
    }
    let schemas = dcore.scope(None).elastic_schemas().await.expect("the schemas");
    let content =
        measured_rows::<content::Entity>(dcore.database(), "SELECT * FROM `rustDcore_contents` WHERE `id` = 19")
            .await
            .remove(0);
    let mut elastic = schemas.read(&content);

    assert_eq!(json!(content.name), row["model"]["name"]);
    assert_eq!(
        json!(content.date_start.map(|date| date.to_string())),
        row["model"]["dateStart"]
    );
    assert_eq!(elastic.names(), ["email", "telephone"]);
    assert_eq!(json!(elastic.text("EMAIL")), row["model"]["email"]);
    assert_eq!(elastic.get("unknown"), None);

    assert!(elastic.set("telephone", "0600000000"));
    assert!(elastic.set("unknown", "x") == false);
    assert_eq!(
        elastic.to_json(),
        r#"{"email":"row@example.com","telephone":"0600000000"}"#
    );
}

#[tokio::test]
async fn a_type_says_whether_the_language_of_its_elements_is_left_out() {
    let (dcore, _guard) = dcore().await;
    let created = "2026-01-01 00:00:00";
    let types = [
        json!({"id": 1, "name": "page", "handler": "page", "dateCreate": created}),
        json!({"id": 2, "name": "language router", "handler": "redirect-lang", "noLanguage": 1, "dateCreate": created}),
    ];

    insert_rows(dcore.database(), "types", &types).await;
    let read =
        measured_rows::<r#type::Entity>(dcore.database(), "SELECT * FROM `rustDcore_types` ORDER BY `id`").await;
    let left_out: Vec<bool> = read.iter().map(|r#type| r#type.no_language).collect();

    assert_eq!(left_out, [false, true]);
}
