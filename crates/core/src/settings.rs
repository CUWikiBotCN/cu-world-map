//! Display settings shared by the UI and the renderer.
//!
//! The UI owns one `ViewSettings` value and sends it to wasm on every change.
//! The renderer derives GPU state from it and never keeps a second UI copy.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../src/lib/generated/")]
pub enum LightingMode {
    Game,
    Unlit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../src/lib/generated/")]
pub enum LiquidShading {
    Game,
    Flat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../src/lib/generated/")]
pub enum WallholeMode {
    Viewport,
    Layer,
    Flat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../src/lib/generated/")]
pub enum WwmrMode {
    Native,
    PerPoint,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../src/lib/generated/")]
pub enum InactiveObjects {
    AsGame,
    AsExported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../src/lib/generated/")]
pub enum ObserverMode {
    Auto,
    Show,
    Hide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../src/lib/generated/")]
pub enum ObjectSource {
    All,
    HostSynced,
    Local,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../../src/lib/generated/")]
pub enum Minification {
    Smooth,
    Pixel,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export, export_to = "../../../src/lib/generated/")]
pub struct PostSettings {
    pub enabled: bool,
    pub color_grading: bool,
    pub bloom: bool,
    pub bloom_intensity: f32,
    pub posterize: bool,
    pub posterize_steps: Option<u32>,
    pub brightness: Option<f32>,
}

impl Default for PostSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            color_grading: true,
            bloom: true,
            bloom_intensity: 1.0,
            posterize: true,
            posterize_steps: None,
            brightness: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export, export_to = "../../../src/lib/generated/")]
pub struct LiquidSettings {
    pub enabled: bool,
    pub settle: bool,
    pub shading: LiquidShading,
}

impl Default for LiquidSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            settle: true,
            shading: LiquidShading::Game,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export, export_to = "../../../src/lib/generated/")]
pub struct BackgroundSettings {
    pub follow_export: bool,
    pub color: Option<[u8; 3]>,
}

impl Default for BackgroundSettings {
    fn default() -> Self {
        Self {
            follow_export: true,
            color: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export, export_to = "../../../src/lib/generated/")]
pub struct ViewSettings {
    pub lighting: LightingMode,
    pub ambient_boost: f32,
    pub light_intensity: f32,
    pub post: PostSettings,
    pub liquids: LiquidSettings,
    pub wallhole: WallholeMode,
    pub wwmr: WwmrMode,
    pub inactive_objects: InactiveObjects,
    pub other_players: bool,
    pub object_source: ObjectSource,
    pub host_synced_overlay: bool,
    pub observer: ObserverMode,
    pub terrain: bool,
    pub background_walls: bool,
    pub lights: bool,
    /// Group id -> visible. Missing keys are visible.
    pub groups: BTreeMap<String, bool>,
    /// Normalized `base_name` -> visible. Missing keys are visible.
    pub types: BTreeMap<String, bool>,
    pub background: BackgroundSettings,
    pub minification: Minification,
    pub object_hover: bool,
    pub sync_overlay: bool,
    pub show_player_names: bool,
}

impl Default for ViewSettings {
    fn default() -> Self {
        Self {
            lighting: LightingMode::Game,
            ambient_boost: 0.0,
            light_intensity: 1.0,
            post: PostSettings::default(),
            liquids: LiquidSettings::default(),
            wallhole: WallholeMode::Viewport,
            wwmr: WwmrMode::Native,
            inactive_objects: InactiveObjects::AsGame,
            other_players: true,
            object_source: ObjectSource::All,
            host_synced_overlay: false,
            observer: ObserverMode::Auto,
            terrain: true,
            background_walls: true,
            lights: true,
            groups: BTreeMap::new(),
            types: BTreeMap::new(),
            background: BackgroundSettings::default(),
            minification: Minification::Smooth,
            object_hover: false,
            sync_overlay: false,
            show_player_names: true,
        }
    }
}

impl ViewSettings {
    /// Clamp values that came from localStorage or a hand-written config.
    pub fn normalize(&mut self) {
        self.ambient_boost = self.ambient_boost.clamp(0.0, 1.0);
        self.light_intensity = self.light_intensity.clamp(0.0, 2.0);
        self.post.bloom_intensity = self.post.bloom_intensity.clamp(0.0, 2.0);
        if let Some(brightness) = &mut self.post.brightness {
            *brightness = brightness.clamp(0.0, 1.0);
        }
        if let Some(steps) = &mut self.post.posterize_steps {
            *steps = (*steps).clamp(2, 1024);
        }
        if let Some(color) = &mut self.background.color {
            // Keep the type stable; no clamping needed for u8.
            let _ = color;
        }
    }

    pub fn group_visible(&self, group: &str) -> bool {
        self.groups.get(group).copied().unwrap_or(true)
    }

    pub fn type_visible(&self, type_key: &str) -> bool {
        self.types.get(type_key).copied().unwrap_or(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_design() {
        let settings = ViewSettings::default();
        assert_eq!(settings.lighting, LightingMode::Game);
        assert!(!settings.post.bloom_intensity.is_nan());
        assert_eq!(settings.post.posterize_steps, None);
        assert!(settings.show_player_names);
        assert_eq!(settings.object_source, ObjectSource::All);
        assert!(!settings.host_synced_overlay);
        assert!(settings.group_visible("anything"));
        assert!(settings.type_visible("anything"));
    }

    #[test]
    fn normalize_clamps_values() {
        let mut settings = ViewSettings {
            ambient_boost: 5.0,
            light_intensity: -1.0,
            post: PostSettings {
                bloom_intensity: 9.0,
                brightness: Some(3.0),
                posterize_steps: Some(1),
                ..Default::default()
            },
            ..Default::default()
        };
        settings.normalize();
        assert_eq!(settings.ambient_boost, 1.0);
        assert_eq!(settings.light_intensity, 0.0);
        assert_eq!(settings.post.bloom_intensity, 2.0);
        assert_eq!(settings.post.brightness, Some(1.0));
        assert_eq!(settings.post.posterize_steps, Some(2));
    }

    #[test]
    fn defaults_match_shared_fixture() {
        let fixture: ViewSettings =
            serde_json::from_str(include_str!("../../../fixtures/view-settings.default.json"))
                .expect("settings fixture parses");
        assert_eq!(fixture, ViewSettings::default());
    }

    #[test]
    fn serializes_to_camel_case() {
        let json = serde_json::to_value(ViewSettings::default()).expect("settings serialize");
        assert_eq!(json["ambientBoost"], 0.0);
        assert_eq!(json["post"]["posterizeSteps"], serde_json::Value::Null);
        assert_eq!(json["showPlayerNames"], true);
        assert_eq!(json["objectSource"], "all");
        assert_eq!(json["hostSyncedOverlay"], false);
    }
}
