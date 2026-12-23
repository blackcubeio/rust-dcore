//! The free properties of an element or of a bloc: kept in a JSON column, described by a JSON Schema.

use std::collections::HashMap;

use serde_json::{Map, Value};

use crate::element::Element;
use crate::models::{bloc, content, elastic_schema, global_xeo, tag};

/// The schemas of the site, by id.
#[derive(Debug, Default)]
pub struct ElasticSchemas {
    schemas: HashMap<i64, ElasticSchema>,
}

/// A schema and the names of its properties.
#[derive(Debug)]
pub struct ElasticSchema {
    pub record: elastic_schema::Model,
    names: Vec<String>,
}

impl ElasticSchemas {
    pub(crate) fn new(records: Vec<elastic_schema::Model>) -> Self {
        let schemas = records
            .into_iter()
            .map(|record| (record.id, ElasticSchema::new(record)))
            .collect();

        Self { schemas }
    }

    pub fn iter(&self) -> impl Iterator<Item = &ElasticSchema> {
        self.schemas.values()
    }

    pub fn get(&self, id: i64) -> Option<&ElasticSchema> {
        self.schemas.get(&id)
    }

    /// The properties of a record: `schemas.read(&bloc).text("title")`.
    pub fn read(&self, record: &impl ElasticRecord) -> Elastic {
        let schema = record.schema_id().and_then(|id| self.get(id));
        // What is not a JSON object has no property: the PHP keeps an empty one as `[]`
        let values = record
            .extras()
            .and_then(|extras| serde_json::from_str::<Map<String, Value>>(extras).ok())
            .unwrap_or_default();

        Elastic {
            names: schema.map(|schema| schema.names.clone()).unwrap_or_default(),
            has_schema: record.schema_id().is_some(),
            values,
        }
    }
}

impl ElasticSchema {
    fn new(record: elastic_schema::Model) -> Self {
        let names = record
            .schema
            .as_deref()
            .and_then(|schema| serde_json::from_str::<Value>(schema).ok())
            .and_then(|schema| {
                schema["properties"]
                    .as_object()
                    .map(|names| names.keys().cloned().collect())
            })
            .unwrap_or_default();

        Self { record, names }
    }

    /// The names of the properties, as the schema writes them.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// The JSON Schema, `null` when it cannot be read.
    pub fn json(&self) -> Value {
        self.record
            .schema
            .as_deref()
            .and_then(|schema| serde_json::from_str(schema).ok())
            .unwrap_or_default()
    }
}

/// A record that has free properties.
pub trait ElasticRecord {
    /// The JSON the properties are kept in.
    fn extras(&self) -> Option<&str>;

    fn schema_id(&self) -> Option<i64>;
}

macro_rules! elastic_record {
    ($record:ty, $schema_id:expr) => {
        impl ElasticRecord for $record {
            fn extras(&self) -> Option<&str> {
                self.extras.as_deref()
            }

            fn schema_id(&self) -> Option<i64> {
                let schema_id: fn(&Self) -> Option<i64> = $schema_id;

                schema_id(self)
            }
        }
    };
}

elastic_record!(bloc::Model, |bloc| Some(bloc.elastic_schema_id));
elastic_record!(content::Model, |content| content.elastic_schema_id);
elastic_record!(global_xeo::Model, |global_xeo| Some(global_xeo.elastic_schema_id));
elastic_record!(tag::Model, |tag| tag.elastic_schema_id);

impl ElasticRecord for Element {
    fn extras(&self) -> Option<&str> {
        match self {
            Self::Content(content) => content.extras(),
            Self::Tag(tag) => tag.extras(),
        }
    }

    fn schema_id(&self) -> Option<i64> {
        match self {
            Self::Content(content) => content.schema_id(),
            Self::Tag(tag) => tag.schema_id(),
        }
    }
}

/// The free properties of a record. Only the ones of its schema are read, their name in any case.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Elastic {
    names: Vec<String>,
    has_schema: bool,
    values: Map<String, Value>,
}

impl Elastic {
    /// The names of the properties, as the schema writes them.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// The value of a property, `None` for a property without a value and for one the schema does not have.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.name_of(name)
            .and_then(|name| self.values.get(name))
            .filter(|value| value.is_null() == false)
    }

    /// The value of a property as a text, a number and a boolean as PHP writes them: `2.0` is `2`, `true` is `1`. A list
    /// and an object are not a text.
    pub fn text(&self, name: &str) -> Option<String> {
        match self.get(name)? {
            Value::String(text) => Some(text.clone()),
            Value::Number(number) if number.is_f64() => number.as_f64().map(|number| number.to_string()),
            Value::Number(number) => Some(number.to_string()),
            Value::Bool(true) => Some("1".to_owned()),
            Value::Bool(false) => Some(String::new()),
            _ => None,
        }
    }

    /// Sets a property: `false` when the schema does not have it.
    pub fn set(&mut self, name: &str, value: impl Into<Value>) -> bool {
        let name = self.name_of(name).cloned();

        if let Some(name) = &name {
            self.values.insert(name.clone(), value.into());
        }

        name.is_some()
    }

    /// The JSON to keep: the properties of the schema that have a value, in the order of the schema.
    pub fn to_json(&self) -> String {
        let kept: Map<String, Value> = match self.has_schema {
            true => self
                .names
                .iter()
                .filter_map(|name| self.values.get(name).map(|value| (name.clone(), value.clone())))
                .collect(),
            false => self.values.clone(),
        };

        Value::Object(kept).to_string()
    }

    fn name_of(&self, name: &str) -> Option<&String> {
        self.names.iter().find(|known| known.eq_ignore_ascii_case(name))
    }
}
