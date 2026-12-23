//! What the search engines and the language models read, on the site of the measure (`node-seo-site.json`, its rows as
//! `@blackcube/dcore` writes them): byte for byte what the PHP gave (`php-seo.json`).

mod support;

use std::sync::Arc;

use async_trait::async_trait;
use blackcube_dcore::models::{content, host};
use blackcube_dcore::{Dcore, DcoreConfiguration, DcoreScope, Element, FileUrlError, FileUrls, RecordsKind, Site};
use sea_orm::{ColumnTrait, DatabaseConnection};
use serde_json::{Value, json};
use support::{dcore, execute, fixture, insert_rows, node};

/// The files of the measure: the URLs the cache of files of the PHP gave them, by path and width.
struct MeasuredFiles;

#[async_trait]
impl FileUrls for MeasuredFiles {
    async fn url(&self, path: &str, width: Option<u32>) -> Result<Option<String>, FileUrlError> {
        let url = match (path, width) {
            ("@blfs/seo/author.png", Some(96)) => Some("author-fe6671"),
            ("@blfs/seo/hero.png", None) => Some("hero-c000ed"),
            ("@blfs/seo/logo.png", None) => Some("logo-8ace44"),
            ("@blfs/seo/photo.png", None) => Some("photo-af0ada"),
            ("@blfs/seo/photo.png", Some(1200)) => Some("photo-bbff03"),
            ("@blfs/seo/missing.png", _) => None,
            other => return Err(format!("no measure of the file {other:?}").into()),
        };

        Ok(url.map(|name| format!("/cache/seo/{name}.png")))
    }
}

struct MeasuredSite {
    scope: DcoreScope,
    dcore: Dcore,
    rows: Value,
    measured: Value,
}

const REQUEST: Site<'_> = Site {
    scheme: "https",
    hostname: "www.site.test",
};

async fn write_site(database: &DatabaseConnection) -> MeasuredSite {
    let rows: Value = fixture("node-seo-site.json");

    for (table, rows) in rows["tables"].as_object().expect("the tables") {
        execute(
            database,
            &format!("SET FOREIGN_KEY_CHECKS = 0; DELETE FROM `rustDcore_{table}`; SET FOREIGN_KEY_CHECKS = 1"),
        )
        .await;
        insert_rows(database, table, rows.as_array().expect("the rows")).await;
    }
    let dcore = Dcore::new(DcoreConfiguration::new(database.clone()).with_file_urls(Arc::new(MeasuredFiles)));

    MeasuredSite {
        scope: dcore.scope(None),
        dcore,
        rows,
        measured: fixture("php-seo.json"),
    }
}

impl MeasuredSite {
    fn id(&self, kind: &str, name: &str) -> i64 {
        self.rows[kind][name].as_i64().unwrap_or(999_999_999)
    }

    async fn host(&self, name: &str) -> host::Model {
        self.scope.host(name).await.expect("a host").expect("a host").clone()
    }

    async fn content(&self, name: &str) -> Element {
        let contents = self.scope.models().query::<content::Entity>();

        contents
            .filter(content::Column::Id.eq(self.id("contents", name)))
            .one()
            .await
            .expect("a content")
            .expect("a content")
            .into()
    }
}

#[tokio::test]
async fn the_site_gives_what_the_php_gives() {
    let (dcore, _guard) = dcore().await;
    let site = write_site(dcore.database()).await;

    compare_xeo(&site).await;
    compare_json_ld(&site).await;
    compare_markdown(&site).await;
    compare_llms(&site).await;
    compare_robots(&site).await;
    compare_sitemap(&site).await;
}

