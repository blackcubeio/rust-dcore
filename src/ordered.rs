use std::marker::PhantomData;

use sea_orm::sea_query::{Expr, ExprTrait};
use sea_orm::{ColumnTrait, ConnectionTrait, EntityTrait, IntoActiveModel, ModelTrait, QueryFilter, TransactionTrait};

use crate::dcore::DcoreScope;
use crate::entity::{DcoreEntity, now};
use crate::error::DcoreError;
use crate::models::{bloc, content, content_author, content_bloc, tag, tag_author, tag_bloc, xeo, xeo_bloc};
use crate::scoped_query::ScopedQuery;

/// A link table that keeps an order: the blocs of a content, the authors of a tag…
pub trait OrderedLink: DcoreEntity<ActiveModel: Send, Model: IntoActiveModel<Self::ActiveModel>> {
    /// Whether what is linked goes with its link: a bloc belongs to its element, an author does not.
    const IS_OWNED: bool;

    fn owner_column() -> Self::Column;

    fn linked_column() -> Self::Column;

    fn order_column() -> Self::Column;

    fn new_link(owner_id: i64, linked_id: i64, order: i32) -> Self::ActiveModel;

    fn order_of(link: &Self::Model) -> i32;
}

macro_rules! ordered_link {
    ($table:ident, $owner:ident, $owner_column:ident, $linked:ident, $linked_column:ident, $is_owned:literal) => {
        impl OrderedLink for $table::Entity {
            const IS_OWNED: bool = $is_owned;

            fn owner_column() -> $table::Column {
                $table::Column::$owner_column
            }

            fn linked_column() -> $table::Column {
                $table::Column::$linked_column
            }

            fn order_column() -> $table::Column {
                $table::Column::Order
            }

            fn new_link(owner_id: i64, linked_id: i64, order: i32) -> $table::ActiveModel {
                $table::ActiveModel {
                    $owner: sea_orm::ActiveValue::Set(owner_id),
                    $linked: sea_orm::ActiveValue::Set(linked_id),
                    order: sea_orm::ActiveValue::Set(order),
                    date_create: sea_orm::ActiveValue::Set(now()),
                    date_update: sea_orm::ActiveValue::Set(Some(now())),
                }
            }

            fn order_of(link: &$table::Model) -> i32 {
                link.order
            }
        }
    };
}

ordered_link!(content_bloc, content_id, ContentId, bloc_id, BlocId, true);
ordered_link!(tag_bloc, tag_id, TagId, bloc_id, BlocId, true);
ordered_link!(xeo_bloc, xeo_id, XeoId, bloc_id, BlocId, true);
ordered_link!(content_author, content_id, ContentId, author_id, AuthorId, false);
ordered_link!(tag_author, tag_id, TagId, author_id, AuthorId, false);

/// What is linked to a record, in its order: the places go from 1 to the count.
pub struct OrderedLinks<P: OrderedLink> {
    scope: DcoreScope,
    owner_id: i64,
    table: PhantomData<P>,
}

impl content::Model {
    /// The places of the blocs of the content.
    pub fn ordered_blocs(&self, scope: &DcoreScope) -> OrderedLinks<content_bloc::Entity> {
        OrderedLinks::new(scope, self.id)
    }

    /// The places of the authors of the content.
    pub fn ordered_authors(&self, scope: &DcoreScope) -> OrderedLinks<content_author::Entity> {
        OrderedLinks::new(scope, self.id)
    }
}

impl tag::Model {
    /// The places of the blocs of the tag.
    pub fn ordered_blocs(&self, scope: &DcoreScope) -> OrderedLinks<tag_bloc::Entity> {
        OrderedLinks::new(scope, self.id)
    }

    /// The places of the authors of the tag.
    pub fn ordered_authors(&self, scope: &DcoreScope) -> OrderedLinks<tag_author::Entity> {
        OrderedLinks::new(scope, self.id)
    }
}

impl xeo::Model {
    /// The places of the blocs of the Xeo.
    pub fn ordered_blocs(&self, scope: &DcoreScope) -> OrderedLinks<xeo_bloc::Entity> {
        OrderedLinks::new(scope, self.id)
    }
}

