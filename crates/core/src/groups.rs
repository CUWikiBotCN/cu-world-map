//! Player-facing object groups, loaded from `public/config/object-groups.json`.
//!
//! The JSON file is the single source of truth. The same file is embedded for
//! tests and headless runs; the web app fetches it and passes the text to wasm so
//! editing the deployed file takes effect without rebuilding the wasm binary.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const DEFAULT_GROUP_CONFIG: &str = include_str!("../../../public/config/object-groups.json");
pub const GROUP_CONFIG_VERSION: u32 = 1;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GroupConfig {
    pub version: u32,
    pub groups: Vec<GroupDef>,
    pub rules: Vec<GroupRule>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GroupDef {
    pub id: String,
    pub order: i32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GroupRule {
    pub group: String,
    pub when: RuleWhen,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct RuleWhen {
    pub player: bool,
    pub category: Vec<String>,
    pub components: Vec<String>,
    pub names: Vec<String>,
    pub name_prefixes: Vec<String>,
    pub fallback: bool,
}

impl RuleWhen {
    fn is_empty(&self) -> bool {
        !self.player
            && self.category.is_empty()
            && self.components.is_empty()
            && self.names.is_empty()
            && self.name_prefixes.is_empty()
            && !self.fallback
    }
}

#[derive(Debug, Error)]
pub enum GroupConfigError {
    #[error("object group config is not valid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("object group config: {0}")]
    Invalid(String),
}

/// Facts needed to classify one object. `components` holds component type names.
pub struct ObjectFacts<'a> {
    pub player: bool,
    pub category: &'a str,
    pub base_name: &'a str,
    pub components: &'a [&'a str],
}

#[derive(Clone)]
pub struct GroupRegistry {
    groups: Vec<GroupDef>,
    rules: Vec<GroupRule>,
    fallback: String,
}

impl GroupRegistry {
    pub fn parse(text: &str) -> Result<Self, GroupConfigError> {
        let config: GroupConfig = serde_json::from_str(text)?;
        Self::from_config(config)
    }

    pub fn embedded() -> Self {
        Self::parse(DEFAULT_GROUP_CONFIG).expect("embedded object group config is valid")
    }

    pub fn from_config(config: GroupConfig) -> Result<Self, GroupConfigError> {
        if config.version != GROUP_CONFIG_VERSION {
            return Err(GroupConfigError::Invalid(format!(
                "unsupported version {}; expected {}",
                config.version, GROUP_CONFIG_VERSION
            )));
        }
        if config.groups.is_empty() {
            return Err(GroupConfigError::Invalid(
                "groups must not be empty".to_owned(),
            ));
        }

        let mut ids = BTreeSet::new();
        let mut orders = BTreeSet::new();
        for (index, group) in config.groups.iter().enumerate() {
            if group.id.trim().is_empty() {
                return Err(GroupConfigError::Invalid(format!(
                    "groups[{index}].id is empty"
                )));
            }
            if !ids.insert(group.id.clone()) {
                return Err(GroupConfigError::Invalid(format!(
                    "groups[{index}].id \"{}\" is duplicated",
                    group.id
                )));
            }
            if !orders.insert(group.order) {
                return Err(GroupConfigError::Invalid(format!(
                    "groups[{index}].order {} is duplicated",
                    group.order
                )));
            }
        }

        if config.rules.is_empty() {
            return Err(GroupConfigError::Invalid(
                "rules must not be empty".to_owned(),
            ));
        }

        let mut fallback = None;
        for (index, rule) in config.rules.iter().enumerate() {
            if !ids.contains(&rule.group) {
                return Err(GroupConfigError::Invalid(format!(
                    "rules[{index}].group \"{}\" is not in groups",
                    rule.group
                )));
            }
            if rule.when.is_empty() {
                return Err(GroupConfigError::Invalid(format!(
                    "rules[{index}].when has no condition"
                )));
            }
            if rule.when.fallback {
                if index + 1 != config.rules.len() {
                    return Err(GroupConfigError::Invalid(format!(
                        "rules[{index}] is fallback but not the last rule"
                    )));
                }
                if !rule.when.category.is_empty()
                    || !rule.when.components.is_empty()
                    || !rule.when.names.is_empty()
                    || !rule.when.name_prefixes.is_empty()
                    || rule.when.player
                {
                    return Err(GroupConfigError::Invalid(format!(
                        "rules[{index}] combines fallback with other conditions"
                    )));
                }
                fallback = Some(rule.group.clone());
            }
            for (field, values) in [
                ("category", &rule.when.category),
                ("components", &rule.when.components),
                ("names", &rule.when.names),
                ("namePrefixes", &rule.when.name_prefixes),
            ] {
                if values.iter().any(|value| value.trim().is_empty()) {
                    return Err(GroupConfigError::Invalid(format!(
                        "rules[{index}].when.{field} contains an empty value"
                    )));
                }
            }
        }
        let fallback = fallback.ok_or_else(|| {
            GroupConfigError::Invalid("the last rule must be the fallback rule".to_owned())
        })?;

        Ok(Self {
            groups: config.groups,
            rules: config.rules,
            fallback,
        })
    }

    pub fn groups(&self) -> &[GroupDef] {
        &self.groups
    }

    pub fn classify(&self, facts: &ObjectFacts<'_>) -> &str {
        self.classify_explicit(facts).unwrap_or(&self.fallback)
    }

    /// Return the first explicit rule match, ignoring the fallback rule.
    pub fn classify_explicit(&self, facts: &ObjectFacts<'_>) -> Option<&str> {
        let name = normalize_type_name(facts.base_name);
        for rule in &self.rules {
            if rule.when.fallback {
                break;
            }
            if rule.matches(facts, &name) {
                return Some(&rule.group);
            }
        }
        None
    }

    pub fn fallback_group(&self) -> &str {
        &self.fallback
    }

    pub fn contains_group(&self, id: &str) -> bool {
        self.groups.iter().any(|group| group.id == id)
    }
}

impl GroupRule {
    fn matches(&self, facts: &ObjectFacts<'_>, normalized_name: &str) -> bool {
        let when = &self.when;
        if when.fallback {
            return true;
        }
        if when.player && !facts.player {
            return false;
        }
        if !when.category.is_empty()
            && !when
                .category
                .iter()
                .any(|value| value.eq_ignore_ascii_case(facts.category))
        {
            return false;
        }
        if !when.components.is_empty()
            && !when
                .components
                .iter()
                .any(|wanted| facts.components.iter().any(|actual| actual == wanted))
        {
            return false;
        }
        if !when.names.is_empty()
            && !when
                .names
                .iter()
                .any(|wanted| normalize_type_name(wanted) == normalized_name)
        {
            return false;
        }
        if !when.name_prefixes.is_empty()
            && !when
                .name_prefixes
                .iter()
                .any(|prefix| normalized_name.starts_with(&normalize_type_name(prefix)))
        {
            return false;
        }
        true
    }
}

/// Type keys drop Unity's duplicate suffix, for example `medcrate (1)`.
pub fn normalize_type_name(name: &str) -> String {
    let mut out = name.trim().to_lowercase();
    if out.ends_with(')')
        && let Some(start) = out.rfind(" (")
    {
        let inner = &out[start + 2..out.len() - 1];
        if !inner.is_empty() && inner.chars().all(|ch| ch.is_ascii_digit()) {
            out.truncate(start);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts<'a>(
        player: bool,
        category: &'a str,
        base_name: &'a str,
        components: &'a [&'a str],
    ) -> ObjectFacts<'a> {
        ObjectFacts {
            player,
            category,
            base_name,
            components,
        }
    }

    #[test]
    fn embedded_config_is_valid() {
        let registry = GroupRegistry::parse(DEFAULT_GROUP_CONFIG).expect("config parses");
        assert!(registry.contains_group("players"));
        assert!(registry.contains_group("scenery"));
    }

    #[test]
    fn classifies_priority_cases() {
        let registry = GroupRegistry::embedded();
        assert_eq!(
            registry.classify(&facts(true, "player", "Body", &["Body"])),
            "players"
        );
        assert_eq!(
            registry.classify(&facts(false, "player", "Body", &[])),
            "players"
        );
        assert_eq!(
            registry.classify(&facts(false, "world", "sandvinerope", &["Climbable"])),
            "plants"
        );
        assert_eq!(
            registry.classify(&facts(false, "world", "heatfern", &["Heater"])),
            "plants"
        );
        assert_eq!(
            registry.classify(&facts(false, "world", "pussack", &["PusSackScript"])),
            "dangers"
        );
        assert_eq!(
            registry.classify(&facts(false, "world", "browncap", &["Item"])),
            "items"
        );
        assert_eq!(
            registry.classify(&facts(false, "world", "epda", &["Item", "EPdaScript"])),
            "notes"
        );
        assert_eq!(
            registry.classify(&facts(false, "world", "medcrate (1)", &["Openable"])),
            "containers"
        );
        assert_eq!(
            registry.classify(&facts(false, "terrain", "ChunkBack", &[])),
            "background"
        );
        assert_eq!(
            registry.classify(&facts(false, "world", "somethingnew", &[])),
            "scenery"
        );
    }

    #[test]
    fn normalizes_unity_duplicate_suffix() {
        assert_eq!(normalize_type_name("medcrate (1)"), "medcrate");
        assert_eq!(normalize_type_name("LifePodLight (12)"), "lifepodlight");
        assert_eq!(
            normalize_type_name("brownshroom (Clone)"),
            "brownshroom (clone)"
        );
    }

    #[test]
    fn rejects_unknown_group() {
        let text = r#"{"version":1,"groups":[{"id":"a","order":1}],"rules":[{"group":"b","when":{"fallback":true}}]}"#;
        assert!(GroupRegistry::parse(text).is_err());
    }

    #[test]
    fn rejects_fallback_before_last() {
        let text = r#"{"version":1,"groups":[{"id":"a","order":1}],"rules":[{"group":"a","when":{"fallback":true}},{"group":"a","when":{"names":["x"]}}]}"#;
        assert!(GroupRegistry::parse(text).is_err());
    }

    #[test]
    fn rejects_unknown_fields() {
        let text = r#"{"version":1,"groups":[{"id":"a","order":1}],"rules":[{"group":"a","when":{"fallback":true},"typo":1}]}"#;
        assert!(GroupRegistry::parse(text).is_err());
    }
}
