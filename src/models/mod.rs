//! The 25 tables of the CMS, one module each: `content::Entity`, `content::Model`, `content::ActiveModel`,
//! `content::Column`, as sea-orm names them.

pub mod author;
pub mod bloc;
pub mod content;
pub mod content_author;
pub mod content_bloc;
pub mod content_tag;
pub mod content_translation_group;
pub mod elastic_schema;
pub mod global_xeo;
pub mod host;
pub mod language;
pub mod llm_menu;
pub mod menu;
pub mod parameter;
pub mod schema_schema;
pub mod sitemap;
pub mod slug;
pub mod tag;
pub mod tag_author;
pub mod tag_bloc;
pub mod tag_translation_group;
pub mod r#type;
pub mod type_elastic_schema;
pub mod xeo;
pub mod xeo_bloc;
