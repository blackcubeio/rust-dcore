use std::sync::LazyLock;

use regex::{Captures, Regex};
use sea_orm::ColumnTrait;

use super::Site;
use crate::content_helper::{clean_heading_line, contains_known_html, html_to_markdown};
use crate::dcore::DcoreScope;
use crate::elastic::{Elastic, ElasticRecord, ElasticSchema};
use crate::element::Element;
use crate::error::DcoreError;
use crate::models::{host, slug};
use crate::php::{ASCII_SPACE, SPACE, pattern, trim};
use crate::records::RecordsKind;

/// An image whose file is stored: `![alt](@blfs/…)`.
static STORED_IMAGE: LazyLock<Regex> = LazyLock::new(|| pattern(r"!\[([^\]]*)\]\((@blfs/[^)]+)\)"));

static EMPTY_IMAGE: LazyLock<Regex> = LazyLock::new(|| pattern(r"!\[[^\]]*\]\(\)"));

/// A link, or an image: its text, what makes it lead out of the site, its path.
static LINK: LazyLock<Regex> = LazyLock::new(|| pattern(r"(!)?\[([^\]]+)\]\((https?://|//|mailto:|tel:|#)?([^)]+)\)"));

static ABSOLUTE_URL: LazyLock<Regex> = LazyLock::new(|| pattern(r"\A(?:https?:)?//"));

static HEADING_TEMPLATE: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"\A{ASCII_SPACE}*(?:#+|\{{#[A-Za-z0-9_]+\}}){ASCII_SPACE}+")));

static ALTERNATIVE: LazyLock<Regex> = LazyLock::new(|| {
    let field = r"\{\??([A-Za-z0-9_]+)(?::rich)?\}";

    pattern(&format!("{field}{ASCII_SPACE}+OR{ASCII_SPACE}+{field}"))
});

static HEADING_LEVEL: LazyLock<Regex> = LazyLock::new(|| pattern(r"\{#([A-Za-z0-9_]+)\}"));

static FIELD: LazyLock<Regex> = LazyLock::new(|| pattern(r"\{(\??)([A-Za-z0-9_]+)(:rich)?\}"));

/// A line break of a value, with the spaces around it.
static LINE_BREAK: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"{SPACE}*(?:\r\n|[\n\x0B\x0C\r\u{{85}}\u{{2028}}\u{{2029}}]){SPACE}*"
    ))
});

static BLANK_LINES: LazyLock<Regex> = LazyLock::new(|| pattern(r"\n{3,}"));

impl DcoreScope {
    /// The markdown of the page of a path, `None` when a visitor cannot see it.
    ///
    /// * `path` — the path of the slug, without `.md`
    pub async fn markdown(&self, host: &host::Model, path: &str, site: Site<'_>) -> Result<Option<String>, DcoreError> {
        let records = self.entities();
        let slug = records
            .query::<slug::Entity>()
            .filter(slug::Column::HostId.eq(host.id))
            .filter(slug::Column::Path.eq(path))
            .one()
            .await?;
        let element = match slug {
            Some(slug) => slug.element(&records).await?,
            None => None,
        };

        Ok(match element {
            Some(element) => Some(self.element_markdown(&element, RecordsKind::Entities, site).await?),
            None => None,
        })
    }

    /// The markdown of an element: its own properties, then its blocs, each one written by the template of its schema
    /// (`mdMapping`). A stored image takes its public URL, a link inside the site becomes absolute.
    ///
    /// The template of a schema is read line by line:
    ///
    /// * `{field}` — the value, empty without one; its HTML becomes markdown
    /// * `{?field}` — the value; the line goes without one
    /// * `{field:rich}` — the value, always taken as HTML
    /// * `{a} OR {b}` — the first one that has a value; the line goes without any
    /// * `{#field}` — as many `#` as the value says
    pub async fn element_markdown(
        &self,
        element: &Element,
        kind: RecordsKind,
        site: Site<'_>,
    ) -> Result<String, DcoreError> {
        let records = match kind {
            RecordsKind::Entities => self.entities(),
            RecordsKind::Models => self.models(),
        };
        let schemas = self.elastic_schemas().await?;
        let mut parts = Vec::new();
        let mut write = |schema: Option<&ElasticSchema>, elastic: &Elastic| {
            let template = schema.and_then(|schema| schema.record.md_mapping.as_deref());
            let part = template.map(|template| fill(template, elastic)).unwrap_or_default();

            if part.is_empty() == false {
                parts.push(part);
            }
        };

        let elastic = schemas.read(element);
        if elastic.names().is_empty() == false {
            write(element.schema_id().and_then(|id| schemas.get(id)), &elastic);
        }
        for bloc in element.blocs(&records).all().await? {
            write(schemas.get(bloc.elastic_schema_id), &schemas.read(&bloc));
        }

        let markdown = self.with_file_urls(&parts.join("\n\n"), site).await?;
        let markdown = self
            .with_absolute_links(&EMPTY_IMAGE.replace_all(&markdown, ""), site)
            .await?;

        Ok(format!("{}\n", trim(&markdown)))
    }

