use std::sync::LazyLock;

use blackcube_hazeltree::HazeltreeModel;
use regex::Regex;
use sea_orm::ColumnTrait;

use super::Site;
use crate::dcore::DcoreScope;
use crate::element::Element;
use crate::error::DcoreError;
use crate::models::llm_menu;
use crate::php::{ASCII_SPACE, pattern, trim};
use crate::records::RecordsKind;

static HEADING: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"(?m)^(#{{1,5}}){ASCII_SPACE}")));

static HEADING_LEVEL: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"\A(#+){ASCII_SPACE}")));

/// What an entry of the menu is linked to.
struct Linked {
    element: Element,
    /// The URL of its markdown, `None` when it has no address a visitor can see.
    url: Option<String>,
    /// The title of its metadata, else its name.
    title: String,
}

impl DcoreScope {
    /// `llms.txt`: the pages of the site for the language models, each one with the link of its markdown.
    ///
    /// The menu served is the one whose root is in the language asked, else the first one. An entry whose content or tag
    /// cannot be seen is left out with what is under it; an entry linked to nothing is a heading. `None` without a menu
    /// or without the name of the project (`PROJECT` / `NAME`).
    pub async fn llms(&self, site: Site<'_>, language_id: Option<&str>) -> Result<Option<String>, DcoreError> {
        self.llms_document(site, language_id, false).await
    }

    /// `llms-full.txt`: the same, each entry followed by the markdown of its page.
    pub async fn llms_full(&self, site: Site<'_>, language_id: Option<&str>) -> Result<Option<String>, DcoreError> {
        self.llms_document(site, language_id, true).await
    }

    async fn llms_document(
        &self,
        site: Site<'_>,
        language_id: Option<&str>,
        is_full: bool,
    ) -> Result<Option<String>, DcoreError> {
        let mut document = None;

        if let Some((root, root_language_id)) = self.llms_root(language_id).await? {
            let name = self.parameter("PROJECT", "NAME", root_language_id.as_deref()).await?;

            if let Some(name) = name.as_deref().map(trim).filter(|name| name.is_empty() == false) {
                let summary = self
                    .parameter("PROJECT", "SUMMARY", root_language_id.as_deref())
                    .await?;
                let mut lines = vec![format!("# {name}")];

                if let Some(summary) = summary
                    .as_deref()
                    .map(trim)
                    .filter(|summary| summary.is_empty() == false)
                {
                    lines.extend([String::new(), format!("> {summary}")]);
                }
                lines.push(String::new());
                lines.extend(self.llms_tree(&root, site, is_full).await?);
                lines.push(String::new());
                document = Some(lines.join("\n"));
            }
        }

        Ok(document)
    }

    /// The root of the menu to serve and its language: the one of the content or of the tag it is linked to.
    async fn llms_root(
        &self,
        language_id: Option<&str>,
    ) -> Result<Option<(llm_menu::Model, Option<String>)>, DcoreError> {
        let roots = self
            .entities()
            .query::<llm_menu::Entity>()
            .filter(llm_menu::Column::Level.eq(1))
            .all()
            .await?;
        let mut languages = Vec::new();

        for root in &roots {
            let element = self.llms_element(root).await?;

            languages.push(element.and_then(|element| element.language_id().map(str::to_owned)));
        }

        let position = languages
            .iter()
            .position(|language| language.is_some() && language.as_deref() == language_id)
            .unwrap_or_default();

        Ok(roots.into_iter().zip(languages).nth(position))
    }

