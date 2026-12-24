use std::collections::HashMap;

use chrono::NaiveDateTime;
use roxmltree::{Document, Node};
use sea_orm::ColumnTrait;

use super::Site;
use crate::dcore::DcoreScope;
use crate::element::{Element, elements};
use crate::error::DcoreError;
use crate::models::{content, global_xeo, host, sitemap, slug, tag};
use crate::php::is_filled;

#[derive(Debug, Default)]
struct Url {
    loc: String,
    lastmod: Option<String>,
    changefreq: Option<String>,
    priority: Option<String>,
}

impl DcoreScope {
    /// The `sitemap.xml` of a host: the elements a visitor can see whose slug has an active sitemap, then the URLs the
    /// host adds to them. `None` without any URL.
    pub async fn sitemap(&self, host: &host::Model, site: Site<'_>) -> Result<Option<String>, DcoreError> {
        let mut urls = self.element_urls(site).await?;
        let added = self
            .entities()
            .query::<global_xeo::Entity>()
            .filter(global_xeo::Column::HostId.eq(host.id))
            .filter(global_xeo::Column::Kind.eq("Sitemap"))
            .one()
            .await?;

        if let Some(added) = added {
            let schemas = self.elastic_schemas().await?;

            for url in added_urls(&schemas.read(&added).text("rawData").unwrap_or_default()) {
                if urls.iter().any(|known| known.loc == url.loc) == false {
                    urls.push(url);
                }
            }
        }

        Ok(match urls.is_empty() {
            true => None,
            false => Some(written(&urls)),
        })
    }

    async fn element_urls(&self, site: Site<'_>) -> Result<Vec<Url>, DcoreError> {
        let records = self.entities();
        let mut found = elements(records.query::<content::Entity>()).await?;

        found.extend(elements(records.query::<tag::Entity>()).await?);

        let sitemaps = records.query::<sitemap::Entity>().all().await?;
        let sitemaps = sitemaps
            .into_iter()
            .map(|sitemap| (sitemap.slug_id, sitemap))
            .collect::<HashMap<i64, _>>();
        let slugs = records.query::<slug::Entity>().all().await?;
        let slugs = slugs
            .into_iter()
            .map(|slug| (slug.id, slug))
            .collect::<HashMap<i64, _>>();
        let mut urls: Vec<Url> = Vec::new();

        for element in found {
            let slug = element.slug_id().and_then(|id| slugs.get(&id));

            if let Some((slug, sitemap)) = slug.and_then(|slug| sitemaps.get(&slug.id).map(|sitemap| (slug, sitemap))) {
                let href = slug.link(&records).await?.with_template("host", site.hostname).href();
                let url = Url {
                    loc: format!("{}:{href}", site.scheme),
                    lastmod: element.date_update().map(|date| date.format("%Y-%m-%d").to_string()),
                    changefreq: sitemap.frequency.clone(),
                    priority: sitemap.priority.map(|priority| priority.to_string()),
                };

                put(&mut urls, url);
            }
        }

        Ok(urls)
    }
}

impl Element {
    pub fn date_update(&self) -> Option<NaiveDateTime> {
        match self {
            Self::Content(content) => content.date_update,
            Self::Tag(tag) => tag.date_update,
        }
    }
}

/// Two URLs at the same address: the last one is written, at the place of the first.
fn put(urls: &mut Vec<Url>, url: Url) {
    match urls.iter_mut().find(|known| known.loc == url.loc) {
        Some(known) => *known = url,
        None => urls.push(url),
    }
}

/// The URLs of a sitemap written by hand, none when it is not well formed.
fn added_urls(source: &str) -> Vec<Url> {
    let mut urls = Vec::new();

    if let Ok(document) = Document::parse(source) {
        for url in children(&document, document.root_element(), "url") {
            let read = |name| children(&document, url, name).next().map(text_of);

            put(
                &mut urls,
                Url {
                    loc: read("loc").unwrap_or_default(),
                    lastmod: read("lastmod"),
                    changefreq: None,
                    priority: read("priority"),
                },
            );
        }
    }

    urls
}

/// The elements of a name among the children of a node, the ones written without a prefix: what SimpleXML gives.
fn children<'a>(document: &'a Document, node: Node<'a, 'a>, name: &'a str) -> impl Iterator<Item = Node<'a, 'a>> {
    node.children().filter(move |child| {
        let source = &document.input_text()[child.range()];
        let written = source.strip_prefix('<').and_then(|source| source.strip_prefix(name));

        child.is_element() && written.is_some_and(|rest| rest.starts_with(['>', '/', ' ', '\t', '\r', '\n']))
    })
}

/// The own text of an element, not the one of the elements it holds.
fn text_of(node: Node<'_, '_>) -> String {
    node.children()
        .filter(Node::is_text)
        .filter_map(|text| text.text())
        .collect()
}

fn written(urls: &[Url]) -> String {
    let encode = |text: &str| text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let mut xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n".to_owned();

    xml.push_str("<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n");
    for url in urls {
        xml.push_str(&format!("  <url>\n    <loc>{}</loc>\n", encode(&url.loc)));
        for (name, value) in [
            ("lastmod", &url.lastmod),
            ("changefreq", &url.changefreq),
            ("priority", &url.priority),
        ] {
            if let Some(value) = value.as_deref().filter(|value| is_filled(value)) {
                xml.push_str(&format!("    <{name}>{value}</{name}>\n"));
            }
        }
        xml.push_str("  </url>\n");
    }
    xml.push_str("</urlset>");

    xml
}
