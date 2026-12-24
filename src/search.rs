use std::collections::BTreeSet;

use sea_orm::sea_query::{Alias, Expr, ExprTrait, Func, Query, SimpleExpr};
use sea_orm::{EntityTrait, Order};

use crate::error::DcoreError;
use crate::models::{bloc, content, content_bloc, elastic_schema, tag, tag_bloc};
use crate::records::Records;
use crate::scoped_query::ScopedQuery;

impl Records {
    /// The contents that hold a text, the ones that hold it the most first: in their name, in the texts of their own
    /// properties and in the ones of their blocs.
    pub async fn search_contents(&self, search: &str) -> Result<ScopedQuery<content::Entity>, DcoreError> {
        let blocs = held_blocs(
            content_bloc::Entity,
            content_bloc::Column::BlocId,
            content_bloc::Column::ContentId,
            (content::Entity, content::Column::Id),
        );
        let relevance = self
            .relevance(
                search,
                (content::Entity, content::Column::Name),
                (content::Entity, content::Column::Extras),
                blocs,
            )
            .await?;

        Ok(ranked(self.query::<content::Entity>(), relevance))
    }

    /// The tags that hold a text, the ones that hold it the most first.
    pub async fn search_tags(&self, search: &str) -> Result<ScopedQuery<tag::Entity>, DcoreError> {
        let blocs = held_blocs(
            tag_bloc::Entity,
            tag_bloc::Column::BlocId,
            tag_bloc::Column::TagId,
            (tag::Entity, tag::Column::Id),
        );
        let relevance = self
            .relevance(
                search,
                (tag::Entity, tag::Column::Name),
                (tag::Entity, tag::Column::Extras),
                blocs,
            )
            .await?;

        Ok(ranked(self.query::<tag::Entity>(), relevance))
    }

    /// How many times a text is in an element and in its blocs.
    async fn relevance(
        &self,
        search: &str,
        name: impl sea_orm::sea_query::IntoColumnRef,
        extras: impl sea_orm::sea_query::IntoColumnRef,
        held_blocs: sea_orm::sea_query::SelectStatement,
    ) -> Result<SimpleExpr, DcoreError> {
        let extras = Expr::col(extras);
        let page_fields = self.text_fields(&["page", "common"]).await?;
        let of_element = page_fields
            .iter()
            .fold(occurrences(Expr::col(name), search), |sum, field| {
                sum.add(occurrences(property(extras.clone(), field), search))
            });
        let bloc_fields = self.text_fields(&["bloc", "common"]).await?;
        let bloc_extras = Expr::col((bloc::Entity, bloc::Column::Extras));
        let of_bloc = bloc_fields
            .iter()
            .map(|field| occurrences(property(bloc_extras.clone(), field), search))
            .reduce(SimpleExpr::add);

        Ok(match of_bloc {
            Some(of_bloc) => {
                let of_blocs = Query::select()
                    .expr(Func::coalesce([Func::sum(of_bloc).into(), Expr::val(0)]))
                    .from(bloc::Entity)
                    .and_where(Expr::col((bloc::Entity, bloc::Column::Id)).in_subquery(held_blocs))
                    .to_owned();

                of_element.add(SimpleExpr::SubQuery(None, Box::new(of_blocs.into())))
            }
            None => of_element,
        })
    }

    /// The names of the properties that hold a text, in the active schemas of some kinds.
    async fn text_fields(&self, kinds: &[&str]) -> Result<BTreeSet<String>, DcoreError> {
        let schemas = self.scope().elastic_schemas().await?;
        let is_searched = |record: &elastic_schema::Model| record.active && kinds.contains(&record.kind.as_str());
        let mut fields = BTreeSet::new();

        for schema in schemas.iter().filter(|schema| is_searched(&schema.record)) {
            let json = schema.json();

            fields.extend(
                schema
                    .names()
                    .iter()
                    .filter(|name| {
                        let property = &json["properties"][name.as_str()];
                        let format = property["format"].as_str();

                        property["type"] == "string"
                            && format.is_none_or(|format| matches!(format, "textarea" | "wysiwyg"))
                    })
                    .cloned(),
            );
        }

        Ok(fields)
    }
}

fn ranked<E: crate::entity::DcoreEntity>(query: ScopedQuery<E>, relevance: SimpleExpr) -> ScopedQuery<E> {
    query.filter(relevance.clone().gt(0)).order_by(relevance, Order::Desc)
}

/// The ids of the blocs of the element a query is reading.
fn held_blocs<P: EntityTrait, E: EntityTrait>(
    table: P,
    bloc_id: P::Column,
    owner_id: P::Column,
    owner: (E, E::Column),
) -> sea_orm::sea_query::SelectStatement {
    Query::select()
        .column((table, bloc_id))
        .from(table)
        .and_where(Expr::col((table, owner_id)).equals(owner))
        .to_owned()
}

/// The text of a free property, read in its JSON column.
fn property(extras: SimpleExpr, name: &str) -> SimpleExpr {
    Func::cust(Alias::new("JSON_VALUE"))
        .arg(extras)
        .arg(format!("$.{name}"))
        .into()
}

/// How many times a text is in another, whatever their case.
fn occurrences(column: SimpleExpr, search: &str) -> SimpleExpr {
    let text = || SimpleExpr::from(Func::lower(Func::coalesce([column.clone(), Expr::val("")])));
    let length = |text: SimpleExpr| SimpleExpr::from(Func::char_length(text));
    let without = Func::cust(Alias::new("REPLACE"))
        .arg(text())
        .arg(Func::lower(Expr::val(search)))
        .arg("");

    length(text())
        .sub(length(without.into()))
        .div(length(Expr::val(search)))
}