    async fn llms_tree(
        &self,
        root: &llm_menu::Model,
        site: Site<'_>,
        is_full: bool,
    ) -> Result<Vec<String>, DcoreError> {
        let navigation = root
            .relative_query()
            .children()
            .include_descendants()
            .include_self()
            .natural();
        let nodes = self.entities().navigate(navigation)?.all().await?;
        let mut lines = Vec::new();
        let mut hidden: Option<String> = None;

        for node in nodes {
            let is_hidden = hidden
                .as_ref()
                .is_some_and(|hidden| node.path.starts_with(&format!("{hidden}.")));

            if is_hidden == false {
                let linked = self.llms_linked(&node, site).await?;
                let is_linked = node.content_id.is_some() || node.tag_id.is_some();
                let is_seen = linked.as_ref().is_some_and(|linked| linked.url.is_some());

                hidden = (is_linked && is_seen == false).then(|| node.path.clone());
                if hidden.is_none() {
                    let node_lines = self.llms_node(&node, linked.as_ref(), site, is_full).await?;
                    let is_apart = is_full || node_lines.first().is_some_and(|line| line.starts_with('#'));

                    if node_lines.is_empty() == false && lines.is_empty() == false && is_apart {
                        lines.push(String::new());
                    }
                    lines.extend(node_lines);
                }
            }
        }

        Ok(lines)
    }

    async fn llms_element(&self, node: &llm_menu::Model) -> Result<Option<Element>, DcoreError> {
        let records = self.entities();

        Ok(match (node.content_id, node.tag_id) {
            (Some(_), _) => node.content(&records).one().await?.map(Element::from),
            (None, Some(_)) => node.tag(&records).one().await?.map(Element::from),
            (None, None) => None,
        })
    }

    async fn llms_linked(&self, node: &llm_menu::Model, site: Site<'_>) -> Result<Option<Linked>, DcoreError> {
        let records = self.entities();
        let mut linked = None;

        if let Some(element) = self.llms_element(node).await? {
            let slug = element.slug(&records).one().await?;
            let mut url = None;
            let mut title = None;

            if let Some(slug) = slug {
                let href = slug.link(&records).await?.with_template("host", site.hostname).href();

                url = Some(format!("{}:{href}.md", site.scheme));
                title = slug.xeo(&records).one().await?.and_then(|xeo| xeo.title);
            }
            linked = Some(Linked {
                url,
                title: title
                    .filter(|title| trim(title).is_empty() == false)
                    .unwrap_or_else(|| element.name().to_owned()),
                element,
            });
        }

        Ok(linked)
    }

    async fn llms_node(
        &self,
        node: &llm_menu::Model,
        linked: Option<&Linked>,
        site: Site<'_>,
        is_full: bool,
    ) -> Result<Vec<String>, DcoreError> {
        let given = |text: &str| Some(text.to_owned()).filter(|text| trim(text).is_empty() == false);
        let title = || linked.map(|linked| linked.title.clone());
        let name = given(&node.name).or_else(title).unwrap_or_default();
        let mut lines = Vec::new();

        if node.level == 2 && name.is_empty() == false {
            lines.push(format!("## {name}"));
        }
        if let Some(url) = linked.and_then(|linked| linked.url.as_ref()) {
            let description = node
                .description
                .as_deref()
                .and_then(given)
                .or_else(title)
                .unwrap_or_default();
            let description = trim(&description);

            lines.push(match description.is_empty() || description == trim(&name) {
                true => format!("- [{name}]({url})"),
                false => format!("- [{name}]({url}): {description}"),
            });
        }
        if let (true, Some(linked)) = (is_full, linked) {
            let markdown = self
                .element_markdown(&linked.element, RecordsKind::Entities, site)
                .await?;

            if lines.is_empty() == false {
                lines.push(String::new());
            }
            lines.push(shift_headings(&markdown));
        }

        Ok(lines)
    }
}

/// The headings of a markdown two levels down; a section that falls beyond the sixth level goes with its text.
fn shift_headings(markdown: &str) -> String {
    let shifted = HEADING.replace_all(markdown, "##$1 ");
    let mut is_skipped = false;
    let lines = shifted.split('\n').filter(|line| {
        if let Some(heading) = HEADING_LEVEL.captures(line) {
            is_skipped = heading[1].len() > 6;
        }

        is_skipped == false
    });

    lines.collect::<Vec<&str>>().join("\n")
}