async fn compare_xeo(site: &MeasuredSite) {
    for (name, expected) in site.measured["xeo"].as_object().expect("the pages") {
        let xeo = match name.as_str() {
            "content" => Some(blackcube_dcore::Xeo::of_element(&site.content("aboutEn").await)),
            "tag" => Some(blackcube_dcore::Xeo::default()),
            name => site.scope.xeo(site.id("slugs", name)).await.expect("a xeo"),
        };
        let given = xeo.map(|xeo| {
            let alternates = xeo.alternates.iter().map(|alternate| json!([alternate.language_id, alternate.link.href()]));

            json!({
                "language": xeo.language_id, "alternates": alternates.collect::<Vec<Value>>(),
                "canonicalLink": xeo.canonical.map(|link| link.href()), "title": xeo.title, "description": xeo.description,
                "image": xeo.image, "noIndex": xeo.noindex, "noFollow": xeo.nofollow, "keywords": xeo.keywords,
                "jsonLds": Value::Null, "twitter": xeo.twitter_card, "og": xeo.og_type,
            })
        });

        assert_eq!(given.unwrap_or_default(), *expected, "xeo, {name}");
    }
}

async fn compare_json_ld(site: &MeasuredSite) {
    for (name, expected) in site.measured["jsonLd"].as_object().expect("the pages") {
        let given = site
            .scope
            .json_ld(site.id("slugs", name), "request.test")
            .await
            .expect("the structured data");
        // The PHP writes its JSON with escaped slashes and characters: it is read, then written again
        let expected: Value = serde_json::from_str(expected.as_str().expect("a JSON")).expect("a JSON");

        assert_eq!(json!(given).to_string(), expected.to_string(), "json-ld, {name}");
    }
}

async fn compare_markdown(site: &MeasuredSite) {
    let wildcard = site.host("*").await;
    let example = site.host("www.example.com").await;
    let paths = [
        ("/", "home"),
        ("/a-propos", "about"),
        ("about", "aboutEn"),
        ("/about", "slashed"),
        ("/contact", "contactOnWildcard"),
        ("/inactive", "inactive"),
        ("/slug-off", "slugOff"),
        ("/missing", "missing"),
        ("/bare", "bare"),
        ("/tags/news", "news"),
    ];

    for (path, name) in paths {
        let given = site.scope.markdown(&wildcard, path, REQUEST).await.expect("a markdown");

        assert_eq!(json!(given), site.measured["markdown"][name], "markdown, {name}");
    }
    let given = site
        .scope
        .markdown(
            &example,
            "/contact",
            Site {
                scheme: "http",
                hostname: "www.example.com",
            },
        )
        .await;
    assert_eq!(json!(given.expect("a markdown")), site.measured["markdown"]["contact"]);

    let request = Site {
        scheme: "http",
        hostname: "localhost:8080",
    };
    let given = site
        .scope
        .element_markdown(&site.content("home").await, RecordsKind::Models, request)
        .await;
    assert_eq!(json!(given.expect("a markdown")), site.measured["markdown"]["model"]);
}

async fn compare_llms(site: &MeasuredSite) {
    for (name, language_id) in [
        ("none", None),
        ("fr", Some("fr")),
        ("en", Some("en")),
        ("de", Some("de")),
    ] {
        let llms = site.scope.llms(REQUEST, language_id).await.expect("a llms.txt");
        let llms_full = site
            .scope
            .llms_full(REQUEST, language_id)
            .await
            .expect("a llms-full.txt");

        assert_eq!(json!(llms), site.measured["llms"][name], "llms.txt, {name}");
        assert_eq!(
            json!(llms_full),
            site.measured["llmsFull"][name],
            "llms-full.txt, {name}"
        );
    }
}

async fn compare_robots(site: &MeasuredSite) {
    for (name, host) in [
        ("wildcard", site.host("*").await),
        ("example", site.host("www.example.com").await),
    ] {
        assert_eq!(
            json!(site.scope.robots(&host).await.expect("a robots.txt")),
            site.measured["robots"][name],
            "{name}"
        );
    }
}

