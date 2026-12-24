use std::collections::HashMap;
use std::time::Duration;

use blackcube_hazeltree::{HazeltreeEntity, HazeltreeSelect};
use sea_orm::ColumnTrait;

use crate::dcore::DcoreScope;
use crate::element::{Element, ElementKind, ElementRoute, elements};
use crate::entity::DcoreEntity;
use crate::error::DcoreError;
use crate::models::{content, host, slug, tag, r#type};
use crate::scoped_query::ScopedQuery;

/// How long the results a visitor reads are kept.
const ENTITIES_TTL: Duration = Duration::from_secs(3600);

/// Who the records are read for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordsKind {
    /// The administration: every row, never from the cache.
    Models,
    /// A visitor: the visible rows, from the cache.
    Entities,
}

/// The records of the CMS as a visitor or the administration reads them. What is read from a record is read the same
/// way: the slug of a content read for a visitor is a slug the visitor may see.
#[derive(Clone)]
pub struct Records {
    scope: DcoreScope,
    kind: RecordsKind,
}

impl Records {
    pub(crate) fn new(scope: DcoreScope, kind: RecordsKind) -> Self {
        Self { scope, kind }
    }

    pub fn scope(&self) -> &DcoreScope {
        &self.scope
    }

    pub fn kind(&self) -> RecordsKind {
        self.kind
    }

    /// The rows of a table.
    pub fn query<E: DcoreEntity>(&self) -> ScopedQuery<E> {
        self.kept(ScopedQuery::new(self.scope.clone(), E::base_select()))
    }

    /// The nodes a navigation in a tree gives: `records.navigate(content.relative_query().children())`.
    pub fn navigate<E>(&self, navigation: HazeltreeSelect<E>) -> Result<ScopedQuery<E>, DcoreError>
    where
        E: DcoreEntity + HazeltreeEntity,
    {
        Ok(self.kept(ScopedQuery::new(self.scope.clone(), navigation.into_select()?)))
    }

    /// The element of a route.
    pub async fn element(&self, route: ElementRoute) -> Result<Option<Element>, DcoreError> {
        Ok(self.elements_of(route.kind, vec![route.id]).await?.pop())
    }

    /// The URL of an element: a public path, or an absolute URL when it is served on one host or redirected. `None` for a
    /// text that is not the route of an element, and for an element without an address.
    pub async fn url(&self, route: &str) -> Result<Option<String>, DcoreError> {
        Ok(self.urls(&[route]).await?.remove(route).flatten())
    }

    /// The URLs of many routes, in a number of statements that does not depend on theirs. A route already asked for a
    /// visitor is not read again by the same request.
    pub async fn urls(&self, routes: &[&str]) -> Result<HashMap<String, Option<String>>, DcoreError> {
        let mut known = match self.kind {
            RecordsKind::Entities => self.scope.urls().lock().await.clone(),
            RecordsKind::Models => HashMap::new(),
        };
        let missing = routes
            .iter()
            .filter(|route| known.contains_key(**route) == false)
            .copied()
            .collect::<Vec<&str>>();

        if missing.is_empty() == false {
            let read = self.read_urls(&missing).await?;

            if self.kind == RecordsKind::Entities {
                self.scope.urls().lock().await.extend(read.clone());
            }
            known.extend(read);
        }
        known.retain(|route, _| routes.contains(&route.as_str()));

        Ok(known)
    }

    /// The first value that leads somewhere: the URL of an element when it is its route, itself otherwise.
    pub async fn first_url(&self, values: &[Option<&str>]) -> Result<Option<String>, DcoreError> {
        let mut url = None;

        for value in values.iter().flatten().filter(|value| value.is_empty() == false) {
            if url.is_none() {
                url = match value.parse::<ElementRoute>() {
                    Ok(_) => self.url(value).await?,
                    Err(_) => Some((*value).to_owned()),
                };
            }
        }

        Ok(url)
    }

