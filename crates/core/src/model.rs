use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `manifest.json`. Unknown fields are ignored so a newer exporter still opens.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Manifest {
    pub format: String,
    pub schema_version: u32,
    #[serde(default)]
    pub exporter: Exporter,
    #[serde(default)]
    pub game: GameInfo,
    #[serde(default)]
    pub plugins: Vec<Value>,
    #[serde(default)]
    pub config: Value,
    #[serde(default)]
    pub created_utc: Option<String>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub stats: Value,
    #[serde(default)]
    pub placements_complete: Option<bool>,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub files: Vec<ManifestFile>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Exporter {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct GameInfo {
    #[serde(default)]
    pub product: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub unity: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ManifestFile {
    pub path: String,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub count: Option<u64>,
}

/// References keep the exact namespace and key used by the game.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct NameRef {
    pub ns: Option<String>,
    pub key: Option<String>,
    pub id: Option<String>,
    pub text: Option<String>,
    #[serde(rename = "mod")]
    pub mod_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct NameEntry {
    pub text: String,
    #[serde(default)]
    pub missing: bool,
    pub from: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ExportNames {
    pub language: Option<String>,
    pub language_name: Option<String>,
    pub language_version: Option<String>,
    #[serde(default)]
    pub entries: BTreeMap<String, BTreeMap<String, NameEntry>>,
    #[serde(default)]
    pub fluids: BTreeMap<String, NameRef>,
}

/// `world.json`, including the fields needed by the renderer later.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct World {
    pub names: Option<ExportNames>,
    pub layer: Layer,
    pub size: WorldSize,
    #[serde(default)]
    pub run: Value,
    #[serde(default)]
    pub modifiers: Value,
    #[serde(default)]
    pub environment: Value,
    #[serde(default)]
    pub time: Value,
    #[serde(default)]
    pub player: Option<Value>,
    #[serde(default)]
    pub chip: Option<Value>,
    #[serde(default)]
    pub camera: Option<CameraState>,
    #[serde(default)]
    pub sorting_layers: Vec<SortingLayer>,
    #[serde(default)]
    pub world_tilemap: Value,
    #[serde(default)]
    pub fluid_ids: Value,
    #[serde(default)]
    pub liquid_registry: Value,
    #[serde(default)]
    pub fields: Value,
    #[serde(default)]
    pub render: Option<RenderState>,
    pub multiplayer: Option<Multiplayer>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Multiplayer {
    pub version: Option<String>,
    pub role: Option<String>,
    pub anonymized: Option<bool>,
    #[serde(default)]
    pub players: Vec<MultiplayerPlayer>,
    pub inactive_by_counts: Option<BTreeMap<String, u32>>,
    pub net_synced_objects: Option<u32>,
    #[serde(default)]
    pub lookups_missing: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct MultiplayerPlayer {
    pub index: Option<u32>,
    pub name: Option<String>,
    pub local: Option<bool>,
    pub host: Option<bool>,
    pub char_type: Option<i32>,
    pub position: Option<[f64; 2]>,
    pub alive: Option<bool>,
    #[serde(alias = "position_frozen")]
    pub body_frozen: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Layer {
    pub title_ref: Option<NameRef>,
    pub index: i32,
    #[serde(default)]
    pub title: String,
    #[serde(rename = "override", default)]
    pub override_kind: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WorldSize {
    pub width: u32,
    pub height: u32,
    pub chunk_width: u32,
    pub chunk_height: u32,
    pub chunk_size: u32,
    pub half_width: f32,
    pub half_height: f32,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct CameraState {
    #[serde(default)]
    pub position: [f32; 3],
    #[serde(default)]
    pub orthographic_size: f32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SortingLayer {
    pub id: i64,
    pub name: String,
    pub value: i64,
}

/// The `render` section of `world.json` (exporter 0.2.0 and later).
/// Parts are null when the exporter could not read them.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct RenderState {
    #[serde(default)]
    pub falloff_lookup: Option<String>,
    #[serde(default)]
    pub post_processing: Option<Value>,
    #[serde(default)]
    pub view: Option<Value>,
    #[serde(default)]
    pub screen_passes: Option<Value>,
    #[serde(default)]
    pub extra_sprites: Option<Value>,
}
