//! What a record is linked to. A relation is read as its record was: for a visitor, or for the administration.

use sea_orm::sea_query::{Expr, ExprTrait, Query};
use sea_orm::{ColumnTrait, JoinType, Order, QueryTrait};

use crate::entity::DcoreEntity;
use crate::models::*;
use crate::records::Records;
use crate::scoped_query::ScopedQuery;

/// The rows a link table gives for a record.
fn through<E, P>(
    records: &Records,
    id: E::Column,
    links: P,
    linked_id: P::Column,
    owner_id: P::Column,
    owner: i64,
) -> ScopedQuery<E>
where
    E: DcoreEntity,
    P: DcoreEntity,
{
    let linked = Query::select()
        .column((links, linked_id))
        .from(links)
        .and_where(owner_id.eq(owner))
        .to_owned();

    records.relation::<E>().filter(id.in_subquery(linked))
}

/// The rows a link table gives for a record, in the order the link table keeps.
fn ordered_through<E, P>(
    records: &Records,
    id: E::Column,
    links: P,
    linked_id: P::Column,
    owner_id: P::Column,
    order: P::Column,
    owner: i64,
) -> ScopedQuery<E>
where
    E: DcoreEntity,
    P: DcoreEntity,
{
    let link = Expr::col((E::default(), id))
        .equals((links, linked_id))
        .and(owner_id.eq(owner));

    records
        .relation::<E>()
        .modify(|mut select| {
            QueryTrait::query(&mut select).join(JoinType::InnerJoin, links, link);

            select
        })
        .order_by(order, Order::Asc)
}

impl author::Model {
    pub fn content_authors(&self, records: &Records) -> ScopedQuery<content_author::Entity> {
        records.relation().filter(content_author::Column::AuthorId.eq(self.id))
    }

    pub fn tag_authors(&self, records: &Records) -> ScopedQuery<tag_author::Entity> {
        records.relation().filter(tag_author::Column::AuthorId.eq(self.id))
    }

    pub fn contents(&self, records: &Records) -> ScopedQuery<content::Entity> {
        through(
            records,
            content::Column::Id,
            content_author::Entity,
            content_author::Column::ContentId,
            content_author::Column::AuthorId,
            self.id,
        )
    }

    pub fn tags(&self, records: &Records) -> ScopedQuery<tag::Entity> {
        through(
            records,
            tag::Column::Id,
            tag_author::Entity,
            tag_author::Column::TagId,
            tag_author::Column::AuthorId,
            self.id,
        )
    }
}

impl bloc::Model {
    pub fn elastic_schema(&self, records: &Records) -> ScopedQuery<elastic_schema::Entity> {
        records
            .relation()
            .filter(elastic_schema::Column::Id.eq(self.elastic_schema_id))
    }

    pub fn content_blocs(&self, records: &Records) -> ScopedQuery<content_bloc::Entity> {
        records.relation().filter(content_bloc::Column::BlocId.eq(self.id))
    }

    pub fn tag_blocs(&self, records: &Records) -> ScopedQuery<tag_bloc::Entity> {
        records.relation().filter(tag_bloc::Column::BlocId.eq(self.id))
    }

    pub fn xeo_blocs(&self, records: &Records) -> ScopedQuery<xeo_bloc::Entity> {
        records.relation().filter(xeo_bloc::Column::BlocId.eq(self.id))
    }

    pub fn contents(&self, records: &Records) -> ScopedQuery<content::Entity> {
        through(
            records,
            content::Column::Id,
            content_bloc::Entity,
            content_bloc::Column::ContentId,
            content_bloc::Column::BlocId,
            self.id,
        )
    }

    pub fn tags(&self, records: &Records) -> ScopedQuery<tag::Entity> {
        through(
            records,
            tag::Column::Id,
            tag_bloc::Entity,
            tag_bloc::Column::TagId,
            tag_bloc::Column::BlocId,
            self.id,
        )
    }

    pub fn xeos(&self, records: &Records) -> ScopedQuery<xeo::Entity> {
        through(
            records,
            xeo::Column::Id,
            xeo_bloc::Entity,
            xeo_bloc::Column::XeoId,
            xeo_bloc::Column::BlocId,
            self.id,
        )
    }
}

impl content::Model {
    pub fn slug(&self, records: &Records) -> ScopedQuery<slug::Entity> {
        records.relation().filter(slug::Column::Id.eq(self.slug_id))
    }