impl<P: OrderedLink> OrderedLinks<P>
where
    P::Model: ModelTrait<Entity = P>,
{
    fn new(scope: &DcoreScope, owner_id: i64) -> Self {
        Self {
            scope: scope.clone(),
            owner_id,
            table: PhantomData,
        }
    }

    pub async fn count(&self) -> Result<i32, DcoreError> {
        Ok(self.links().count().await?.try_into().unwrap_or(i32::MAX))
    }

    pub async fn contains(&self, linked_id: i64) -> Result<bool, DcoreError> {
        Ok(self.link(linked_id).await?.is_some())
    }

    /// Links a record at a place, the ones after it moved down. Without a place, or with one past the end, it is the last.
    /// Nothing when it is linked already.
    pub async fn attach(&self, linked_id: i64, place: Option<i32>) -> Result<(), DcoreError> {
        if self.contains(linked_id).await? == false {
            let last = self.count().await? + 1;
            let place = place.filter(|place| (1..=last).contains(place)).unwrap_or(last);
            let transaction = self.scope.database().begin().await?;

            self.shift(&transaction, place, i32::MAX, 1).await?;
            P::insert(P::new_link(self.owner_id, linked_id, place))
                .exec_without_returning(&transaction)
                .await?;
            transaction.commit().await?;
            self.scope.forget_table_updates().await;
        }

        Ok(())
    }

    /// Unlinks a record, the ones after it moved up. A bloc is deleted, an author stays.
    pub async fn detach(&self, linked_id: i64) -> Result<(), DcoreError> {
        if let Some(link) = self.link(linked_id).await? {
            let place = P::order_of(&link);
            let transaction = self.scope.database().begin().await?;

            link.delete(&transaction).await?;
            if P::IS_OWNED {
                bloc::Entity::delete_by_id(linked_id).exec(&transaction).await?;
            }
            self.shift(&transaction, place + 1, i32::MAX, -1).await?;
            transaction.commit().await?;
            self.scope.forget_table_updates().await;
        }

        Ok(())
    }

    /// Moves a record to a place, kept between 1 and the count.
    pub async fn move_to(&self, linked_id: i64, place: i32) -> Result<(), DcoreError> {
        if let Some(link) = self.link(linked_id).await? {
            let current = P::order_of(&link);
            let place = place.clamp(1, self.count().await?);

            if place != current {
                let transaction = self.scope.database().begin().await?;

                match current < place {
                    true => self.shift(&transaction, current + 1, place, -1).await?,
                    false => self.shift(&transaction, place, current - 1, 1).await?,
                }
                set_order::<P>(&transaction, &link, place).await?;
                transaction.commit().await?;
                self.scope.forget_table_updates().await;
            }
        }

        Ok(())
    }

    pub async fn move_up(&self, linked_id: i64) -> Result<(), DcoreError> {
        self.swap(linked_id, -1).await
    }

    pub async fn move_down(&self, linked_id: i64) -> Result<(), DcoreError> {
        self.swap(linked_id, 1).await
    }

    /// Numbers the places again from 1, in their order.
    pub async fn renumber(&self) -> Result<(), DcoreError> {
        let links = self
            .links()
            .order_by(P::order_column(), sea_orm::Order::Asc)
            .all()
            .await?;
        let transaction = self.scope.database().begin().await?;

        for (link, place) in links.into_iter().zip(1..) {
            if P::order_of(&link) != place {
                set_order::<P>(&transaction, &link, place).await?;
            }
        }
        transaction.commit().await?;
        self.scope.forget_table_updates().await;

        Ok(())
    }

    fn links(&self) -> ScopedQuery<P> {
        self.scope
            .models()
            .query::<P>()
            .filter(P::owner_column().eq(self.owner_id))
    }

    async fn link(&self, linked_id: i64) -> Result<Option<P::Model>, DcoreError> {
        self.links().filter(P::linked_column().eq(linked_id)).one().await
    }

    /// Exchanges a record with the one at the next place; nothing when there is none.
    async fn swap(&self, linked_id: i64, step: i32) -> Result<(), DcoreError> {
        if let Some(link) = self.link(linked_id).await? {
            let current = P::order_of(&link);
            let other = self.links().filter(P::order_column().eq(current + step)).one().await?;

            if let Some(other) = other {
                let transaction = self.scope.database().begin().await?;

                set_order::<P>(&transaction, &other, current).await?;
                set_order::<P>(&transaction, &link, current + step).await?;
                transaction.commit().await?;
                self.scope.forget_table_updates().await;
            }
        }

        Ok(())
    }

    /// Moves the links between two places, both included, by a step.
    async fn shift(&self, database: &impl ConnectionTrait, from: i32, to: i32, step: i32) -> Result<(), DcoreError> {
        P::update_many()
            .col_expr(P::order_column(), Expr::col(P::order_column()).add(step))
            .col_expr(P::date_update_column(), Expr::value(now()))
            .filter(P::owner_column().eq(self.owner_id))
            .filter(P::order_column().between(from, to))
            .exec(database)
            .await?;

        Ok(())
    }
}

async fn set_order<P>(database: &impl ConnectionTrait, link: &P::Model, order: i32) -> Result<(), DcoreError>
where
    P: OrderedLink,
{
    P::update_many()
        .col_expr(P::order_column(), Expr::value(order))
        .col_expr(P::date_update_column(), Expr::value(now()))
        .filter(P::owner_column().eq(link.get(P::owner_column())))
        .filter(P::linked_column().eq(link.get(P::linked_column())))
        .exec(database)
        .await?;

    Ok(())
}
