use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Deserialize)]
pub struct Sorting {
    #[serde(default)]
    pub layer_value: Option<i64>,
    #[serde(default)]
    pub order: Option<i64>,
    #[serde(default)]
    pub layer_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct PaletteFile {
    #[serde(default)]
    pub tiles: Vec<PaletteTile>,
    #[serde(default)]
    pub tile_assets: BTreeMap<String, TileAsset>,
}

#[derive(Debug, Deserialize)]
pub struct PaletteTile {
    #[serde(default)]
    pub asset: Option<String>,
    #[serde(default)]
    pub block_info: Value,
}

#[derive(Debug, Deserialize)]
pub struct TileAsset {
    #[serde(default)]
    pub sprite: Option<String>,
    #[serde(default)]
    pub color: Option<[f32; 4]>,
}

#[derive(Debug, Deserialize)]
pub struct ChunksFile {
    #[serde(default)]
    pub chunk_width: u32,
    #[serde(default)]
    pub chunk_height: u32,
    #[serde(default)]
    pub chunks: Vec<ChunkRecord>,
}

#[derive(Debug, Deserialize)]
pub struct ChunkRecord {
    pub cx: i32,
    pub cy: i32,
    #[serde(default)]
    pub background: Option<Background>,
}

#[derive(Debug, Deserialize)]
pub struct Background {
    #[serde(default)]
    pub object: Option<i64>,
    #[serde(default)]
    pub sprite: Option<String>,
    #[serde(default)]
    pub material: Option<String>,
    #[serde(default)]
    pub color: Option<[f32; 4]>,
    #[serde(default)]
    pub sorting: Option<Sorting>,
    #[serde(default)]
    pub draw_mode: Option<String>,
    #[serde(default)]
    pub size: Option<[f32; 2]>,
    #[serde(default)]
    pub position: Option<[f32; 3]>,
}

#[derive(Debug, Deserialize)]
pub struct LiquidsFile {
    #[serde(default)]
    pub liquids: Vec<Liquid>,
    #[serde(default = "default_surface_rule")]
    pub surface_rule: SurfaceRule,
}

#[derive(Debug, Deserialize)]
pub struct Liquid {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub swatch: Option<String>,
    #[serde(default)]
    pub material: Option<String>,
    #[serde(default)]
    pub start_color: Option<[f32; 4]>,
    #[serde(default)]
    pub sorting: Option<Sorting>,
}

#[derive(Debug, Deserialize)]
pub struct SurfaceRule {
    #[serde(default = "default_cell_size")]
    pub cell_size: f32,
    #[serde(default = "default_surface_height")]
    pub surface_height: f32,
    #[serde(default = "default_surface_offset")]
    pub surface_offset_y: f32,
}

fn default_surface_rule() -> SurfaceRule {
    SurfaceRule {
        cell_size: default_cell_size(),
        surface_height: default_surface_height(),
        surface_offset_y: default_surface_offset(),
    }
}

fn default_cell_size() -> f32 {
    1.25
}

fn default_surface_height() -> f32 {
    0.625
}

fn default_surface_offset() -> f32 {
    -0.3125
}

#[derive(Debug, Deserialize)]
pub struct TextureInfo {
    #[serde(default)]
    pub png: Option<String>,
    #[serde(default = "default_true")]
    pub srgb: bool,
}

#[derive(Debug, Deserialize)]
pub struct SpriteInfo {
    #[serde(default)]
    pub png: Option<String>,
    #[serde(default)]
    pub rect: [f32; 4],
    #[serde(default)]
    pub texture_rect: Option<[f32; 4]>,
    #[serde(default)]
    pub texture_rect_offset: Option<[f32; 2]>,
    #[serde(default)]
    pub pivot: [f32; 2],
    #[serde(default)]
    pub pixels_per_unit: f32,
    #[serde(default)]
    pub png_rect: Option<[f32; 4]>,
}

#[derive(Debug, Deserialize)]
pub struct ObjectRecord {
    pub name_ref: Option<crate::NameRef>,
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub parent: Option<i64>,
    #[serde(default)]
    pub base_name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub active_self: Option<bool>,
    #[serde(default)]
    pub active_in_hierarchy: bool,
    #[serde(default)]
    pub player: Option<PlayerRef>,
    #[serde(default)]
    pub inactive_by: Option<String>,
    #[serde(default)]
    pub net_synced: bool,
    #[serde(default)]
    pub position: [f32; 3],
    #[serde(default)]
    pub euler_z: f32,
    #[serde(default = "one_scale")]
    pub lossy_scale: [f32; 3],
    #[serde(default)]
    pub components: Vec<Component>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct PlayerRef {
    #[serde(default)]
    pub index: i64,
    #[serde(default)]
    pub local: bool,
}

fn one_scale() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

#[derive(Debug, Deserialize)]
pub struct Component {
    #[serde(rename = "type")]
    pub type_name: String,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(rename = "$error", default)]
    pub error: Option<String>,
    #[serde(default)]
    pub sprite: Option<String>,
    #[serde(default)]
    pub material: Option<String>,
    #[serde(default)]
    pub color: Option<[f32; 4]>,
    #[serde(default)]
    pub flip_x: bool,
    #[serde(default)]
    pub flip_y: bool,
    #[serde(default)]
    pub draw_mode: Option<String>,
    #[serde(default)]
    pub size: Option<[f32; 2]>,
    #[serde(default)]
    pub sorting: Option<Sorting>,
    #[serde(default)]
    pub use_world_space: Option<bool>,
    #[serde(default)]
    pub positions: Option<Vec<[f32; 3]>>,
    #[serde(default)]
    pub start_width: Option<f32>,
    #[serde(default)]
    pub end_width: Option<f32>,
    #[serde(default)]
    pub start_color: Option<Value>,
    #[serde(default)]
    pub end_color: Option<Value>,
    #[serde(default)]
    pub texture_mode: Option<String>,
    #[serde(default)]
    pub main_texture: Option<String>,
    #[serde(default)]
    pub light_type: Option<String>,
    #[serde(default)]
    pub cookie_sprite: Option<String>,
    #[serde(default)]
    pub intensity: Option<f32>,
    #[serde(default)]
    pub inner_radius: Option<f32>,
    #[serde(default)]
    pub outer_radius: Option<f32>,
    #[serde(default)]
    pub inner_angle: Option<f32>,
    #[serde(default)]
    pub outer_angle: Option<f32>,
    #[serde(default)]
    pub falloff_intensity: Option<f32>,
    #[serde(default)]
    pub volume_enabled: bool,
    #[serde(default)]
    pub sorting_layers: Option<Vec<i64>>,
    #[serde(default)]
    pub volume_intensity: Option<f32>,
    #[serde(default)]
    pub derived: Option<Derived>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Derived {
    #[serde(default)]
    pub average_color: Option<[f32; 4]>,
    #[serde(default)]
    pub fill_amount: Option<f32>,
}

#[derive(Debug, Deserialize)]
pub struct TilemapRecord {
    #[serde(default)]
    pub object: Option<i64>,
    #[serde(default)]
    pub position: [f32; 3],
    #[serde(default = "one_scale")]
    pub lossy_scale: [f32; 3],
    #[serde(default)]
    pub tile_anchor: [f32; 3],
    #[serde(default)]
    pub color: Option<[f32; 4]>,
    #[serde(default)]
    pub renderer: TilemapRenderer,
    #[serde(default)]
    pub cells: Vec<Vec<Value>>,
}

#[derive(Debug, Deserialize)]
pub struct TilemapRenderer {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub material: Option<String>,
    #[serde(default)]
    pub sorting: Option<Sorting>,
}

impl Default for TilemapRenderer {
    fn default() -> Self {
        Self {
            enabled: true,
            material: None,
            sorting: None,
        }
    }
}

fn default_true() -> bool {
    true
}

/// Optional, known mod registries from `mods.json`.
#[derive(Debug, Deserialize)]
pub struct ModsFile {
    pub cucorelib: Option<CuCoreLibRegistry>,
    pub custom_structures: Option<CustomStructuresRegistry>,
}

#[derive(Debug, Deserialize)]
pub struct CuCoreLibRegistry {
    pub version: Option<String>,
    pub tiles: Option<Vec<ModTile>>,
    pub liquid_tiles: Option<Vec<ModLiquidTile>>,
    pub buildings: Option<Vec<ModBuilding>>,
    pub structures: Option<Vec<Option<String>>>,
    #[serde(default)]
    pub lookups_missing: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct ModTile {
    pub index: u16,
    pub id: Option<String>,
    pub owner: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ModLiquidTile {
    pub fluid_value: u8,
    pub id: String,
    pub display_color: Option<[f32; 4]>,
    pub display_name: Option<String>,
    pub display_description: Option<String>,
    pub visual_sprite: Option<String>,
    pub visual_material: Option<String>,
    pub info: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct ModBuilding {
    pub id: Option<String>,
    pub owner: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CustomStructuresRegistry {
    pub version: Option<String>,
    pub structures: Option<Vec<ModStructure>>,
    pub world_layer: Option<ModWorldLayer>,
    #[serde(default)]
    pub lookups_missing: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct ModStructure {
    pub id: Option<String>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub spawn_counts: Option<Vec<i32>>,
}

#[derive(Debug, Deserialize)]
pub struct ModWorldLayer {
    pub title: Option<String>,
    pub source_file: Option<String>,
}

/// Regions checked or updated by a multiplayer client, from `sync.json`.
#[derive(Debug, Deserialize)]
pub struct SyncFile {
    pub role: String,
    pub sync_chunk_tiles: u32,
    pub grid: [u32; 2],
    pub tiles: SyncTiles,
    pub fluid: SyncFluid,
}

#[derive(Debug, Deserialize)]
pub struct SyncTiles {
    pub log: Option<String>,
    pub region_now: SyncRegion,
    pub checked_seconds_ago: Option<Vec<Vec<Option<f64>>>>,
    pub map_sync: Option<MapSync>,
}

#[derive(Debug, Deserialize)]
pub struct MapSync {
    pub version: String,
    pub state: String,
    pub regions_requested: u32,
    pub chunks_received: u32,
    pub confirmed_seconds_ago: Option<Vec<Vec<Option<f64>>>>,
    #[serde(default)]
    pub lookups_missing: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct SyncFluid {
    pub regions: Vec<SyncFluidRegion>,
}

#[derive(Debug, Deserialize)]
pub struct SyncFluidRegion {
    pub player: i32,
    pub chunks: SyncRegion,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
pub struct SyncRegion {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
