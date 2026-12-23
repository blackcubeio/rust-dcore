use std::time::Duration;

use chrono::NaiveDateTime;
use sea_orm::sea_query::{Alias, Expr, ExprTrait, IntoCondition, Query, SimpleExpr};
use sea_orm::{
    ColumnTrait, Condition, IntoSimpleExpr, Order, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, QueryTrait,
    Select,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use crate::dcore::DcoreScope;
use crate::entity::DcoreEntity;
use crate::error::DcoreError;

/// How the results of a query are kept.
#[derive(Debug, Clone, Copy)]
struct CacheOptions {
    ttl: Option<Duration>,
}

/// A kept result, with the latest update of its table when it was read.
#[derive(Serialize, Deserialize)]
struct Kept<T> {
    value: T,
    table_update: Option<NaiveDateTime>,
}

/// A query of the CMS: a `Select` of sea-orm with the scopes of the visibility and the cache of its results.
///
/// A scope that reads a column the table does not have does nothing.
#[derive(Clone)]
pub struct ScopedQuery<E: DcoreEntity> {
    scope: DcoreScope,
    select: Select<E>,
    reference_date: Option<String>,
    cache_options: Option<CacheOptions>,
    is_ordered: bool,
    is_empty: bool,
}

impl<E: DcoreEntity> ScopedQuery<E> {
    pub(crate) fn new(scope: DcoreScope, select: Select<E>) -> Self {
        Self {
            scope,
            select,
            reference_date: None,
            cache_options: None,
            is_ordered: false,
            is_empty: false,
        }
    }

    /// The rows that are active, or the ones that are not.
    pub fn active(self, active: bool) -> Self {
        match E::active_column() {
            Some(column) => self.filter(column.eq(active)),
            None => self,
        }
    }

    /// The rows of a language.
    pub fn language(self, language_id: &str) -> Self {
        match E::language_column() {
            Some(column) => self.filter(column.eq(language_id)),
            None => self,
        }
    }

    /// The date `available()` and `publishable()` compare the publication windows with, in place of now. To give before
    /// them.
    pub fn at_date(mut self, date: impl Into<String>) -> Self {
        self.reference_date = Some(date.into());

        self
    }

    /// The rows that are active and in their publication window, or the ones that are not.
    pub fn available(self, available: bool) -> Self {
        let preview = self.scope.preview().clone();
        let date = self.compared_date();
        let mut query = self;

        if preview.is_active() == false {
            query = query.active(available);
        }
        if let (Some((start, end)), true) = (E::date_columns(), query.is_filtered()) {
            let (start, end) = (start.into_simple_expr(), end.into_simple_expr());

            query = match available {
                true => query
                    .filter(
                        Condition::any()
                            .add(start.clone().is_null())
                            .add(start.lte(date.clone())),
                    )
                    .filter(Condition::any().add(end.clone().is_null()).add(end.gte(date))),
                false => query.filter(Condition::any().add(start.gt(date.clone())).add(end.lt(date))),
            };
        }

        query
    }

    /// The rows a visitor may see: available, and in a tree none of whose ancestors hides them.
    pub fn publishable(self, publishable: bool) -> Self {
        let Some((left, right)) = E::tree_columns() else {
            return self.available(publishable);
        };
        let hidden = self.hidden_ancestor();

        match hidden {
            None => self,
            Some(hidden) => {
                let ancestors = Alias::new("ancestors");
                let hiding = Query::select()
                    .expr(Expr::val(1))
                    .from_as(E::default(), ancestors.clone())
                    .and_where(Expr::col((ancestors.clone(), left)).lte(left.into_simple_expr()))
                    .and_where(Expr::col((ancestors, right)).gte(right.into_simple_expr()))
                    .cond_where(hidden)
                    .to_owned();

                match publishable {
                    true => self.filter(Expr::exists(hiding).not()),
                    false => self.filter(Expr::exists(hiding)),
                }
            }
        }
    }

    /// Keeps the results of `one()` and `all()` in the cache of the application, until a row of the table is written.
    pub fn cache(mut self, ttl: Option<Duration>) -> Self {
        self.cache_options = Some(CacheOptions { ttl });

        self
    }

    pub fn filter(mut self, condition: impl IntoCondition) -> Self {
        self.select = self.select.filter(condition.into_condition());

        self
    }

    /// An order of the caller: the one of the tree is then left out.
    pub fn order_by(mut self, expression: impl IntoSimpleExpr, order: Order) -> Self {
        if self.is_ordered == false {
            QueryOrder::query(&mut self.select).clear_order_by();
        }
        self.is_ordered = true;
        self.select = self.select.order_by(expression, order);

        self
    }

    pub fn limit(mut self, limit: u64) -> Self {
        self.select = self.select.limit(limit);

        self
    }

    pub fn offset(mut self, offset: u64) -> Self {
        self.select = self.select.offset(offset);

        self
    }

    /// A query that reads nothing.
    pub fn none(mut self) -> Self {
        self.is_empty = true;

        self
    }

    /// Changes the `Select` itself: a join, for instance.
    pub fn modify(mut self, change: impl FnOnce(Select<E>) -> Select<E>) -> Self {
        self.select = change(self.select);

        self
    }

    /// The `Select` of sea-orm, for what the query does not do.
    pub fn into_select(self) -> Select<E> {
        match self.is_empty {
            true => self.select.filter(Expr::val(1).eq(0)),
            false => self.select,
        }
    }

    pub async fn all(self) -> Result<Vec<E::Model>, DcoreError> {
        match self.is_empty {
            true => Ok(Vec::new()),
            false => {
                let database = self.scope.database().clone();
                let select = self.select.clone();

                self.kept("all", async move || Ok(select.all(&database).await?), |_| true)
                    .await
            }
        }
    }

    pub async fn one(self) -> Result<Option<E::Model>, DcoreError> {
        match self.is_empty {
            true => Ok(None),
            false => {
                let database = self.scope.database().clone();
                let select = self.select.clone();

                // As in the PHP, the absence of a row is not kept
                self.kept("one", async move || Ok(select.one(&database).await?), Option::is_some)
                    .await
            }
        }
    }

    pub async fn count(self) -> Result<u64, DcoreError> {
        match self.is_empty {
            true => Ok(0),
            false => Ok(PaginatorTrait::count(self.select, self.scope.database()).await?),
        }
    }

    pub async fn exists(self) -> Result<bool, DcoreError> {
        Ok(self.limit(1).count().await? > 0)
    }

    async fn kept<T>(
        &self,
        method: &str,
        read: impl AsyncFnOnce() -> Result<T, DcoreError>,
        is_served: impl Fn(&T) -> bool,
    ) -> Result<T, DcoreError>
    where
        T: DeserializeOwned + Serialize,
    {
        let (Some(cache_options), Some((cache, prefix))) = (self.cache_options, self.scope.cache()) else {
            return read().await;
        };
        let key = format!("{prefix}{}", self.cache_key(method));
        let table_update = self.scope.table_update::<E>().await?;
        let known = cache.get(&key).await.map_err(DcoreError::Cache)?;
        // An entry that does not read — written by another version of the application — is read again
        let known = known
            .and_then(|known| serde_json::from_slice::<Kept<T>>(&known).ok())
            .filter(|kept| kept.table_update == table_update && is_served(&kept.value));

        match known {
            Some(kept) => Ok(kept.value),
            None => {
                let kept = Kept {
                    value: read().await?,
                    table_update,
                };

                cache
                    .set(&key, serde_json::to_vec(&kept)?, cache_options.ttl)
                    .await
                    .map_err(DcoreError::Cache)?;

                Ok(kept.value)
            }
        }
    }

    /// `dcore.<table>.<sha1 of the method and of the SQL>`
    fn cache_key(&self, method: &str) -> String {
        let statement = self.select.build(sea_orm::DbBackend::MySql).to_string();
        let digest = Sha1::digest(format!("{method}:{statement}"));

        format!("dcore.{}.{digest:x}", E::default().table_name())
    }

    /// Whether the visibility filters at all: a preview without a date shows everything.
    fn is_filtered(&self) -> bool {
        self.scope.preview().is_active() == false || self.scope.preview().simulate_date().is_some()
    }

    /// The date of the preview, else the one of `at_date()`, else now.
    fn compared_date(&self) -> SimpleExpr {
        self.scope
            .preview()
            .simulate_date()
            .or(self.reference_date.as_deref())
            .map_or_else(|| Expr::cust("NOW()"), Expr::val)
    }

    /// What makes an ancestor hide its descendants, `None` when nothing does.
    fn hidden_ancestor(&self) -> Option<Condition> {
        let ancestors = Alias::new("ancestors");
        let date = self.compared_date();
        let mut hidden = Condition::any();

        if let (Some(active), false) = (E::active_column(), self.scope.preview().is_active()) {
            hidden = hidden.add(Expr::col((ancestors.clone(), active)).eq(false));
        }
        if let (Some((start, end)), true) = (E::date_columns(), self.is_filtered()) {
            // A comparison with NULL is never true: no need to ask for the dates that are set
            hidden = hidden
                .add(Expr::col((ancestors.clone(), start)).gt(date.clone()))
                .add(Expr::col((ancestors, end)).lt(date));
        }

        match hidden.is_empty() {
            true => None,
            false => Some(hidden),
        }
    }
}
