//! Settings a plugin describes, an external one in its `plugin.json`, so the app
//! can show a form for them and check what is entered.

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::color;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Field {
    /// Its name in the settings the plugin gets.
    pub key: String,
    pub label: String,
    #[serde(flatten)]
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Kind {
    Text,
    /// True or false.
    Switch,
    /// Such as `#ff8800`.
    Color,
    Number {
        min: f64,
        max: f64,
        #[serde(default = "one")]
        step: f64,
        #[serde(default)]
        unit: String,
    },
    Choice {
        choices: Vec<Choice>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub value: String,
    pub label: String,
}

fn one() -> f64 {
    1.0
}

impl Field {
    pub fn color(key: &str, label: &str) -> Self {
        Self::new(key, label, Kind::Color)
    }

    pub fn switch(key: &str, label: &str) -> Self {
        Self::new(key, label, Kind::Switch)
    }

    /// `range` is the lowest and highest value, and the step between two.
    pub fn number(key: &str, label: &str, range: [f64; 3], unit: &str) -> Self {
        let [min, max, step] = range;
        let unit = unit.into();
        let kind = Kind::Number {
            min,
            max,
            step,
            unit,
        };
        Self::new(key, label, kind)
    }

    fn new(key: &str, label: &str, kind: Kind) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            kind,
        }
    }

    pub fn check(&self, settings: &Value) -> Result<()> {
        let (value, label) = (&settings[&self.key], &self.label);
        let text = value.as_str();
        match &self.kind {
            Kind::Text => ensure!(text.is_some(), "\"{label}\" must be text"),
            Kind::Switch => ensure!(value.is_boolean(), "\"{label}\" must be true or false"),
            Kind::Color => ensure!(
                text.and_then(color::parse_hex).is_some(),
                "\"{label}\" must be a colour such as #ff8800"
            ),
            Kind::Number { min, max, .. } => ensure!(
                value.as_f64().is_some_and(|n| (*min..=*max).contains(&n)),
                "\"{label}\" must be {min} to {max}"
            ),
            Kind::Choice { choices } => {
                let values: Vec<&str> = choices.iter().map(|c| c.value.as_str()).collect();
                ensure!(
                    text.is_some_and(|text| values.contains(&text)),
                    "\"{label}\" must be one of {}",
                    values.join(", ")
                );
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn checks_every_kind_of_setting() {
        let check = |field: Value, value: Value| {
            let mut field = field;
            (field["key"], field["label"]) = (json!("x"), json!("X"));
            let field: Field = serde_json::from_value(field).unwrap();
            field.check(&json!({ "x": value })).is_ok()
        };
        let number = json!({ "type": "number", "min": 0, "max": 10 });
        let choice = json!({ "type": "choice", "choices": [{ "value": "a", "label": "A" }] });
        for (field, right, wrong) in [
            (json!({ "type": "text" }), json!("hi"), json!(1)),
            (json!({ "type": "switch" }), json!(true), json!("true")),
            (json!({ "type": "color" }), json!("#ff8800"), json!("red")),
            (number, json!(2.5), json!(11)),
            (choice, json!("a"), json!("b")),
        ] {
            assert!(check(field.clone(), right), "{field}");
            assert!(!check(field.clone(), wrong), "{field}");
            assert!(!check(field, Value::Null), "missing");
        }
    }
}