async fn compare_sitemap(site: &MeasuredSite) {
    let wildcard = site.host("*").await;
    let example = site.host("www.example.com").await;
    let given = site.scope.sitemap(&wildcard, REQUEST).await.expect("a sitemap.xml");
    assert_eq!(json!(given), site.measured["sitemap"]["cms"], "sitemap.xml, cms");
    let given = site
        .scope
        .sitemap(
            &example,
            Site {
                scheme: "http",
                ..REQUEST
            },
        )
        .await
        .expect("a sitemap.xml");
    assert_eq!(
        json!(given),
        site.measured["sitemap"]["example"],
        "sitemap.xml, example"
    );

    for (name, raw) in site.measured["rawSitemaps"].as_object().expect("the sitemaps") {
        let extras = json!({"rawData": raw})
            .to_string()
            .replace('\\', "\\\\")
            .replace('\'', "''");
        let sql = format!(
            "UPDATE `rustDcore_globalXeos` SET `_extras` = '{extras}', `active` = 1 WHERE `kind` = 'Sitemap' AND `hostId` = 1"
        );

        execute(site.dcore.database(), &sql).await;
        let given = site.scope.sitemap(&wildcard, REQUEST).await.expect("a sitemap.xml");
        assert_eq!(json!(given), site.measured["sitemap"][name], "sitemap.xml, {name}");
    }
}

#[tokio::test]
async fn llms_leaves_out_what_a_visitor_cannot_see() {
    let (dcore, _guard) = dcore().await;
    let measured: Value = fixture("php-llms-unpublished.json");
    let created = "2026-01-01 00:00:00";
    let slug =
        |id: i64, path: &str, active: i64| json!({"id": id, "path": path, "active": active, "dateCreate": created});
    let element = |id: i64, slug_id: i64, name: &str, active: i64| {
        node(
            &id.to_string(),
            json!({"id": id, "slugId": slug_id, "name": name, "languageId": "fr", "active": active, "dateCreate": created}),
        )
    };
    let menu = |path: &str, name: &str, content_id: Option<i64>, tag_id: Option<i64>| {
        node(
            path,
            json!({"name": name, "contentId": content_id, "tagId": tag_id, "dateCreate": created}),
        )
    };
    let database = dcore.database();

    insert_rows(
        database,
        "parameters",
        &[json!({"domain": "PROJECT", "name": "NAME", "value": "Project", "dateCreate": created})],
    )
    .await;
    insert_rows(
        database,
        "slugs",
        &[
            slug(1, "llms-page", 1),
            slug(2, "llms-draft", 1),
            slug(3, "llms-slugless", 0),
            slug(4, "llms-hidden", 1),
        ],
    )
    .await;
    insert_rows(
        database,
        "contents",
        &[
            element(1, 1, "Page", 1),
            element(2, 2, "Draft", 0),
            element(3, 3, "Slugless", 1),
        ],
    )
    .await;
    insert_rows(database, "tags", &[element(1, 4, "Hidden", 0)]).await;
    insert_rows(
        database,
        "llmMenus",
        &[
            menu("1", "Root", Some(1), None),
            menu("1.1", "Draft section", Some(2), None),
            menu("1.1.1", "Under the draft", Some(1), None),
            menu("1.1.1.1", "Deeper under the draft", Some(1), None),
            menu("1.2", "Heading", None, None),
            menu("1.2.1", "Under the heading", Some(1), None),
            menu("1.3", "Slugless section", Some(3), None),
            menu("1.3.1", "Under the slugless", Some(1), None),
            menu("1.4", "Kept section", Some(1), None),
            menu("1.4.1", "Hidden tag", None, Some(1)),
            menu("1.4.1.1", "Under the hidden tag", Some(1), None),
            menu("1.4.2", "After the hidden tag", Some(1), None),
        ],
    )
    .await;

    let scope = dcore.scope(None);
    assert_eq!(
        json!(scope.llms(REQUEST, Some("fr")).await.expect("a llms.txt")),
        measured["llms"]
    );
    assert_eq!(
        json!(scope.llms_full(REQUEST, Some("fr")).await.expect("a llms-full.txt")),
        measured["llmsFull"]
    );

    execute(database, "DELETE FROM `rustDcore_llmMenus`").await;
    assert_eq!(dcore.scope(None).llms(REQUEST, None).await.expect("no llms.txt"), None);
}
