//! Versioned, portable game entity templates and typed component fields.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub const VERSION: u32 = 1;
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definitions {
    pub version: u32,
    pub templates: Vec<Template>,
    pub components: BTreeMap<String, ComponentDefinition>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Template {
    pub id: String,
    pub label: String,
    /// Game-specific preview hint. It does not change the authored entity kind.
    pub preview: String,
    pub components: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentDefinition {
    #[serde(rename = "type")]
    pub type_path: String,
    #[serde(default)]
    pub fields: BTreeMap<String, FieldDefinition>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldDefinition {
    #[serde(rename = "type")]
    pub field_type: String,
    pub label: String,
    #[serde(
        default,
        deserialize_with = "present_default",
        skip_serializing_if = "Option::is_none"
    )]
    pub default: Option<Value>,
}
fn present_default<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Value>, D::Error> {
    Value::deserialize(deserializer).map(Some)
}
fn identifier(s: &str) -> bool {
    s.chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}
const TYPES: &[&str] = &[
    "string", "f32", "i32", "u32", "bool", "vec2", "vec3", "strings", "ref", "refs",
];
impl Definitions {
    pub fn from_json(text: &str) -> Result<Self, String> {
        let defs: Self =
            serde_json::from_str(text).map_err(|e| format!("invalid entity definitions: {e}"))?;
        defs.validate()?;
        Ok(defs)
    }
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::from_json(&text).map_err(|e| format!("{}: {e}", path.display()))
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.version != VERSION {
            return Err(format!(
                "unsupported entity definitions version {}",
                self.version
            ));
        }
        for (name, component) in &self.components {
            if !identifier(name) {
                return Err(format!("invalid component name `{name}`"));
            }
            if component.type_path.split("::").count() < 2
                || !component.type_path.split("::").all(identifier)
            {
                return Err(format!("component `{name}` requires a full Rust type path"));
            }
            for (field, def) in &component.fields {
                if !identifier(field) {
                    return Err(format!("invalid field name `{name}.{field}`"));
                }
                if def.label.trim().is_empty() {
                    return Err(format!("field `{name}.{field}` has an empty label"));
                }
                if !TYPES.contains(&def.field_type.as_str()) {
                    return Err(format!(
                        "field `{name}.{field}` has unsupported type `{}`",
                        def.field_type
                    ));
                }
                if let Some(default) = &def.default {
                    crate::export::value(&def.field_type, default)
                        .map_err(|e| format!("field `{name}.{field}` default: {e}"))?;
                }
            }
        }
        let mut ids = BTreeSet::new();
        for template in &self.templates {
            if !identifier(&template.id) || !ids.insert(&template.id) {
                return Err(format!(
                    "invalid or duplicate template id `{}`",
                    template.id
                ));
            }
            if template.label.trim().is_empty() || template.preview.trim().is_empty() {
                return Err(format!(
                    "template `{}` requires a label and preview",
                    template.id
                ));
            }
            let mut seen = BTreeSet::new();
            for name in &template.components {
                if !seen.insert(name) {
                    return Err(format!(
                        "template `{}` repeats component `{name}`",
                        template.id
                    ));
                }
                if !self.components.contains_key(name) {
                    return Err(format!(
                        "template `{}` references unknown component `{name}`",
                        template.id
                    ));
                }
            }
        }
        Ok(())
    }
    /// Construct component payloads from a template's declared defaults.
    pub fn template_components(&self, id: &str) -> Result<BTreeMap<String, Value>, String> {
        self.validate()?;
        let template = self
            .templates
            .iter()
            .find(|t| t.id == id)
            .ok_or_else(|| format!("unknown entity template `{id}`"))?;
        Ok(template
            .components
            .iter()
            .map(|name| {
                let fields: Map<String, Value> = self.components[name]
                    .fields
                    .iter()
                    .filter_map(|(name, def)| {
                        def.default.as_ref().map(|v| (name.clone(), v.clone()))
                    })
                    .collect();
                (name.clone(), Value::Object(fields))
            })
            .collect())
    }
    pub fn validate_components(&self, components: &BTreeMap<String, Value>) -> Result<(), String> {
        self.validate()?;
        for (name, value) in components {
            let def = self
                .components
                .get(name)
                .ok_or_else(|| format!("unknown component `{name}`"))?;
            let empty = Map::new();
            let fields = match value {
                Value::Object(m) => m,
                Value::Null | Value::Bool(true) => &empty,
                _ => return Err(format!("component `{name}` must be an object")),
            };
            for (field, value) in fields {
                let field_def = def
                    .fields
                    .get(field)
                    .ok_or_else(|| format!("unknown field `{name}.{field}`"))?;
                crate::export::value(&field_def.field_type, value)
                    .map_err(|e| format!("`{name}.{field}`: {e}"))?;
            }
        }
        Ok(())
    }
    pub fn vocabulary(&self) -> Result<crate::export::Vocabulary, String> {
        self.validate()?;
        Ok(crate::export::Vocabulary {
            header: vec![],
            components: self
                .components
                .iter()
                .map(|(name, c)| {
                    (
                        name.clone(),
                        crate::export::ComponentDef {
                            type_path: c.type_path.clone(),
                            fields: c
                                .fields
                                .iter()
                                .map(|(name, f)| (name.clone(), f.field_type.clone()))
                                .collect(),
                        },
                    )
                })
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const EXAMPLE: &str = r#"{ "version":1, "templates":[{"id":"patrol_guard","label":"Patrol guard","preview":"npc","components":["GuardSpawn"]}], "components":{"GuardSpawn":{"type":"my_game::GuardSpawn","fields":{"team":{"type":"string","label":"Team","default":"Mill guards"},"alert_radius":{"type":"f32","label":"Alert radius (m)","default":8},"respawns":{"type":"bool","label":"Respawns","default":false}}}} }"#;
    #[test]
    fn parses_fixture_and_builds_typed_defaults() {
        let defs = Definitions::from_json(EXAMPLE).unwrap();
        let components = defs.template_components("patrol_guard").unwrap();
        assert_eq!(components["GuardSpawn"]["team"], "Mill guards");
        assert_eq!(components["GuardSpawn"]["alert_radius"], 8);
        defs.validate_components(&components).unwrap();
        assert_eq!(
            defs.vocabulary().unwrap().components["GuardSpawn"].fields["respawns"],
            "bool"
        );
        assert_eq!(
            Definitions::from_json(&serde_json::to_string(&defs).unwrap()).unwrap(),
            defs
        );
    }
    #[test]
    fn rejects_bad_schema_and_values() {
        for text in [
            EXAMPLE.replace("\"version\":1", "\"version\":2"),
            EXAMPLE.replace("\"default\":8", "\"default\":\"bad\""),
            EXAMPLE.replace("\"default\":8", "\"default\":null"),
            EXAMPLE.replace("\"GuardSpawn\"]", "\"Missing\"]"),
            EXAMPLE.replace("\"f32\"", "\"f64\""),
        ] {
            assert!(Definitions::from_json(&text).is_err(), "{text}");
        }
        let defs = Definitions::from_json(EXAMPLE).unwrap();
        let mut c = defs.template_components("patrol_guard").unwrap();
        c.get_mut("GuardSpawn").unwrap()["respawns"] = Value::String("yes".into());
        assert!(defs.validate_components(&c).is_err());
    }
}