    pub fn r#type(&self, records: &Records) -> ScopedQuery<r#type::Entity> {
        records.relation().filter(r#type::Column::Id.eq(self.type_id))
    }

    pub fn language(&self, records: &Records) -> ScopedQuery<language::Entity> {
        records
            .relation()
            .filter(language::Column::Id.eq(self.language_id.as_deref()))
    }

    pub fn translation_group(&self, records: &Records) -> ScopedQuery<content_translation_group::Entity> {
        records
            .relation()
            .filter(content_translation_group::Column::Id.eq(self.translation_group_id))
    }

    pub fn content_blocs(&self, records: &Records) -> ScopedQuery<content_bloc::Entity> {
        records.relation().filter(content_bloc::Column::ContentId.eq(self.id))
    }

    pub fn content_tags(&self, records: &Records) -> ScopedQuery<content_tag::Entity> {
        records.relation().filter(content_tag::Column::ContentId.eq(self.id))
    }

    pub fn content_authors(&self, records: &Records) -> ScopedQuery<content_author::Entity> {
        records.relation().filter(content_author::Column::ContentId.eq(self.id))
    }

    /// The blocs of the content, in their order.
    pub fn blocs(&self, records: &Records) -> ScopedQuery<bloc::Entity> {
        ordered_through(
            records,
            bloc::Column::Id,
            content_bloc::Entity,
            content_bloc::Column::BlocId,
            content_bloc::Column::ContentId,
            content_bloc::Column::Order,
            self.id,
        )
    }

    /// The authors of the content, in their order.
    pub fn authors(&self, records: &Records) -> ScopedQuery<author::Entity> {
        ordered_through(
            records,
            author::Column::Id,
            content_author::Entity,
            content_author::Column::AuthorId,
            content_author::Column::ContentId,
            content_author::Column::Order,
            self.id,
        )
    }

    pub fn tags(&self, records: &Records) -> ScopedQuery<tag::Entity> {
        through(
            records,
            tag::Column::Id,
            content_tag::Entity,
            content_tag::Column::TagId,
            content_tag::Column::ContentId,
            self.id,
        )
    }

    /// The other contents of the translation group, none without a group.
    pub fn translations(&self, records: &Records) -> ScopedQuery<content::Entity> {
        let translations = records.query::<content::Entity>();

        match self.translation_group_id {
            Some(translation_group_id) => translations
                .filter(content::Column::TranslationGroupId.eq(translation_group_id))
                .filter(content::Column::Id.ne(self.id)),
            None => translations.none(),
        }
    }
}

impl content_author::Model {
    pub fn author(&self, records: &Records) -> ScopedQuery<author::Entity> {
        records.relation().filter(author::Column::Id.eq(self.author_id))
    }

    pub fn content(&self, records: &Records) -> ScopedQuery<content::Entity> {
        records.relation().filter(content::Column::Id.eq(self.content_id))
    }
}

impl content_bloc::Model {
    pub fn bloc(&self, records: &Records) -> ScopedQuery<bloc::Entity> {
        records.relation().filter(bloc::Column::Id.eq(self.bloc_id))
    }

    pub fn content(&self, records: &Records) -> ScopedQuery<content::Entity> {
        records.relation().filter(content::Column::Id.eq(self.content_id))
    }
}

impl content_tag::Model {
    pub fn content(&self, records: &Records) -> ScopedQuery<content::Entity> {
        records.relation().filter(content::Column::Id.eq(self.content_id))
    }

    pub fn tag(&self, records: &Records) -> ScopedQuery<tag::Entity> {
        records.relation().filter(tag::Column::Id.eq(self.tag_id))
    }
}

impl elastic_schema::Model {
    pub fn type_elastic_schemas(&self, records: &Records) -> ScopedQuery<type_elastic_schema::Entity> {
        records
            .relation()
            .filter(type_elastic_schema::Column::ElasticSchemaId.eq(self.id))
    }

    pub fn regular_schema_schemas(&self, records: &Records) -> ScopedQuery<schema_schema::Entity> {
        records
            .relation()
            .filter(schema_schema::Column::RegularElasticSchemaId.eq(self.id))
    }

    pub fn xeo_schema_schemas(&self, records: &Records) -> ScopedQuery<schema_schema::Entity> {
        records
            .relation()
            .filter(schema_schema::Column::XeoElasticSchemaId.eq(self.id))
    }

