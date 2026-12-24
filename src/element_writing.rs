//! What is written with a content or a tag: its tags, its translations, and what goes with it when it is deleted.

use blackcube_hazeltree::HazeltreeActiveModel;
use sea_orm::{
    ActiveModelTrait, ActiveValue, ColumnTrait, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter, QuerySelect,
    TransactionTrait,
};

use crate::dcore::DcoreScope;
use crate::error::DcoreError;
use crate::models::{
    bloc, content, content_bloc, content_tag, content_translation_group, slug, tag, tag_bloc, tag_translation_group,
};

/// Why two elements cannot be linked as translations, or unlinked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TranslationError {
    #[error("The translation was not found")]
    NotFound,
    #[error("The two elements have the same language")]
    SameLanguage,
    #[error("The two tags are not at the same level of the tree")]
    DifferentLevels,
    #[error("Each of the two elements already has translations of its own")]
    BothHaveTranslations,
    #[error("There already is a translation in this language")]
    LanguageTaken,
    #[error("The element has no translation")]
    NoTranslation,
    #[error("The two elements are not translations of each other")]
    NotATranslation,
}

impl content::Model {
    /// Gives the content a tag; nothing when it has it already.
    pub async fn attach_tag(&self, scope: &DcoreScope, tag_id: i64) -> Result<(), DcoreError> {
        if self.has_tag(scope, tag_id).await? == false {
            let link = content_tag::ActiveModel {
                content_id: ActiveValue::Set(self.id),
                tag_id: ActiveValue::Set(tag_id),
                ..Default::default()
            };

            link.insert(scope.database()).await?;
            scope.forget_table_updates().await;
        }

        Ok(())
    }

    /// Takes a tag off the content. The tag stays: it is shared.
    pub async fn detach_tag(&self, scope: &DcoreScope, tag_id: i64) -> Result<(), DcoreError> {
        content_tag::Entity::delete_by_id((self.id, tag_id))
            .exec(scope.database())
            .await?;
        scope.forget_table_updates().await;

        Ok(())
    }

    pub async fn has_tag(&self, scope: &DcoreScope, tag_id: i64) -> Result<bool, DcoreError> {
        self.content_tags(&scope.models())
            .filter(content_tag::Column::TagId.eq(tag_id))
            .exists()
            .await
    }

    /// Gives the content the tags of a list, and no other.
    pub async fn sync_tags(&self, scope: &DcoreScope, tag_ids: &[i64]) -> Result<(), DcoreError> {
        let links = self.content_tags(&scope.models()).all().await?;

        for link in links.iter().filter(|link| tag_ids.contains(&link.tag_id) == false) {
            self.detach_tag(scope, link.tag_id).await?;
        }
        for tag_id in tag_ids {
            self.attach_tag(scope, *tag_id).await?;
        }

        Ok(())
    }
}

