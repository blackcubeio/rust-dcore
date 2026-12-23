use serde_json::Value;

/// The state of the preview of a visitor, as the administration writes it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PreviewData {
    pub active: Option<Value>,
    pub simulate_date: Option<String>,
}

/// What the visibility reads of the preview.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Preview {
    is_active: bool,
    simulate_date: Option<String>,
}

impl Preview {
    /// The preview is on for any `active` but `false`, `null` and none.
    pub fn new(data: Option<&PreviewData>) -> Self {
        let is_active = data
            .and_then(|data| data.active.as_ref())
            .is_some_and(|active| active.is_null() == false && *active != Value::Bool(false));

        Self {
            is_active,
            simulate_date: data.and_then(|data| data.simulate_date.clone()),
        }
    }

    pub fn is_active(&self) -> bool {
        self.is_active
    }

    /// The date the visitor looks at the site on, `Y-m-d` or `Y-m-d H:i:s`.
    pub fn simulate_date(&self) -> Option<&str> {
        match self.is_active {
            true => self.simulate_date.as_deref(),
            false => None,
        }
    }
}