    pub fn types(&self, records: &Records) -> ScopedQuery<r#type::Entity> {
        through(
            records,
            r#type::Column::Id,
            type_elastic_schema::Entity,
            type_elastic_schema::Column::TypeId,
            type_elastic_schema::Column::ElasticSchemaId,
            self.id,
        )
    }
}

impl global_xeo::Model {
    pub fn elastic_schema(&self, records: &Records) -> ScopedQuery<elastic_schema::Entity> {
        records
            .relation()
            .filter(elastic_schema::Column::Id.eq(self.elastic_schema_id))
    }

    pub fn host(&self, records: &Records) -> ScopedQuery<host::Entity> {
        records.relation().filter(host::Column::Id.eq(self.host_id))
    }
}

impl host::Model {
    pub fn global_xeos(&self, records: &Records) -> ScopedQuery<global_xeo::Entity> {
        records.relation().filter(global_xeo::Column::HostId.eq(self.id))
    }
}

impl llm_menu::Model {
    pub fn content(&self, records: &Records) -> ScopedQuery<content::Entity> {
        records.relation().filter(content::Column::Id.eq(self.content_id))
    }

    pub fn tag(&self, records: &Records) -> ScopedQuery<tag::Entity> {
        records.relation().filter(tag::Column::Id.eq(self.tag_id))
    }
}

impl menu::Model {
    pub fn host(&self, records: &Records) -> ScopedQuery<host::Entity> {
        records.relation().filter(host::Column::Id.eq(self.host_id))
    }

    pub fn language(&self, records: &Records) -> ScopedQuery<language::Entity> {
        records
            .relation()
            .filter(language::Column::Id.eq(self.language_id.as_str()))
    }
}

impl schema_schema::Model {
    pub fn regular_elastic_schema(&self, records: &Records) -> ScopedQuery<elastic_schema::Entity> {
        records
            .relation()
            .filter(elastic_schema::Column::Id.eq(self.regular_elastic_schema_id))
    }

    pub fn xeo_elastic_schema(&self, records: &Records) -> ScopedQuery<elastic_schema::Entity> {
        records
            .relation()
            .filter(elastic_schema::Column::Id.eq(self.xeo_elastic_schema_id))
    }
}

impl sitemap::Model {
    pub fn slug(&self, records: &Records) -> ScopedQuery<slug::Entity> {
        records.relation().filter(slug::Column::Id.eq(self.slug_id))
    }
}

impl slug::Model {
    pub fn content(&self, records: &Records) -> ScopedQuery<content::Entity> {
        records.relation().filter(content::Column::SlugId.eq(self.id))
    }

    pub fn host(&self, records: &Records) -> ScopedQuery<host::Entity> {
        records.relation().filter(host::Column::Id.eq(self.host_id))
    }

    pub fn sitemap(&self, records: &Records) -> ScopedQuery<sitemap::Entity> {
        records.relation().filter(sitemap::Column::SlugId.eq(self.id))
    }

    pub fn tag(&self, records: &Records) -> ScopedQuery<tag::Entity> {
        records.relation().filter(tag::Column::SlugId.eq(self.id))
    }

    pub fn xeo(&self, records: &Records) -> ScopedQuery<xeo::Entity> {
        records.relation().filter(xeo::Column::SlugId.eq(self.id))
    }
}

impl tag::Model {
    pub fn slug(&self, records: &Records) -> ScopedQuery<slug::Entity> {
        records.relation().filter(slug::Column::Id.eq(self.slug_id))
    }

    pub fn r#type(&self, records: &Records) -> ScopedQuery<r#type::Entity> {
        records.relation().filter(r#type::Column::Id.eq(self.type_id))
    }

    pub fn language(&self, records: &Records) -> ScopedQuery<language::Entity> {
        records
            .relation()
            .filter(language::Column::Id.eq(self.language_id.as_deref()))
    }

    pub fn translation_group(&self, records: &Records) -> ScopedQuery<tag_translation_group::Entity> {
        records
            .relation()
            .filter(tag_translation_group::Column::Id.eq(self.translation_group_id))
    }

    pub fn tag_blocs(&self, records: &Records) -> ScopedQuery<tag_bloc::Entity> {
        records.relation().filter(tag_bloc::Column::TagId.eq(self.id))
    }

    pub fn content_tags(&self, records: &Records) -> ScopedQuery<content_tag::Entity> {
        records.relation().filter(content_tag::Column::TagId.eq(self.id))
    }

    pub fn tag_authors(&self, records: &Records) -> ScopedQuery<tag_author::Entity> {
        records.relation().filter(tag_author::Column::TagId.eq(self.id))
    }