/// The translations and the deletion of an element: the same for a content and for a tag.
macro_rules! translated_element {
    ($module:ident, $group:ident, $blocs:ident, $owner_column:ident, $has_same_level:literal) => {
        impl $module::Model {
            /// Makes another element a translation of this one: the two share a group, made when neither has one.
            pub async fn link_translation(&self, scope: &DcoreScope, id: i64) -> Result<(), DcoreError> {
                // The two are read again: what the caller holds may be out of date
                let current = find::<$module::Entity>(scope, self.id).await?;
                let translation = find::<$module::Entity>(scope, id).await?;
                let is_taken = async |group_id: Option<i64>, language_id: &Option<String>| match group_id {
                    Some(group_id) => {
                        scope
                            .models()
                            .query::<$module::Entity>()
                            .filter($module::Column::TranslationGroupId.eq(group_id))
                            .filter($module::Column::LanguageId.eq(language_id.as_deref()))
                            .exists()
                            .await
                    }
                    None => Ok(false),
                };

                let refusal = if $has_same_level && current.level != translation.level {
                    Some(TranslationError::DifferentLevels)
                } else if current.language_id == translation.language_id {
                    Some(TranslationError::SameLanguage)
                } else if current.translation_group_id.is_some() && translation.translation_group_id.is_some() {
                    Some(TranslationError::BothHaveTranslations)
                } else if is_taken(current.translation_group_id, &translation.language_id).await?
                    || is_taken(translation.translation_group_id, &current.language_id).await?
                {
                    Some(TranslationError::LanguageTaken)
                } else {
                    None
                };

                match refusal {
                    Some(refusal) => Err(refusal.into()),
                    None => {
                        let transaction = scope.database().begin().await?;
                        let group_id = match current.translation_group_id.or(translation.translation_group_id) {
                            Some(group_id) => group_id,
                            None => {
                                <$group::ActiveModel as Default>::default()
                                    .insert(&transaction)
                                    .await?
                                    .id
                            }
                        };

                        for element in [current, translation] {
                            if element.translation_group_id != Some(group_id) {
                                let mut element = element.into_active_model();

                                element.translation_group_id = ActiveValue::Set(Some(group_id));
                                element.update(&transaction).await?;
                            }
                        }
                        transaction.commit().await?;
                        scope.forget_table_updates().await;

                        Ok(())
                    }
                }
            }

            /// Takes an element out of the translations of this one, this one included. A group left with one element is
            /// deleted.
            pub async fn unlink_translation(&self, scope: &DcoreScope, id: i64) -> Result<(), DcoreError> {
                let current = find::<$module::Entity>(scope, self.id).await?;
                let Some(group_id) = current.translation_group_id else {
                    return Err(TranslationError::NoTranslation.into());
                };
                let translation = find::<$module::Entity>(scope, id).await?;

                match translation.translation_group_id == Some(group_id) {
                    false => Err(TranslationError::NotATranslation.into()),
                    true => {
                        let transaction = scope.database().begin().await?;
                        let mut translation = translation.into_active_model();

                        translation.translation_group_id = ActiveValue::Set(None);
                        translation.update(&transaction).await?;

                        let mut left = $module::Entity::find()
                            .filter($module::Column::TranslationGroupId.eq(group_id))
                            .limit(2)
                            .all(&transaction)
                            .await?;
                        if left.len() < 2 {
                            if let Some(last) = left.pop() {
                                let mut last = last.into_active_model();

                                last.translation_group_id = ActiveValue::Set(None);
                                last.update(&transaction).await?;
                            }
                            $group::Entity::delete_by_id(group_id).exec(&transaction).await?;
                        }
                        transaction.commit().await?;
                        scope.forget_table_updates().await;

                        Ok(())
                    }
                }
            }

            /// Deletes the element with what is under it in the tree, its slug — whose metadata and sitemap go with it —,
            /// the blocs nothing else holds, and its translation group when nothing is left in it. Gives how many
            /// elements were deleted.
            pub async fn delete_with_belongings(self, scope: &DcoreScope) -> Result<u64, DcoreError> {
                let transaction = scope.database().begin().await?;
                let ids: Vec<i64> = $module::Entity::find()
                    .select_only()
                    .column($module::Column::Id)
                    .filter($module::Column::Left.gte(self.left))
                    .filter($module::Column::Right.lte(self.right))
                    .into_tuple()
                    .all(&transaction)
                    .await?;
                let bloc_ids: Vec<i64> = $blocs::Entity::find()
                    .select_only()
                    .column($blocs::Column::BlocId)
                    .filter($blocs::Column::$owner_column.is_in(ids))
                    .into_tuple()
                    .all(&transaction)
                    .await?;
                let (slug_id, group_id) = (self.slug_id, self.translation_group_id);
                let deleted = self.into_active_model().delete_node(&transaction).await?;

                if let Some(slug_id) = slug_id {
                    slug::Entity::delete_by_id(slug_id).exec(&transaction).await?;
                }
                delete_orphan_blocs(&transaction, bloc_ids).await?;
                if let Some(group_id) = group_id {
                    let left = $module::Entity::find()
                        .filter($module::Column::TranslationGroupId.eq(group_id))
                        .count(&transaction)
                        .await?;

                    if left == 0 {
                        $group::Entity::delete_by_id(group_id).exec(&transaction).await?;
                    }
                }
                transaction.commit().await?;
                scope.forget_table_updates().await;

                Ok(deleted)
            }
        }
    };
}

translated_element!(content, content_translation_group, content_bloc, ContentId, false);
translated_element!(tag, tag_translation_group, tag_bloc, TagId, true);

async fn find<E>(scope: &DcoreScope, id: i64) -> Result<E::Model, DcoreError>
where
    E: EntityTrait<PrimaryKey: sea_orm::PrimaryKeyTrait<ValueType = i64>>,
{
    E::find_by_id(id)
        .one(scope.database())
        .await?
        .ok_or_else(|| TranslationError::NotFound.into())
}

/// Deletes the blocs that neither a content nor a tag holds.
async fn delete_orphan_blocs(transaction: &sea_orm::DatabaseTransaction, ids: Vec<i64>) -> Result<(), DcoreError> {
    let held = |query: sea_orm::Select<content_bloc::Entity>| query.select_only().column(content_bloc::Column::BlocId);
    let mut held: Vec<i64> = held(content_bloc::Entity::find())
        .filter(content_bloc::Column::BlocId.is_in(ids.clone()))
        .into_tuple()
        .all(transaction)
        .await?;

    held.extend::<Vec<i64>>(
        tag_bloc::Entity::find()
            .select_only()
            .column(tag_bloc::Column::BlocId)
            .filter(tag_bloc::Column::BlocId.is_in(ids.clone()))
            .into_tuple()
            .all(transaction)
            .await?,
    );
    let orphans = ids
        .into_iter()
        .filter(|id| held.contains(id) == false)
        .collect::<Vec<i64>>();
    bloc::Entity::delete_many()
        .filter(bloc::Column::Id.is_in(orphans))
        .exec(transaction)
        .await?;

    Ok(())
}
