use std::fmt;
use std::str::FromStr;

use crate::entity::DcoreEntity;
use crate::error::DcoreError;
use crate::link::Link;
use crate::models::{author, bloc, content, language, slug, tag, r#type};
use crate::records::Records;
use crate::scoped_query::ScopedQuery;

/// The kinds of elements that have an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ElementKind {
    Content,
    Tag,
}

/// The route of an element, `dcore-c-12` for a content, `dcore-t-3` for a tag: what a menu or a bloc keeps in place of
/// its URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ElementRoute {
    pub kind: ElementKind,
    pub id: i64,
}

/// A text that is not the route of an element.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("\"{0}\" is not the route of an element")]
pub struct NotARoute(String);

impl FromStr for ElementRoute {
    type Err = NotARoute;

    fn from_str(route: &str) -> Result<Self, NotARoute> {
        let (kind, id) = match route.split_at_checked("dcore-c-".len()) {
            Some(("dcore-c-", id)) => (Some(ElementKind::Content), id),
            Some(("dcore-t-", id)) => (Some(ElementKind::Tag), id),
            _ => (None, ""),
        };
        // As the PHP reads it: a line feed may end the route
        let id = id.strip_suffix('\n').unwrap_or(id);
        let id = match id.bytes().all(|byte| byte.is_ascii_digit()) {
            true => id.parse().ok(),
            false => None,
        };

        kind.zip(id)
            .map(|(kind, id)| Self { kind, id })
            .ok_or_else(|| NotARoute(route.to_owned()))
    }
}

impl fmt::Display for ElementRoute {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match self.kind {
            ElementKind::Content => "c",
            ElementKind::Tag => "t",
        };

        write!(formatter, "dcore-{kind}-{}", self.id)
    }
}

/// A content or a tag: what an address of the site gives.
#[derive(Debug, Clone, PartialEq)]
pub enum Element {
    Content(content::Model),
    Tag(tag::Model),
}

impl From<content::Model> for Element {
    fn from(content: content::Model) -> Self {
        Self::Content(content)
    }
}

impl From<tag::Model> for Element {
    fn from(tag: tag::Model) -> Self {
        Self::Tag(tag)
    }
}

/// The same field, or the same relation, of a content or of a tag.
macro_rules! either {
    ($element:expr, $record:ident => $value:expr) => {
        match $element {
            Element::Content($record) => $value,
            Element::Tag($record) => $value,
        }
    };
}

impl Element {
    pub fn route(&self) -> ElementRoute {
        let kind = match self {
            Self::Content(_) => ElementKind::Content,
            Self::Tag(_) => ElementKind::Tag,
        };

        ElementRoute { kind, id: self.id() }
    }

    pub fn id(&self) -> i64 {
        either!(self, record => record.id)
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Content(content) => content.name.as_deref().unwrap_or_default(),
            Self::Tag(tag) => &tag.name,
        }
    }

    pub fn slug_id(&self) -> Option<i64> {
        either!(self, record => record.slug_id)
    }

    pub fn type_id(&self) -> Option<i64> {
        either!(self, record => record.type_id)
    }

    pub fn language_id(&self) -> Option<&str> {
        either!(self, record => record.language_id.as_deref())
    }

    pub fn level(&self) -> i32 {
        either!(self, record => record.level)
    }

    /// The path of the element in its tree: `1.2.3`.
    pub fn tree_path(&self) -> &str {
        either!(self, record => &record.path)
    }

    pub fn slug(&self, records: &Records) -> ScopedQuery<slug::Entity> {
        either!(self, record => record.slug(records))
    }

    pub fn r#type(&self, records: &Records) -> ScopedQuery<r#type::Entity> {
        either!(self, record => record.r#type(records))
    }

    pub fn language(&self, records: &Records) -> ScopedQuery<language::Entity> {
        either!(self, record => record.language(records))
    }

    /// The blocs of the element, in their order.
    pub fn blocs(&self, records: &Records) -> ScopedQuery<bloc::Entity> {
        either!(self, record => record.blocs(records))
    }

    /// The authors of the element, in their order.
    pub fn authors(&self, records: &Records) -> ScopedQuery<author::Entity> {
        either!(self, record => record.authors(records))
    }

    /// The other elements of the translation group.
    pub async fn translations(&self, records: &Records) -> Result<Vec<Element>, DcoreError> {
        Ok(match self {
            Self::Content(content) => elements(content.translations(records)).await?,
            Self::Tag(tag) => elements(tag.translations(records)).await?,
        })
    }

    /// The link of the element: the one of its slug, with its language; `None` without a slug.
    pub async fn link(&self, records: &Records) -> Result<Option<Link>, DcoreError> {
        let link = match self.slug(records).one().await? {
            Some(slug) => Some(slug.link(records).await?.with_attribute("hrefLang", self.language_id())),
            None => None,
        };

        Ok(link)
    }

    /// The name of the handler that answers for the element: the one of its type.
    pub async fn handler(&self, records: &Records) -> Result<Option<String>, DcoreError> {
        Ok(self.r#type(records).one().await?.and_then(|r#type| r#type.handler))
    }
}

/// The records of a query, as elements.
pub(crate) async fn elements<E>(query: ScopedQuery<E>) -> Result<Vec<Element>, DcoreError>
where
    E: DcoreEntity,
    Element: From<E::Model>,
{
    Ok(query.all().await?.into_iter().map(Element::from).collect())
}

impl slug::Model {
    /// The link of the slug. A redirection — a target URL and an HTTP code — is its target URL as it is; otherwise the
    /// path of the slug, on its host when it is served on one only.
    pub async fn link(&self, records: &Records) -> Result<Link, DcoreError> {
        let link = match (&self.target_url, self.http_code) {
            (Some(target_url), Some(_)) => Link::new(target_url),
            _ => {
                let link = Link::to_path(&self.path);
                let host = match self.host_id > 1 {
                    true => records
                        .hosts()
                        .await?
                        .iter()
                        .find(|host| host.id == self.host_id)
                        .cloned(),
                    false => None,
                };

                match host {
                    Some(host) => link.with_template("host", &host.name),
                    None => link,
                }
            }
        };

        Ok(link)
    }

    /// The content, or the tag, the slug leads to.
    pub async fn element(&self, records: &Records) -> Result<Option<Element>, DcoreError> {
        let content = self.content(records).one().await?;

        Ok(match content {
            Some(content) => Some(content.into()),
            None => self.tag(records).one().await?.map(Element::from),
        })
    }
}
