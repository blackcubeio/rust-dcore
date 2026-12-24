use sea_orm::ColumnTrait;
use serde_json::Value;

use crate::dcore::DcoreScope;
use crate::element::Element;
use crate::error::DcoreError;
use crate::link::Link;
use crate::models::slug;

/// The same page in a language.
#[derive(Debug, Clone, PartialEq)]
pub struct Alternate {
    pub language_id: String,
    pub link: Link,
}

/// The metadata of a page.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Xeo {
    pub language_id: Option<String>,
    /// The page in each of its languages, its own first.
    pub alternates: Vec<Alternate>,
    pub canonical: Option<Link>,
    pub title: Option<String>,
    pub description: Option<String>,
    /// The file of the image, as it is stored.
    pub image: Option<String>,
    pub noindex: Option<bool>,
    pub nofollow: Option<bool>,
    pub keywords: Option<String>,
    /// The type of the Open Graph object, `None` when the page has none.
    pub og_type: Option<String>,
    /// The type of the Twitter card, `None` when the page has none.
    pub twitter_card: Option<String>,
    /// The structured data, given by `json_ld()`.
    pub json_ld: Vec<Value>,
}

impl Xeo {
    /// The metadata of an element without an address: its language.
    pub fn of_element(element: &Element) -> Self {
        Self {
            language_id: element.language_id().map(str::to_owned),
            ..Self::default()
        }
    }
}

impl DcoreScope {
    /// The metadata of the page of a slug, `None` when a visitor cannot see the slug.
    pub async fn xeo(&self, slug_id: i64) -> Result<Option<Xeo>, DcoreError> {
        let records = self.entities();
        let slug = records
            .query::<slug::Entity>()
            .filter(slug::Column::Id.eq(slug_id))
            .one()
            .await?;

        Ok(match slug {
            Some(slug) => Some(self.xeo_of(&slug).await?),
            None => None,
        })
    }

    async fn xeo_of(&self, slug: &slug::Model) -> Result<Xeo, DcoreError> {
        let records = self.entities();
        let mut xeo = Xeo::default();

        if let Some(record) = slug.xeo(&records).one().await? {
            xeo = Xeo {
                title: record.title,
                description: record.description,
                image: record.image,
                noindex: Some(record.noindex.unwrap_or_default()),
                nofollow: Some(record.nofollow.unwrap_or_default()),
                keywords: record.keywords,
                og_type: record
                    .og
                    .unwrap_or_default()
                    .then(|| record.og_type.unwrap_or_else(|| "website".to_owned())),
                twitter_card: record
                    .twitter
                    .unwrap_or_default()
                    .then(|| record.twitter_card.unwrap_or_else(|| "summary".to_owned())),
                ..xeo
            };
            if let Some(canonical_id) = record.canonical_slug_id {
                let canonical = records
                    .query::<slug::Entity>()
                    .filter(slug::Column::Id.eq(canonical_id))
                    .one()
                    .await?;

                xeo.canonical = match canonical {
                    Some(canonical) => Some(canonical.link(&records).await?),
                    None => None,
                };
            }
        }

        // As in the PHP, a tag has neither language nor alternates here
        if let Some(element @ Element::Content(_)) = slug.element(&records).await?
            && let Some(language_id) = element.language_id()
        {
            xeo.language_id = Some(language_id.to_owned());
            xeo.alternates.push(Alternate {
                language_id: language_id.to_owned(),
                link: slug.link(&records).await?,
            });

            let translations = element.translations(&records).await?;
            let slug_ids = translations.iter().filter_map(Element::slug_id).collect::<Vec<i64>>();
            let slugs = records
                .query::<slug::Entity>()
                .filter(slug::Column::Id.is_in(slug_ids))
                .all()
                .await?;

            for translation in &translations {
                let slug = slugs.iter().find(|slug| Some(slug.id) == translation.slug_id());

                if let (Some(language_id), Some(slug)) = (translation.language_id(), slug) {
                    xeo.alternates.push(Alternate {
                        language_id: language_id.to_owned(),
                        link: slug.link(&records).await?,
                    });
                }
            }
        }

        Ok(xeo)
    }
}