    /// The images of the stored files, with their public URL; an image without its file goes.
    async fn with_file_urls(&self, markdown: &str, site: Site<'_>) -> Result<String, DcoreError> {
        let mut written = String::with_capacity(markdown.len());
        let mut position = 0;

        for image in STORED_IMAGE.captures_iter(markdown) {
            let found = image.get_match();
            let url = self.file_url(&image[2], None).await?;

            written.push_str(&markdown[position..found.start()]);
            if let Some(url) = url {
                let url = match url.starts_with("http") {
                    true => url,
                    false => format!("{}://{}{url}", site.scheme, site.hostname),
                };

                written.push_str(&format!("![{}]({url})", &image[1]));
            }
            position = found.end();
        }
        written.push_str(&markdown[position..]);

        Ok(written)
    }

    /// The links inside the site, made absolute: the route of an element gives its URL, a path is put on the host.
    async fn with_absolute_links(&self, markdown: &str, site: Site<'_>) -> Result<String, DcoreError> {
        let is_inside = |link: &Captures| link.get(1).is_none() && link.get(3).is_none();
        let paths = LINK
            .captures_iter(markdown)
            .filter(is_inside)
            .filter_map(|link| link.get(4));
        let paths = paths.map(|path| path.as_str()).collect::<Vec<&str>>();
        let urls = self.entities().urls(&paths).await?;

        let links = LINK.replace_all(markdown, |link: &Captures| match is_inside(link) {
            true => {
                let href = urls
                    .get(&link[4])
                    .cloned()
                    .flatten()
                    .unwrap_or_else(|| link[4].to_owned());
                let href = match ABSOLUTE_URL.is_match(&href) {
                    true => href,
                    false => format!("{}://{}/{}", site.scheme, site.hostname, href.trim_start_matches('/')),
                };

                format!("[{}]({href})", &link[2])
            }
            false => link[0].to_owned(),
        });

        Ok(links.into_owned())
    }
}

/// The markdown a template gives for the values of a record. The lines that start with `:::` are for the editors.
fn fill(template: &str, elastic: &Elastic) -> String {
    let lines = template
        .split('\n')
        .filter(|line| trim(line).starts_with(":::") == false);
    let lines = lines
        .filter_map(|line| fill_line(line, elastic))
        .collect::<Vec<String>>();
    let markdown = BLANK_LINES.replace_all(&lines.join("\n"), "\n\n").into_owned();
    let lines = markdown
        .split('\n')
        .filter(|line| trim(line).starts_with(":::") == false)
        .collect::<Vec<&str>>();

    trim(&lines.join("\n")).to_owned()
}

/// A line of a template with its values, `None` when the line goes.
fn fill_line(line: &str, elastic: &Elastic) -> Option<String> {
    let value_of = |field: &str| elastic.text(field).unwrap_or_default();
    let mut is_removed = false;

    let filled = ALTERNATIVE.replace_all(line, |fields: &Captures| {
        let value = [value_of(&fields[1]), value_of(&fields[2])]
            .into_iter()
            .find(|value| value.is_empty() == false);

        is_removed |= value.is_none();

        value.unwrap_or_default()
    });
    let filled = HEADING_LEVEL.replace_all(&filled, |field: &Captures| {
        "#".repeat(value_of(&field[1]).trim().parse::<usize>().unwrap_or_default())
    });
    let filled = FIELD.replace_all(&filled, |field: &Captures| {
        let value = value_of(&field[2]);

        is_removed |= &field[1] == "?" && value.is_empty();

        match field.get(3).is_some() || contains_known_html(&value) {
            true => html_to_markdown(&value),
            false => value,
        }
    });
    let filled = match HEADING_TEMPLATE.is_match(line) {
        true => LINE_BREAK.replace_all(&filled, " "),
        false => filled,
    };

    match is_removed {
        true => None,
        false => Some(clean_heading_line(&filled)),
    }
}
