use std::time::Duration;

use blackcube_hazeltree::{HazeltreeEntity, HazeltreeSelect};

use crate::dcore::DcoreScope;
use crate::entity::DcoreEntity;
use crate::error::DcoreError;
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
