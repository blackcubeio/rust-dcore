use serde_json::{Map, Value};

/// What the href of an element starts with: the host is given on demand.
const BASE_HREF: &str = "//{host}";

/// A link to an element: a href, relations and attributes. Each method gives another link.
///
/// The href keeps its `{host}`: `href()` gives it without, `with_template("host", "www.example.com")` puts the host in its
/// place.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Link {
    href: String,
    rels: Vec<String>,
    attributes: Map<String, Value>,
}

impl Link {
    pub fn new(href: impl Into<String>) -> Self {
        Self {
            href: href.into(),
            ..Self::default()
        }
    }

    /// A link to a path of the site, on a host to give.
    pub fn to_path(path: &str) -> Self {
        Self::new(format!("{BASE_HREF}/{}", path.trim_start_matches('/')))
    }

    pub fn href(&self) -> String {
        self.href.replace(BASE_HREF, "")
    }

    pub fn rels(&self) -> &[String] {
        &self.rels
    }

    pub fn attributes(&self) -> &Map<String, Value> {
        &self.attributes
    }

    /// Whether the href still has a token to give a value to.
    pub fn is_templated(&self) -> bool {
        self.href.contains(['{', '}'])
    }

    pub fn with_href(mut self, href: impl Into<String>) -> Self {
        self.href = href.into();

        self
    }

    /// The link with a value in the place of a token of its href: `{host}` for the template `host`.
    pub fn with_template(mut self, template: &str, value: &str) -> Self {
        self.href = self.href.replace(&format!("{{{template}}}"), value);

        self
    }

    pub fn with_rel(mut self, rel: &str) -> Self {
        if self.rels.iter().any(|known| known == rel) == false {
            self.rels.push(rel.to_owned());
        }

        self
    }

    pub fn without_rel(mut self, rel: &str) -> Self {
        self.rels.retain(|known| known != rel);

        self
    }

    pub fn with_attribute(mut self, attribute: &str, value: impl Into<Value>) -> Self {
        self.attributes.insert(attribute.to_owned(), value.into());

        self
    }

    pub fn without_attribute(mut self, attribute: &str) -> Self {
        self.attributes.shift_remove(attribute);

        self
    }
}