    /// The first active element whose type has a handler, in a language first, then in any: the page of an error.
    pub async fn element_of_handler(
        &self,
        handler: &str,
        language_id: Option<&str>,
    ) -> Result<Option<Element>, DcoreError> {
        let r#type = self
            .query::<r#type::Entity>()
            .filter(r#type::Column::Handler.eq(handler))
            .one()
            .await?;
        let mut element = None;

        if let Some(r#type) = r#type {
            if language_id.is_some() {
                element = self.first_of_type(&r#type, language_id).await?;
            }
            if element.is_none() {
                element = self.first_of_type(&r#type, None).await?;
            }
        }

        Ok(element)
    }

    /// The hosts the records may be served on.
    pub(crate) async fn hosts(&self) -> Result<Vec<host::Model>, DcoreError> {
        let hosts = self.scope.hosts().await?;

        Ok(hosts
            .iter()
            .filter(|host| host.active || self.kind == RecordsKind::Models)
            .cloned()
            .collect())
    }

    async fn first_of_type(
        &self,
        r#type: &r#type::Model,
        language_id: Option<&str>,
    ) -> Result<Option<Element>, DcoreError> {
        let mut element = None;

        if r#type.content_allowed {
            let contents = self
                .query::<content::Entity>()
                .filter(content::Column::TypeId.eq(r#type.id))
                .active(true);

            element = with_language(contents, language_id).one().await?.map(Element::from);
        }
        if element.is_none() && r#type.tag_allowed {
            let tags = self
                .query::<tag::Entity>()
                .filter(tag::Column::TypeId.eq(r#type.id))
                .active(true);

            element = with_language(tags, language_id).one().await?.map(Element::from);
        }

        Ok(element)
    }

    async fn elements_of(&self, kind: ElementKind, ids: Vec<i64>) -> Result<Vec<Element>, DcoreError> {
        match (kind, ids.is_empty()) {
            (_, true) => Ok(Vec::new()),
            (ElementKind::Content, _) => {
                elements(self.query::<content::Entity>().filter(content::Column::Id.is_in(ids))).await
            }
            (ElementKind::Tag, _) => elements(self.query::<tag::Entity>().filter(tag::Column::Id.is_in(ids))).await,
        }
    }

    async fn read_urls(&self, routes: &[&str]) -> Result<HashMap<String, Option<String>>, DcoreError> {
        let mut urls = routes
            .iter()
            .map(|route| ((*route).to_owned(), None))
            .collect::<HashMap<String, Option<String>>>();
        let parsed = routes
            .iter()
            .filter_map(|route| route.parse::<ElementRoute>().ok())
            .collect::<Vec<ElementRoute>>();
        let ids = |kind| {
            parsed
                .iter()
                .filter(|route| route.kind == kind)
                .map(|route| route.id)
                .collect::<Vec<i64>>()
        };
        let mut elements = self
            .elements_of(ElementKind::Content, ids(ElementKind::Content))
            .await?;

        elements.extend(self.elements_of(ElementKind::Tag, ids(ElementKind::Tag)).await?);

        let slug_ids = elements.iter().filter_map(Element::slug_id).collect::<Vec<i64>>();
        let slugs = match slug_ids.is_empty() {
            true => Vec::new(),
            false => {
                self.relation::<slug::Entity>()
                    .filter(slug::Column::Id.is_in(slug_ids))
                    .all()
                    .await?
            }
        };

        for element in elements {
            if let Some(slug) = slugs.iter().find(|slug| Some(slug.id) == element.slug_id()) {
                urls.insert(element.route().to_string(), Some(slug.link(self).await?.href()));
            }
        }

        Ok(urls)
    }

    /// The rows a record is linked to: visible for a visitor, and read each time as the PHP does.
    pub(crate) fn relation<E: DcoreEntity>(&self) -> ScopedQuery<E> {
        self.visible(ScopedQuery::new(self.scope.clone(), E::base_select()))
    }

    fn kept<E: DcoreEntity>(&self, query: ScopedQuery<E>) -> ScopedQuery<E> {
        match self.kind {
            RecordsKind::Models => query,
            RecordsKind::Entities => self.visible(query).cache(Some(ENTITIES_TTL)),
        }
    }

    fn visible<E: DcoreEntity>(&self, query: ScopedQuery<E>) -> ScopedQuery<E> {
        match self.kind == RecordsKind::Entities && E::is_publishable() {
            true => query.publishable(true),
            false => query,
        }
    }
}

fn with_language<E: DcoreEntity>(query: ScopedQuery<E>, language_id: Option<&str>) -> ScopedQuery<E> {
    match language_id {
        Some(language_id) => query.language(language_id),
        None => query,
    }
}