    /// The blocs of the tag, in their order.
    pub fn blocs(&self, records: &Records) -> ScopedQuery<bloc::Entity> {
        ordered_through(
            records,
            bloc::Column::Id,
            tag_bloc::Entity,
            tag_bloc::Column::BlocId,
            tag_bloc::Column::TagId,
            tag_bloc::Column::Order,
            self.id,
        )
    }

    /// The authors of the tag, in their order.
    pub fn authors(&self, records: &Records) -> ScopedQuery<author::Entity> {
        ordered_through(
            records,
            author::Column::Id,
            tag_author::Entity,
            tag_author::Column::AuthorId,
            tag_author::Column::TagId,
            tag_author::Column::Order,
            self.id,
        )
    }

    pub fn contents(&self, records: &Records) -> ScopedQuery<content::Entity> {
        through(
            records,
            content::Column::Id,
            content_tag::Entity,
            content_tag::Column::ContentId,
            content_tag::Column::TagId,
            self.id,
        )
    }

    /// The other tags of the translation group, none without a group.
    pub fn translations(&self, records: &Records) -> ScopedQuery<tag::Entity> {
        let translations = records.query::<tag::Entity>();

        match self.translation_group_id {
            Some(translation_group_id) => translations
                .filter(tag::Column::TranslationGroupId.eq(translation_group_id))
                .filter(tag::Column::Id.ne(self.id)),
            None => translations.none(),
        }
    }
}

impl tag_author::Model {
    pub fn author(&self, records: &Records) -> ScopedQuery<author::Entity> {
        records.relation().filter(author::Column::Id.eq(self.author_id))
    }

    pub fn tag(&self, records: &Records) -> ScopedQuery<tag::Entity> {
        records.relation().filter(tag::Column::Id.eq(self.tag_id))
    }
}

impl tag_bloc::Model {
    pub fn bloc(&self, records: &Records) -> ScopedQuery<bloc::Entity> {
        records.relation().filter(bloc::Column::Id.eq(self.bloc_id))
    }

    pub fn tag(&self, records: &Records) -> ScopedQuery<tag::Entity> {
        records.relation().filter(tag::Column::Id.eq(self.tag_id))
    }
}

impl r#type::Model {
    pub fn type_elastic_schemas(&self, records: &Records) -> ScopedQuery<type_elastic_schema::Entity> {
        records
            .relation()
            .filter(type_elastic_schema::Column::TypeId.eq(self.id))
    }

    pub fn elastic_schemas(&self, records: &Records) -> ScopedQuery<elastic_schema::Entity> {
        through(
            records,
            elastic_schema::Column::Id,
            type_elastic_schema::Entity,
            type_elastic_schema::Column::ElasticSchemaId,
            type_elastic_schema::Column::TypeId,
            self.id,
        )
    }
}

impl type_elastic_schema::Model {
    pub fn elastic_schema(&self, records: &Records) -> ScopedQuery<elastic_schema::Entity> {
        records
            .relation()
            .filter(elastic_schema::Column::Id.eq(self.elastic_schema_id))
    }

    pub fn r#type(&self, records: &Records) -> ScopedQuery<r#type::Entity> {
        records.relation().filter(r#type::Column::Id.eq(self.type_id))
    }
}

impl xeo::Model {
    pub fn slug(&self, records: &Records) -> ScopedQuery<slug::Entity> {
        records.relation().filter(slug::Column::Id.eq(self.slug_id))
    }

    pub fn xeo_blocs(&self, records: &Records) -> ScopedQuery<xeo_bloc::Entity> {
        records.relation().filter(xeo_bloc::Column::XeoId.eq(self.id))
    }

    /// The blocs of the Xeo, in their order.
    pub fn blocs(&self, records: &Records) -> ScopedQuery<bloc::Entity> {
        ordered_through(
            records,
            bloc::Column::Id,
            xeo_bloc::Entity,
            xeo_bloc::Column::BlocId,
            xeo_bloc::Column::XeoId,
            xeo_bloc::Column::Order,
            self.id,
        )
    }
}

impl xeo_bloc::Model {
    pub fn bloc(&self, records: &Records) -> ScopedQuery<bloc::Entity> {
        records.relation().filter(bloc::Column::Id.eq(self.bloc_id))
    }

    pub fn xeo(&self, records: &Records) -> ScopedQuery<xeo::Entity> {
        records.relation().filter(xeo::Column::Id.eq(self.xeo_id))
    }
}
