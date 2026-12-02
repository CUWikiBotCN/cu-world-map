//! Turns an export into draw instances and one sprite atlas.
//!
//! Coordinates are world units (block centres at half-integer offsets from the
//! layer centre), y up. Instances carry world-space axes so the vertex shader
//! only has to evaluate `center + axis_x * x + axis_y * y`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use cu_world_map_core::document::{
    Derived, DocumentError, Liquid, ObjectRecord, Sorting, SpriteInfo,
};
use cu_world_map_core::{
    Export, ExportError, GroupRegistry, ObjectFacts, World, normalize_type_name,
};
use image::RgbaImage;
use serde_json::Value;

use crate::pick::{PickIndex, PickObject};

const ATLAS_SIZES: [u32; 5] = [512, 1024, 2048, 4096, 8192];
const ATLAS_PAD: u32 = 1;
const WHITE_KEY: &str = "__white__";
const SKIP_EFFECT_SHADERS: [&str; 4] = [
    "Shader Graphs/ScreenSpaceDistortion",
    "Shader Graphs/BlueHeartPulseShader",
    "Shader Graphs/FogShader",
    "Shader Graphs/RainShader",
];
const FALLBACK_BLOCK_SORT: (i64, i64) = (0, 1000);
const OBJECT_CATEGORIES: [&str; 3] = ["world", "player", "scene"];

pub const FLAG_TILED: u32 = 1;
pub const FLAG_LIT: u32 = 2;
pub const FLAG_LIQUID: u32 = 4;
pub const FLAG_OBJECT: u32 = 8;
pub const FLAG_CATEGORY_SHIFT: u32 = 4;

/// URP 2D lighting data needed for the light map and light volumes.
pub struct Lighting {
    pub ambient: [f32; 3],
    pub points: Vec<PointLight>,
    pub volumes: Vec<PointLight>,
    pub volume_groups: Vec<VolumeGroup>,
    pub falloff_width: u32,
    pub falloff_height: u32,
    pub falloff_srgb: bool,
    pub falloff_pixels: Vec<u8>,
}

/// Position of a volume pass in the sorted sprite sequence.
#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum VolumeStage {
    BeforeBackgrounds,
    Backgrounds,
    BeforeHoles,
    Holes,
    Below,
    AfterLowerLiquids,
    BeforeUpperLiquids,
    Above,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct VolumeGroup {
    pub layer: i64,
    pub stage: VolumeStage,
    pub sprite_offset: u32,
    pub lights: std::ops::Range<u32>,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct PointLight {
    pub center: [f32; 2],
    pub outer_radius: f32,
    pub inner_radius: f32,
    pub color: [f32; 4],
    pub direction: [f32; 2],
    pub inner_angle: f32,
    pub outer_angle: f32,
    pub falloff: f32,
    pub owner_id: u32,
    pub type_id: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Instance {
    pub center: [f32; 2],
    pub axis_x: [f32; 2],
    pub axis_y: [f32; 2],
    pub uv: [f32; 4],
    pub color: [f32; 4],
    pub flags: u32,
    pub tile_repeat: [f32; 2],
    /// Index into the scene type table.
    pub type_id: u32,
    /// Source object id; 0 for terrain and liquid instances.
    pub object_id: u32,
}

impl Instance {
    pub const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &wgpu::vertex_attr_array![
            0 => Float32x2,
            1 => Float32x2,
            2 => Float32x2,
            3 => Float32x4,
            4 => Float32x4,
            5 => Uint32,
            6 => Float32x2,
            7 => Uint32,
            8 => Uint32,
        ],
    };
}

pub struct Scene {
    pub width: u32,
    pub height: u32,
    pub half_width: f32,
    pub half_height: f32,
    pub background: [f32; 4],
    pub types: Vec<TypeMeta>,
    pub search_roots: Vec<SearchRoot>,
    pub objects: Vec<ObjectMeta>,
    pub client_export: bool,
    pub observer_default_hidden: bool,
    pub pick: Arc<PickIndex>,
    pub atlas_width: u32,
    pub atlas_height: u32,
    pub atlas_pixels: Vec<u8>,
    pub sprite_regions: BTreeMap<String, [u32; 4]>,
    pub white_uv: [f32; 4],
    pub chunks: Vec<ChunkInstances>,
    pub backgrounds: Vec<Instance>,
    pub wallholes: Option<WallHoles>,
    pub below: Vec<Instance>,
    /// One sprite instance per host-synced `world` object, used for the client-only outline overlay.
    pub host_synced: Vec<Instance>,
    /// Ends of the sorted `below` ranges drawn before chunk backgrounds and before wallholes.
    pub below_wall_splits: [u32; 2],
    pub above: Vec<Instance>,
    pub block_sort: (i64, i64),
    pub liquid_sort: (i64, i64),
    pub lighting: Option<Lighting>,
    pub grading: Option<crate::grading::Grading>,
    pub bloom: Option<crate::bloom::BloomSettings>,
    pub wwmr: Option<WwmrLight>,
    pub liquid_textures: Option<LiquidTextures>,
    pub post: PostSettings,
    pub stats: SceneStats,
    pub warnings: Vec<String>,
}

#[derive(Clone, Copy, Default, serde::Deserialize, serde::Serialize)]
pub struct PostSettings {
    pub posterize_steps: f32,
    pub brightness: f32,
}

pub struct LiquidTexture {
    pub pixels: Vec<u8>,
}

pub struct LiquidTextures {
    /// Liquid base textures (0–6), followed by magma distortion and emission.
    pub layers: Vec<LiquidTexture>,
    /// LIQUIDCIRCLE alpha mask, or white when the export lacks it.
    pub mask: LiquidTexture,
}

pub struct WwmrLight {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub origin: [f32; 2],
    pub per_point_origin: [f32; 2],
    pub inv_size: [f32; 2],
    pub color: [f32; 3],
}

pub struct WallHoles {
    pub ground_width: u32,
    pub ground_height: u32,
    pub ground_pixels: Vec<u8>,
    pub sky_width: u32,
    pub sky_height: u32,
    pub sky_pixels: Vec<u8>,
    pub holes: Vec<WallHole>,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct WallHole {
    pub instance: Instance,
    pub tint: [f32; 4],
    pub top: [f32; 4],
    pub ground: [f32; 4],
    pub center: [f32; 2],
}

impl WallHole {
    pub(crate) fn flat_instance(&self) -> Instance {
        let tint = std::array::from_fn(|i| self.tint[i] * self.top[i]);
        // Wallholes have their own draw layer and do not use object visibility.
        Instance {
            color: tint.map_rgb(srgb_to_linear),
            flags: self.instance.flags & (FLAG_LIT | FLAG_TILED),
            type_id: 0,
            object_id: 0,
            ..self.instance
        }
    }
}

pub struct ChunkInstances {
    pub cx: i32,
    pub cy: i32,
    pub min: [f32; 2],
    pub max: [f32; 2],
    /// Blocks first, then below-block liquids, then above-block liquids.
    pub instances: Vec<Instance>,
    pub block_count: u32,
    pub liquid_below_count: u32,
    pub liquid_above_count: u32,
    pub liquid_count: u32,
}

#[derive(Clone, Debug, Default, serde::Deserialize, serde::Serialize)]
pub struct TypeMeta {
    pub key: String,
    pub name: String,
    pub group: String,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct SearchRoot {
    pub position: [f32; 2],
    pub object_id: u32,
    pub type_id: u32,
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct ObjectMeta {
    pub id: u32,
    pub raw_id: i64,
    pub parent: Option<u32>,
    pub inactive_by: bool,
    pub other_player: bool,
    pub observer: bool,
    pub active_self: bool,
    pub net_synced: bool,
    pub world: bool,
    /// True for a world object or any visual descendant of one.
    pub source_relevant: bool,
    /// True for a host-synced root or any visual descendant of one.
    pub host_synced: bool,
    pub player_index: Option<i64>,
}

#[derive(Clone, Debug, Default, serde::Deserialize, serde::Serialize)]
pub struct SceneStats {
    pub block_instances: u64,
    pub liquid_instances: u64,
    pub background_instances: u64,
    pub object_instances: u64,
    pub line_instances: u64,
    pub tilemap_instances: u64,
    pub atlas_sprites: u64,
    pub atlas_width: u32,
    pub atlas_height: u32,
    pub atlas_bytes: u64,
    pub chunks: u64,
    pub lights: u64,
    pub volume_lights: u64,
    pub falloff_bytes: u64,
    pub lighting_available: bool,
    pub wallholes: u64,
    pub grading_bytes: u64,
    pub wwmr: bool,
    pub group_counts: BTreeMap<String, u64>,
    pub type_counts: BTreeMap<String, u64>,
}

#[derive(Debug, thiserror::Error)]
pub enum SceneError {
    #[error(transparent)]
    Export(#[from] ExportError),
    #[error(transparent)]
    Document(#[from] DocumentError),
    #[error("bad grid {path}: {message}")]
    Grid { path: String, message: String },
    #[error("PNG {path}: {source}")]
    Image {
        path: String,
        source: image::ImageError,
    },
    #[error("sprite atlas does not fit 8192 x 8192")]
    AtlasFull,
}

impl From<&DocumentError> for SceneError {
    fn from(error: &DocumentError) -> Self {
        Self::Document(error.clone())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SceneOptions {
    pub settle: bool,
}

impl Default for SceneOptions {
    fn default() -> Self {
        Self { settle: true }
    }
}

/// Wall-clock duration of each `build_scene` phase, in milliseconds.
pub type ScenePhases = Vec<(&'static str, f64)>;

pub fn build_scene(export: &Export, groups: &GroupRegistry) -> Result<Scene, SceneError> {
    build_scene_with_options(export, groups, SceneOptions::default())
}

pub fn build_scene_with_options(
    export: &Export,
    groups: &GroupRegistry,
    options: SceneOptions,
) -> Result<Scene, SceneError> {
    build_scene_inner(export, groups, options, &mut PhaseTimer::disabled())
}

/// Build the scene and time each phase with `now` (milliseconds, monotonic).
pub fn build_scene_profiled(
    export: &Export,
    groups: &GroupRegistry,
    now: &dyn Fn() -> f64,
) -> Result<(Scene, ScenePhases), SceneError> {
    let mut timer = PhaseTimer::new(now);
    let scene = build_scene_inner(export, groups, SceneOptions::default(), &mut timer)?;
    timer.mark("assemble");
    Ok((scene, timer.phases))
}

struct PhaseTimer<'a> {
    now: Option<&'a dyn Fn() -> f64>,
    last: f64,
    phases: ScenePhases,
}

impl<'a> PhaseTimer<'a> {
    fn disabled() -> Self {
        Self {
            now: None,
            last: 0.0,
            phases: Vec::new(),
        }
    }

    fn new(now: &'a dyn Fn() -> f64) -> Self {
        Self {
            now: Some(now),
            last: now(),
            phases: Vec::new(),
        }
    }

    fn mark(&mut self, phase: &'static str) {
        if let Some(now) = self.now {
            let time = now();
            self.phases.push((phase, time - self.last));
            self.last = time;
        }
    }
}

fn build_scene_inner(
    export: &Export,
    groups: &GroupRegistry,
    options: SceneOptions,
    timer: &mut PhaseTimer<'_>,
) -> Result<Scene, SceneError> {
    let document = export.document();
    let world = &document.world;
    let mut warnings = Vec::new();

    let palette = document.palette.as_ref()?;
    let chunks_file = document.chunks.as_ref()?;
    let liquids = document.liquids.as_ref()?;
    let sprites = document.sprites.as_ref()?;
    let materials = document.materials.as_ref()?;
    let objects = document.objects.as_ref()?;
    let tilemaps = document.tilemaps.as_ref()?;
    let object_index: HashMap<i64, u32> = objects
        .iter()
        .enumerate()
        .map(|(index, object)| (object.id, (index + 1) as u32))
        .collect();
    let active_objects = build_active_map(objects);
    let client_export = world
        .multiplayer
        .as_ref()
        .is_some_and(|multiplayer| multiplayer.role.as_deref() == Some("client"));
    let world_objects = object_descendants(
        objects,
        objects
            .iter()
            .filter(|object| object.category == "world")
            .map(|object| object.id),
    );
    let host_synced_objects = if client_export {
        object_descendants(
            objects,
            objects
                .iter()
                .filter(|object| object.category == "world" && object.net_synced)
                .map(|object| object.id),
        )
    } else {
        HashSet::new()
    };
    let by_id: HashMap<_, _> = objects.iter().map(|o| (o.id, o)).collect();
    let mut group_cache = HashMap::new();
    for object in objects {
        group_for(object.id, &by_id, groups, &mut group_cache);
    }
    let owners = if world.names.is_some() {
        named_entity_owners(objects, &group_cache)
    } else {
        HashMap::new()
    };
    let (types, object_types) = build_type_table(objects, &group_cache, &owners, &object_index);
    let mut search_roots = Vec::new();
    let (group_counts, type_counts) =
        collect_group_stats(objects, &group_cache, &owners, &active_objects, |root| {
            let object_id = object_index[&root.id];
            search_roots.push(SearchRoot {
                position: [root.position[0], root.position[1]],
                object_id,
                type_id: object_types[&object_id],
            });
        });
    let object_meta =
        build_object_meta(objects, &object_index, &world_objects, &host_synced_objects);
    let observer_default_hidden = !immortal_snail(&world.run);
    timer.mark("object_tables");

    let block_lit = is_material_lit(
        materials,
        world
            .world_tilemap
            .get("renderer")
            .and_then(|renderer| renderer.get("material"))
            .and_then(Value::as_str),
    );
    let mut lighting = build_lighting(
        export,
        world,
        objects,
        &active_objects,
        &object_types,
        &object_index,
        &mut warnings,
    )?;

    timer.mark("lighting");
    let layer_values: HashMap<i64, i64> = world
        .sorting_layers
        .iter()
        .map(|layer| (layer.id, layer.value))
        .collect();

    let block_sort = sort_key(
        document.block_sorting.as_ref(),
        &layer_values,
        FALLBACK_BLOCK_SORT,
    );
    let liquid_sort = liquids
        .liquids
        .iter()
        .filter_map(|liquid| liquid.sorting.as_ref())
        .map(|sorting| sort_key(Some(sorting), &layer_values, (block_sort.0 + 1, 0)))
        .max()
        .unwrap_or((block_sort.0 + 1, 0));

    let line_texture_keys: BTreeSet<String> = objects
        .iter()
        .flat_map(|object| object.components.iter())
        .filter(|component| component.type_name == "UnityEngine.LineRenderer")
        .filter_map(|component| component.main_texture.clone())
        .collect();
    let atlas_data = build_atlas(export, sprites, &line_texture_keys, &mut warnings)?;
    let atlas = atlas_data.atlas;
    let sprite_refs = atlas_data.sprites;
    let line_refs = atlas_data.lines;
    let white_uv = atlas.entries[WHITE_KEY].uv;
    timer.mark("atlas");
    let wwmr = build_wwmr(export, world, objects, sprites, &mut warnings)?;

    timer.mark("wwmr");
    let mut chunk_builders: BTreeMap<(i32, i32), ChunkBuilder> = BTreeMap::new();
    for record in &chunks_file.chunks {
        chunk_builders
            .entry((record.cx, record.cy))
            .or_insert(ChunkBuilder {
                cx: record.cx,
                cy: record.cy,
                instances: Vec::new(),
                liquid_below: Vec::new(),
                liquid_above: Vec::new(),
                block_count: 0,
            });
    }

    let width = world.size.width;
    let height = world.size.height;
    let chunk_size = world.size.chunk_size.max(1);
    if chunks_file.chunk_width != 0 && chunks_file.chunk_width != world.size.chunk_width {
        warnings.push(format!(
            "chunks.json says {}x{} chunks, world.json says {}x{}",
            chunks_file.chunk_width,
            chunks_file.chunk_height,
            world.size.chunk_width,
            world.size.chunk_height
        ));
    }
    let half_w = world.size.half_width;
    let half_h = world.size.half_height;
    let cells = u64::from(width) * u64::from(height);

    let blocks = export.read_file("blocks.u16le.bin")?;
    let xforms = export.read_file("tile_xform.u8.bin")?;
    if blocks.len() as u64 != cells * 2 {
        return Err(SceneError::Grid {
            path: "blocks.u16le.bin".to_owned(),
            message: format!("{} bytes, expected {}", blocks.len(), cells * 2),
        });
    }
    if xforms.len() as u64 != cells {
        return Err(SceneError::Grid {
            path: "tile_xform.u8.bin".to_owned(),
            message: format!("{} bytes, expected {cells}", xforms.len()),
        });
    }
    timer.mark("read_grids");
    let block_ids: Vec<u16> = blocks
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    let block_names: Vec<String> = palette
        .tiles
        .iter()
        .enumerate()
        .map(|(index, tile)| {
            tile.block_info
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("#{index}"))
        })
        .collect();
    let liquid_names: Vec<String> = liquids
        .liquids
        .iter()
        .enumerate()
        .map(|(index, liquid)| {
            liquid
                .id
                .clone()
                .unwrap_or_else(|| format!("liquid {index}"))
        })
        .collect();
    let extra_xforms = document.extra_xforms.as_ref()?;

    let tile_refs: Vec<Option<TileRef>> = palette
        .tiles
        .iter()
        .map(|tile| {
            let asset = tile
                .asset
                .as_ref()
                .and_then(|key| palette.tile_assets.get(key))?;
            let sprite = asset
                .sprite
                .as_ref()
                .and_then(|key| sprite_refs.get(key))
                .copied()?;
            Some(TileRef {
                sprite,
                color: asset.color,
            })
        })
        .collect();

    let mut block_instances = 0u64;
    let mut solid = if options.settle {
        vec![false; cells as usize]
    } else {
        Vec::new()
    };
    let mut cell = 0usize;
    for x in 0..width {
        for y in 0..height {
            let block = block_ids[cell];
            let code = xforms[cell];
            if options.settle {
                solid[cell] = block != 0;
            }
            cell += 1;
            if block == 0 {
                continue;
            }

            let center = [x as f32 - half_w + 0.5, y as f32 - half_h + 0.5];
            let instance = match tile_refs.get(block as usize).and_then(|tile| *tile) {
                Some(tile) => {
                    let linear = decode_xform(code, extra_xforms.get(&(x as i32, y as i32)))
                        .unwrap_or([[1.0, 0.0], [0.0, 1.0]]);
                    let geometry = tile.sprite.geometry("Simple", None);
                    make_instance(center, linear, tile.color, geometry, block_lit)
                }
                None => make_flat(
                    center,
                    [0.5, 0.5],
                    [0.5, 0.5, 0.5, 1.0],
                    white_uv,
                    block_lit,
                ),
            };
            chunk_builders
                .entry(((x / chunk_size) as i32, (y / chunk_size) as i32))
                .or_insert_with(|| ChunkBuilder {
                    cx: (x / chunk_size) as i32,
                    cy: (y / chunk_size) as i32,
                    instances: Vec::new(),
                    liquid_below: Vec::new(),
                    liquid_above: Vec::new(),
                    block_count: 0,
                })
                .instances
                .push(instance);
            block_instances += 1;
        }
    }
    for builder in chunk_builders.values_mut() {
        builder.block_count = builder.instances.len() as u32;
    }

    timer.mark("block_instances");
    let fluid = export.read_file("fluid.u8.bin")?;
    if fluid.len() as u64 != cells {
        return Err(SceneError::Grid {
            path: "fluid.u8.bin".to_owned(),
            message: format!("{} bytes, expected {cells}", fluid.len()),
        });
    }
    let fluid = if options.settle {
        let settled = settle_fluid(fluid, &solid, width, height);
        timer.mark("settle_fluid");
        settled
    } else {
        fluid
    };
    let liquid_colors: Vec<[f32; 4]> = liquids
        .liquids
        .iter()
        .map(|liquid| liquid_color(export, liquid, &mut warnings))
        .collect();
    let liquid_textures =
        build_liquid_textures(export, &liquids.liquids, materials, &mut warnings)?;
    timer.mark("liquid_textures");
    let liquid_lit: Vec<bool> = liquids
        .liquids
        .iter()
        .map(|liquid| is_material_lit(materials, liquid.material.as_deref()))
        .collect();
    let liquid_sorts: Vec<(i64, i64)> = liquids
        .liquids
        .iter()
        .map(|liquid| sort_key(liquid.sorting.as_ref(), &layer_values, liquid_sort))
        .collect();
    let rule = &liquids.surface_rule;
    let cell_size = rule.cell_size.max(0.01);
    let mut liquid_instances = 0u64;
    for x in 1..width.saturating_sub(2) {
        for y in 1..height.saturating_sub(2) {
            let index = (x * height + y) as usize;
            let value = fluid[index];
            if value == 0 {
                continue;
            }
            let kind = (value - 1) as usize;
            let Some(color) = liquid_colors.get(kind).copied() else {
                continue;
            };
            let above = if y + 1 < height {
                fluid[(x * height + y + 1) as usize]
            } else {
                0
            };
            let left = if x > 0 {
                fluid[((x - 1) * height + y) as usize]
            } else {
                0
            };
            let right = if x + 1 < width {
                fluid[((x + 1) * height + y) as usize]
            } else {
                0
            };
            let surface = above == 0 && (left == 0 || right == 0);
            let (height, offset) = if surface {
                (rule.surface_height, rule.surface_offset_y)
            } else {
                (cell_size, 0.0)
            };
            let center = [x as f32 - half_w + 0.5, y as f32 - half_h + 0.5 + offset];
            let mut instance = make_flat(
                center,
                [cell_size * 0.5, height * 0.5],
                color,
                white_uv,
                liquid_lit.get(kind).copied().unwrap_or(true),
            );
            instance.flags |= FLAG_LIQUID;
            instance.tile_repeat = [kind as f32, if surface { 1.0 } else { 0.0 }];
            let builder = chunk_builders
                .entry(((x / chunk_size) as i32, (y / chunk_size) as i32))
                .or_insert_with(|| ChunkBuilder {
                    cx: (x / chunk_size) as i32,
                    cy: (y / chunk_size) as i32,
                    instances: Vec::new(),
                    liquid_below: Vec::new(),
                    liquid_above: Vec::new(),
                    block_count: 0,
                });
            if liquid_sorts.get(kind).copied().unwrap_or(liquid_sort) <= block_sort {
                builder.liquid_below.push(instance);
            } else {
                builder.liquid_above.push(instance);
            }
            liquid_instances += 1;
        }
    }

    timer.mark("liquid_instances");
    let mut chunks: Vec<ChunkInstances> = chunk_builders
        .into_values()
        .map(|builder| {
            let block_count = builder.block_count;
            let liquid_below_count = builder.liquid_below.len() as u32;
            let liquid_above_count = builder.liquid_above.len() as u32;
            let liquid_count = liquid_below_count + liquid_above_count;
            let mut instances = builder.instances;
            instances.extend(builder.liquid_below);
            instances.extend(builder.liquid_above);
            let min = [
                builder.cx as f32 * chunk_size as f32 - half_w,
                builder.cy as f32 * chunk_size as f32 - half_h,
            ];
            let max = [
                (builder.cx + 1) as f32 * chunk_size as f32 - half_w,
                (builder.cy + 1) as f32 * chunk_size as f32 - half_h,
            ];
            ChunkInstances {
                cx: builder.cx,
                cy: builder.cy,
                min,
                max,
                instances,
                block_count,
                liquid_below_count,
                liquid_above_count,
                liquid_count,
            }
        })
        .collect();
    chunks.sort_by_key(|chunk| (chunk.cx, chunk.cy));

    timer.mark("chunk_finalize");
    let mut backgrounds: Vec<SortedInstance> = Vec::new();
    let mut wallhole_records: Vec<WallHoleRecord> = Vec::new();
    let mut wallhole_ground: Option<String> = None;
    let mut below: Vec<SortedInstance> = Vec::new();
    let mut above: Vec<SortedInstance> = Vec::new();
    let mut host_bounds: BTreeMap<u32, HostBounds> = BTreeMap::new();
    let mut tie = 0u64;
    let mut background_instances = 0u64;
    let mut object_instances = 0u64;
    let mut line_instances = 0u64;
    let mut tilemap_instances = 0u64;

    let mut background_objects: HashMap<(i32, i32), i64> = HashMap::new();
    for record in &chunks_file.chunks {
        if let Some(background) = &record.background {
            let position = background
                .position
                .map(|position| [position[0], position[1]])
                .unwrap_or([0.0, 0.0]);
            let cx = ((position[0] + half_w) / chunk_size as f32).floor() as i32;
            let cy = ((position[1] + half_h) / chunk_size as f32).floor() as i32;
            if let Some(object) = background.object {
                background_objects.insert((cx, cy), object);
            }
        }

        let Some(background) = &record.background else {
            continue;
        };
        let Some(sprite) = background
            .sprite
            .as_ref()
            .and_then(|key| sprite_refs.get(key))
            .copied()
        else {
            continue;
        };
        let position = background
            .position
            .map(|position| [position[0], position[1]])
            .unwrap_or([0.0, 0.0]);
        let size = background
            .size
            .unwrap_or([chunk_size as f32, chunk_size as f32]);
        let mode = background.draw_mode.as_deref().unwrap_or("Simple");
        let geometry = sprite.geometry(mode, Some(size));
        let lit = is_material_lit(materials, background.material.as_deref());
        let mut instance = make_instance(
            position,
            [[1.0, 0.0], [0.0, 1.0]],
            background.color,
            geometry,
            lit,
        );
        if let Some(object) = background.object {
            instance.type_id = object_index
                .get(&object)
                .and_then(|index| object_types.get(index).copied())
                .unwrap_or(0);
            instance.object_id = object_index.get(&object).copied().unwrap_or(0);
        }
        let key = sort_key(
            background.sorting.as_ref(),
            &layer_values,
            (block_sort.0 - 1, 0),
        );
        backgrounds.push(SortedInstance { key, tie, instance });
        tie += 1;
        background_instances += 1;
    }

    timer.mark("backgrounds");
    let containers: HashMap<i64, ContainerInfo> = objects
        .iter()
        .filter_map(|object| {
            let component = object
                .components
                .iter()
                .find(|component| component.type_name.ends_with("WaterContainerItem"))?;
            let derived = component.derived.clone()?;
            let body_sorting = object
                .components
                .iter()
                .find(|component| component.type_name == "UnityEngine.SpriteRenderer")
                .and_then(|component| component.sorting.clone());
            Some((
                object.id,
                ContainerInfo {
                    derived,
                    body_sorting,
                },
            ))
        })
        .collect();

    timer.mark("containers");
    for object in objects {
        if !active_objects.get(&object.id).copied().unwrap_or(false) {
            continue;
        }
        let is_background = object.category == "terrain" && object.base_name == "ChunkBack";
        if object.category == "terrain" && !is_background {
            continue;
        }
        if !is_background && !OBJECT_CATEGORIES.contains(&object.category.as_str()) {
            continue;
        }
        if is_background {
            let cx = ((object.position[0] + half_w) / chunk_size as f32).floor() as i32;
            let cy = ((object.position[1] + half_h) / chunk_size as f32).floor() as i32;
            if background_objects.get(&(cx, cy)) == Some(&object.id) {
                continue;
            }
        }

        for component in &object.components {
            if component.type_name != "UnityEngine.SpriteRenderer"
                || component.enabled == Some(false)
                || component.error.is_some()
            {
                continue;
            }
            let Some(sprite) = component
                .sprite
                .as_ref()
                .and_then(|key| sprite_refs.get(key))
                .copied()
            else {
                continue;
            };
            let material = component
                .material
                .as_ref()
                .and_then(|key| materials.get(key));
            if material
                .and_then(|material| material.get("shader"))
                .and_then(Value::as_str)
                .is_some_and(|shader| SKIP_EFFECT_SHADERS.contains(&shader))
            {
                continue;
            }
            let mode = component.draw_mode.as_deref().unwrap_or("Simple");
            let mut fill = None;
            let mut color = component.color;
            let mut sorting = component.sorting.clone();
            if object.base_name == "LiquidFill"
                && let Some(container) = object.parent.and_then(|id| containers.get(&id))
            {
                let Some(fill_amount) = container.derived.fill_amount else {
                    continue;
                };
                fill = Some(fill_amount);
                if let Some(average_color) = container.derived.average_color {
                    color = Some(average_color);
                }
                if let Some(mut body_sorting) = container.body_sorting.clone() {
                    body_sorting.order = body_sorting.order.map(|order| order - 1);
                    sorting = Some(body_sorting);
                }
            }
            let geometry = if let Some(fill_amount) = fill {
                let Some(geometry) = sprite.geometry_fill(fill_amount) else {
                    continue;
                };
                geometry
            } else {
                sprite.geometry(mode, component.size)
            };
            let flip_x = if component.flip_x { -1.0 } else { 1.0 };
            let flip_y = if component.flip_y { -1.0 } else { 1.0 };
            let sx = object.lossy_scale[0] * flip_x;
            let sy = object.lossy_scale[1] * flip_y;
            let rotation = rotation_matrix(object.euler_z);
            let linear = [
                [rotation[0][0] * sx, rotation[0][1] * sy],
                [rotation[1][0] * sx, rotation[1][1] * sy],
            ];
            if linear[0][0] * linear[1][1] - linear[0][1] * linear[1][0] > -1e-9
                && linear[0][0] * linear[1][1] - linear[0][1] * linear[1][0] < 1e-9
            {
                continue;
            }
            let lit = is_material_lit(materials, component.material.as_deref());
            let mut instance = make_instance(
                [object.position[0], object.position[1]],
                linear,
                color,
                geometry,
                lit,
            );
            instance.type_id = object_index
                .get(&object.id)
                .and_then(|index| object_types.get(index).copied())
                .unwrap_or(0);
            instance.object_id = object_index.get(&object.id).copied().unwrap_or(0);
            if !is_background {
                instance.flags |= FLAG_OBJECT | category_flag(&object.category);
            }
            if host_synced_objects.contains(&object.id) {
                include_host_bounds(&mut host_bounds, instance);
            }
            let key = sort_key(sorting.as_ref(), &layer_values, (0, 0));
            if material
                .and_then(|material| material.get("shader"))
                .and_then(Value::as_str)
                == Some("Shader Graphs/WallHole")
            {
                if wallhole_ground.is_none() {
                    wallhole_ground = material_texture_key(material, "_Ground");
                }
                wallhole_records.push(WallHoleRecord {
                    key,
                    tie,
                    hole: WallHole {
                        instance,
                        tint: color.unwrap_or([1.0, 1.0, 1.0, 1.0]),
                        top: material_color(material, "_TopColor")
                            .unwrap_or([0.35, 0.53, 0.65, 1.0]),
                        ground: material_color(material, "_GroundColor")
                            .unwrap_or([0.11, 0.1, 0.1, 1.0]),
                        center: [object.position[0], object.position[1]],
                    },
                });
                tie += 1;
                continue;
            }

            let target = if is_background {
                &mut backgrounds
            } else if key <= block_sort {
                &mut below
            } else {
                &mut above
            };
            target.push(SortedInstance { key, tie, instance });
            tie += 1;
            object_instances += 1;
            if is_background {
                background_instances += 1;
            }
        }
    }

    timer.mark("sprite_objects");
    for object in objects {
        if !active_objects.get(&object.id).copied().unwrap_or(false) {
            continue;
        }
        if !OBJECT_CATEGORIES.contains(&object.category.as_str()) {
            continue;
        }
        for component in &object.components {
            if component.type_name != "UnityEngine.LineRenderer"
                || component.enabled == Some(false)
                || component.error.is_some()
            {
                continue;
            }
            let mut points: Vec<[f32; 2]> = component
                .positions
                .as_deref()
                .unwrap_or(&[])
                .iter()
                .map(|point| [point[0], point[1]])
                .collect();
            if component.use_world_space == Some(false) {
                let rotation = rotation_matrix(object.euler_z);
                let sx = object.lossy_scale[0];
                let sy = object.lossy_scale[1];
                for point in &mut points {
                    let local = *point;
                    point[0] = object.position[0]
                        + rotation[0][0] * local[0] * sx
                        + rotation[0][1] * local[1] * sy;
                    point[1] = object.position[1]
                        + rotation[1][0] * local[0] * sx
                        + rotation[1][1] * local[1] * sy;
                }
            }
            if points.len() < 2 || points.iter().all(|point| *point == points[0]) {
                warnings.push(format!("line {} is collapsed", object.id));
                continue;
            }
            let lengths: Vec<f32> = points
                .windows(2)
                .map(|pair| {
                    let dx = pair[1][0] - pair[0][0];
                    let dy = pair[1][1] - pair[0][1];
                    (dx * dx + dy * dy).sqrt()
                })
                .collect();
            let total: f32 = lengths.iter().sum();
            if total <= 0.0 {
                warnings.push(format!("line {} has zero length", object.id));
                continue;
            }
            let texture_mode = component.texture_mode.as_deref().unwrap_or("Stretch");
            let line_texture = component
                .main_texture
                .as_ref()
                .and_then(|key| line_refs.get(key));
            if component.main_texture.is_some() && line_texture.is_none() {
                warnings.push(format!(
                    "line {} texture {} is unavailable; using a flat colour",
                    object.id,
                    component.main_texture.as_deref().unwrap_or("")
                ));
            }
            let textured = (texture_mode == "Stretch")
                .then_some(line_texture)
                .flatten();
            if line_texture.is_some() && textured.is_none() {
                warnings.push(format!(
                    "line {} texture mode {} is drawn as a flat colour",
                    object.id, texture_mode
                ));
            }
            let w0 = component.start_width.unwrap_or(0.1).max(0.001);
            let w1 = component.end_width.unwrap_or(w0).max(0.001);
            let c0 = component
                .start_color
                .as_ref()
                .and_then(line_color)
                .unwrap_or([1.0, 1.0, 1.0, 1.0]);
            let c1 = component
                .end_color
                .as_ref()
                .and_then(line_color)
                .unwrap_or(c0);
            let lit = is_material_lit(materials, component.material.as_deref());
            let key = sort_key(component.sorting.as_ref(), &layer_values, (0, 0));
            let target = if key <= block_sort {
                &mut below
            } else {
                &mut above
            };
            let mut travelled = 0.0;
            for (pair, segment) in points.windows(2).zip(&lengths) {
                if *segment <= 0.0 {
                    continue;
                }
                let t = (travelled + segment * 0.5) / total;
                let t0 = travelled / total;
                let t1 = (travelled + segment) / total;
                travelled += segment;
                let width = w0 + (w1 - w0) * t;
                let color = [
                    c0[0] + (c1[0] - c0[0]) * t,
                    c0[1] + (c1[1] - c0[1]) * t,
                    c0[2] + (c1[2] - c0[2]) * t,
                    c0[3] + (c1[3] - c0[3]) * t,
                ];
                let dx = pair[1][0] - pair[0][0];
                let dy = pair[1][1] - pair[0][1];
                let len = (dx * dx + dy * dy).sqrt();
                if len <= 0.0 {
                    continue;
                }
                let dir = [dx / len, dy / len];
                let center = [
                    (pair[0][0] + pair[1][0]) * 0.5,
                    (pair[0][1] + pair[1][1]) * 0.5,
                ];
                let instance = Instance {
                    center,
                    axis_x: [dir[0] * len * 0.5, dir[1] * len * 0.5],
                    axis_y: [-dir[1] * width * 0.5, dir[0] * width * 0.5],
                    uv: textured.map_or(white_uv, |texture| {
                        let [u0, v0, u1, v1] = texture.uv;
                        [u0 + (u1 - u0) * t0, v0, u0 + (u1 - u0) * t1, v1]
                    }),
                    color: [
                        srgb_to_linear(color[0]),
                        srgb_to_linear(color[1]),
                        srgb_to_linear(color[2]),
                        color[3],
                    ],
                    flags: FLAG_OBJECT
                        | category_flag(&object.category)
                        | if lit { FLAG_LIT } else { 0 },
                    tile_repeat: [1.0, 1.0],
                    type_id: object_index
                        .get(&object.id)
                        .and_then(|index| object_types.get(index).copied())
                        .unwrap_or(0),
                    object_id: object_index.get(&object.id).copied().unwrap_or(0),
                };
                if host_synced_objects.contains(&object.id) {
                    include_host_bounds(&mut host_bounds, instance);
                }
                target.push(SortedInstance { key, tie, instance });
                tie += 1;
                line_instances += 1;
            }
        }
    }

    timer.mark("lines");
    for record in tilemaps {
        if !record.renderer.enabled {
            continue;
        }
        let key = sort_key(record.renderer.sorting.as_ref(), &layer_values, (0, 0));
        let target = if key <= block_sort {
            &mut below
        } else {
            &mut above
        };
        let base_color = record.color;
        let lit = is_material_lit(materials, record.renderer.material.as_deref());
        for cell in &record.cells {
            let Some(cell) = parse_tilemap_cell(cell) else {
                continue;
            };
            let Some(asset) = palette.tile_assets.get(cell.asset) else {
                continue;
            };
            let Some(sprite) = asset
                .sprite
                .as_ref()
                .and_then(|key| sprite_refs.get(key))
                .copied()
            else {
                continue;
            };
            let linear =
                decode_xform(cell.code, cell.matrix.as_ref()).unwrap_or([[1.0, 0.0], [0.0, 1.0]]);
            let sx = record.lossy_scale[0];
            let sy = record.lossy_scale[1];
            let scaled = [
                [sx * linear[0][0], sx * linear[0][1]],
                [sy * linear[1][0], sy * linear[1][1]],
            ];
            let position = [
                record.position[0] + sx * (cell.x + record.tile_anchor[0]),
                record.position[1] + sy * (cell.y + record.tile_anchor[1]),
            ];
            let color = multiply_colors([base_color, cell.color, asset.color]);
            let geometry = sprite.geometry("Simple", None);
            let instance = make_instance(position, scaled, Some(color), geometry, lit);
            let mut instance = instance;
            if let Some(object) = record.object {
                instance.type_id = object_index
                    .get(&object)
                    .and_then(|index| object_types.get(index).copied())
                    .unwrap_or(0);
                instance.object_id = object_index.get(&object).copied().unwrap_or(0);
            }
            target.push(SortedInstance { key, tie, instance });
            tie += 1;
            tilemap_instances += 1;
        }
    }

    backgrounds.sort_by_key(|item| (item.key, item.tie));
    wallhole_records.sort_by_key(|item| (item.key, item.tie));
    below.sort_by_key(|item| (item.key, item.tie));
    above.sort_by_key(|item| (item.key, item.tie));
    let below_wall_splits = below_wall_splits(&below, &backgrounds, &wallhole_records);

    if let Some(lighting) = &mut lighting {
        for group in &mut lighting.volume_groups {
            let layer = group.layer;
            let cut =
                |items: &[SortedInstance]| items.partition_point(|item| item.key.0 <= layer) as u32;
            (group.stage, group.sprite_offset) = if layer >= block_sort.0 {
                if liquid_sorts.iter().any(|key| key.0 > layer) && cut(&above) == 0 {
                    (VolumeStage::BeforeUpperLiquids, 0)
                } else {
                    (VolumeStage::Above, cut(&above))
                }
            } else if backgrounds.first().is_some_and(|bg| bg.key.0 > layer) {
                (
                    VolumeStage::BeforeBackgrounds,
                    cut(&below).min(below_wall_splits[0]),
                )
            } else if cut(&backgrounds) < backgrounds.len() as u32 {
                (VolumeStage::Backgrounds, cut(&backgrounds))
            } else if wallhole_records.first().is_some_and(|h| h.key.0 > layer) {
                (
                    VolumeStage::BeforeHoles,
                    cut(&below).clamp(below_wall_splits[0], below_wall_splits[1]),
                )
            } else if wallhole_records.last().is_some_and(|h| h.key.0 > layer) {
                (
                    VolumeStage::Holes,
                    wallhole_records.partition_point(|h| h.key.0 <= layer) as u32,
                )
            } else if cut(&below) == below.len() as u32
                && liquid_sorts
                    .iter()
                    .any(|sort| sort.0 <= layer && *sort <= block_sort)
            {
                (VolumeStage::AfterLowerLiquids, 0)
            } else {
                (VolumeStage::Below, cut(&below).max(below_wall_splits[1]))
            };
        }
    }

    timer.mark("tilemaps_sort");
    let records_by_index: HashMap<u32, &ObjectRecord> = objects
        .iter()
        .filter_map(|object| object_index.get(&object.id).map(|index| (*index, object)))
        .collect();
    let mut pick_objects: BTreeMap<u32, PickObject> = BTreeMap::new();
    for item in below.iter().chain(above.iter()) {
        let instance = &item.instance;
        if instance.object_id == 0 {
            continue;
        }
        let object_id = instance.object_id;
        let Some(record) = records_by_index.get(&object_id) else {
            continue;
        };
        let owner = owners.get(&record.id);
        let record = owner.unwrap_or(record);
        if matches!(
            record.category.as_str(),
            "terrain" | "ui" | "camera" | "overlay" | "fx"
        ) || (record.category == "scene" && owner.is_none())
            || normalize_type_name(&record.base_name) == "wallholes"
        {
            continue;
        }
        let type_id = instance.type_id;
        let type_meta = types.get(type_id as usize);
        let bounds = [
            instance.center[0] - (instance.axis_x[0].abs() + instance.axis_y[0].abs()),
            instance.center[1] - (instance.axis_x[1].abs() + instance.axis_y[1].abs()),
            instance.center[0] + (instance.axis_x[0].abs() + instance.axis_y[0].abs()),
            instance.center[1] + (instance.axis_x[1].abs() + instance.axis_y[1].abs()),
        ];
        let entry = pick_objects.entry(object_id).or_insert_with(|| PickObject {
            id: object_id,
            raw_id: record.id,
            name: if record.name.is_empty() {
                record.base_name.clone()
            } else {
                record.name.clone()
            },
            base_name: record.base_name.clone(),
            group: type_meta.map_or_else(|| "other".to_owned(), |meta| meta.group.clone()),
            type_key: type_meta.map_or_else(|| "other/unknown".to_owned(), |meta| meta.key.clone()),
            type_id,
            bounds,
            key: item.key,
            tie: item.tie,
        });
        entry.bounds[0] = entry.bounds[0].min(bounds[0]);
        entry.bounds[1] = entry.bounds[1].min(bounds[1]);
        entry.bounds[2] = entry.bounds[2].max(bounds[2]);
        entry.bounds[3] = entry.bounds[3].max(bounds[3]);
        entry.key = item.key;
        entry.tie = item.tie;
    }
    let pick = Arc::new(PickIndex::build(
        crate::pick::PickWorld {
            width,
            height,
            half_width: half_w,
            half_height: half_h,
            chunk_size,
            sync: document
                .sync
                .as_ref()
                .ok()
                .and_then(Option::as_ref)
                .filter(|_| client_export)
                .and_then(|sync| crate::sync_trust::SyncGrid::build(sync, width, height)),
            blocks: block_ids,
            fluid,
            block_names,
            liquid_names,
        },
        pick_objects.into_values().collect(),
    ));

    timer.mark("pick_index");
    let backgrounds: Vec<Instance> = backgrounds.into_iter().map(|item| item.instance).collect();
    let below: Vec<Instance> = below.into_iter().map(|item| item.instance).collect();
    let above: Vec<Instance> = above.into_iter().map(|item| item.instance).collect();
    let wallhole_count = wallhole_records.len() as u64;
    let wallholes = if wallhole_records.is_empty() {
        None
    } else {
        let (ground_width, ground_height, ground_pixels) =
            load_wallhole_ground(export, wallhole_ground.as_deref(), &mut warnings)?;
        let (sky_width, sky_height, sky_pixels) = build_wallhole_sky(
            &atlas,
            &wallhole_records,
            &ground_pixels,
            ground_width,
            ground_height,
        );
        Some(WallHoles {
            ground_width,
            ground_height,
            ground_pixels,
            sky_width,
            sky_height,
            sky_pixels,
            holes: wallhole_records
                .into_iter()
                .map(|record| record.hole)
                .collect(),
        })
    };

    let background = world
        .environment
        .get("background_color")
        .and_then(color_from_value)
        .map(|color| color.map_rgb(srgb_to_linear))
        .unwrap_or([0.0, 0.0, 0.0, 1.0]);

    let post_processing = world
        .render
        .as_ref()
        .and_then(|render| render.post_processing.as_ref());
    let grading = crate::grading::Grading::from_post_processing(post_processing);
    let bloom = crate::bloom::BloomSettings::from_post_processing(post_processing);
    let post = world
        .render
        .as_ref()
        .and_then(|render| render.screen_passes.as_ref())
        .and_then(|passes| passes.get("mainScreenPass"))
        .and_then(|pass| pass.get("floats"))
        .map(|floats| PostSettings {
            posterize_steps: floats
                .get("_PosterizeSteps")
                .and_then(Value::as_f64)
                .unwrap_or(124.0) as f32,
            brightness: floats
                .get("_Brightness")
                .and_then(Value::as_f64)
                .unwrap_or(0.0) as f32,
        })
        .unwrap_or_default();

    timer.mark("wallholes_post");
    warnings.sort();
    warnings.dedup();

    let stats = SceneStats {
        block_instances,
        liquid_instances,
        background_instances,
        object_instances,
        line_instances,
        tilemap_instances,
        atlas_sprites: sprite_refs.len() as u64,
        atlas_width: atlas.width,
        atlas_height: atlas.height,
        atlas_bytes: atlas.pixels.len() as u64,
        chunks: chunks.len() as u64,
        lights: lighting
            .as_ref()
            .map_or(0, |value| value.points.len() as u64),
        volume_lights: lighting
            .as_ref()
            .map_or(0, |value| value.volumes.len() as u64),
        falloff_bytes: lighting
            .as_ref()
            .map_or(0, |value| value.falloff_pixels.len() as u64),
        lighting_available: lighting.is_some(),
        wallholes: wallhole_count,
        grading_bytes: grading
            .as_ref()
            .map_or(0, |grading| grading.pixels.len() as u64),
        wwmr: wwmr.is_some(),
        group_counts,
        type_counts,
    };

    let host_synced = host_bounds
        .into_iter()
        .map(|(object_id, bounds)| {
            let half = [
                (bounds.max[0] - bounds.min[0]) * 0.5,
                (bounds.max[1] - bounds.min[1]) * 0.5,
            ];
            Instance {
                center: [
                    (bounds.min[0] + bounds.max[0]) * 0.5,
                    (bounds.min[1] + bounds.max[1]) * 0.5,
                ],
                axis_x: [half[0], 0.0],
                axis_y: [0.0, half[1]],
                type_id: bounds.type_id,
                flags: bounds.flags,
                object_id,
                ..Default::default()
            }
        })
        .collect::<Vec<_>>();

    Ok(Scene {
        width,
        height,
        half_width: half_w,
        half_height: half_h,
        background,
        types,
        objects: object_meta,
        search_roots,
        client_export,
        observer_default_hidden,
        pick,
        atlas_width: atlas.width,
        atlas_height: atlas.height,
        sprite_regions: sprite_refs
            .iter()
            .map(|(key, sprite)| {
                let x = (sprite.uv[0] * atlas.width as f32).floor() as u32;
                let y = (sprite.uv[3] * atlas.height as f32).floor() as u32;
                (
                    key.clone(),
                    [x, y, sprite.source_size[0], sprite.source_size[1]],
                )
            })
            .collect(),
        atlas_pixels: atlas.pixels,
        white_uv,
        chunks,
        backgrounds,
        wallholes,
        below,
        host_synced,
        below_wall_splits,
        above,
        block_sort,
        liquid_sort,
        lighting,
        grading,
        bloom,
        wwmr,
        liquid_textures,
        post,
        stats,
        warnings,
    })
}

#[derive(Default)]
struct ChunkBuilder {
    cx: i32,
    cy: i32,
    instances: Vec<Instance>,
    liquid_below: Vec<Instance>,
    liquid_above: Vec<Instance>,
    block_count: u32,
}

struct HostBounds {
    min: [f32; 2],
    max: [f32; 2],
    type_id: u32,
    flags: u32,
}

fn include_host_bounds(bounds: &mut BTreeMap<u32, HostBounds>, instance: Instance) {
    if instance.object_id == 0 {
        return;
    }
    let x = instance.axis_x;
    let y = instance.axis_y;
    let center = instance.center;
    let corners = [
        [center[0] - x[0] - y[0], center[1] - x[1] - y[1]],
        [center[0] + x[0] - y[0], center[1] + x[1] - y[1]],
        [center[0] + x[0] + y[0], center[1] + x[1] + y[1]],
        [center[0] - x[0] + y[0], center[1] - x[1] + y[1]],
    ];
    let entry = bounds.entry(instance.object_id).or_insert(HostBounds {
        min: corners[0],
        max: corners[0],
        type_id: instance.type_id,
        flags: instance.flags,
    });
    for point in corners {
        entry.min = [entry.min[0].min(point[0]), entry.min[1].min(point[1])];
        entry.max = [entry.max[0].max(point[0]), entry.max[1].max(point[1])];
    }
    entry.type_id = instance.type_id;
    entry.flags = instance.flags;
}

struct SortedInstance {
    key: (i64, i64),
    tie: u64,
    instance: Instance,
}

struct ContainerInfo {
    derived: Derived,
    body_sorting: Option<Sorting>,
}

struct WallHoleRecord {
    key: (i64, i64),
    tie: u64,
    hole: WallHole,
}

fn below_wall_splits(
    below: &[SortedInstance],
    backgrounds: &[SortedInstance],
    wallholes: &[WallHoleRecord],
) -> [u32; 2] {
    // Keep the wall draws batched, but don't let earlier sprites cover either batch.
    let before_holes = wallholes
        .first()
        .map(|hole| below.partition_point(|item| (item.key, item.tie) < (hole.key, hole.tie)));
    let before_backgrounds = backgrounds.first().map_or(0, |background| {
        below[..before_holes.unwrap_or(below.len())]
            .partition_point(|item| (item.key, item.tie) < (background.key, background.tie))
    });
    [
        before_backgrounds as u32,
        before_holes.unwrap_or(before_backgrounds) as u32,
    ]
}

#[derive(Clone, Copy)]
struct TileRef {
    sprite: SpriteRef,
    color: Option<[f32; 4]>,
}

#[derive(Clone, Copy)]
struct SpriteRef {
    uv: [f32; 4],
    source_size: [u32; 2],
    rect: [f32; 4],
    base_rect: [f32; 4],
    png_rect: [f32; 4],
    offset: [f32; 2],
    pivot: [f32; 2],
    ppu: f32,
}

struct Geometry {
    center_offset: [f32; 2],
    half: [f32; 2],
    uv: [f32; 4],
    tiled: bool,
    tile_repeat: [f32; 2],
}

impl SpriteRef {
    fn geometry(&self, draw_mode: &str, size: Option<[f32; 2]>) -> Geometry {
        if matches!(draw_mode, "Tiled" | "Sliced")
            && let Some(size) = size
            && size[0] > 0.0
            && size[1] > 0.0
        {
            let pivot = [
                if self.rect[2] != 0.0 {
                    self.pivot[0] / self.rect[2]
                } else {
                    0.5
                },
                if self.rect[3] != 0.0 {
                    self.pivot[1] / self.rect[3]
                } else {
                    0.5
                },
            ];
            let tile_repeat = [
                size[0] / (self.source_size[0].max(1) as f32 / self.ppu),
                size[1] / (self.source_size[1].max(1) as f32 / self.ppu),
            ];
            return Geometry {
                center_offset: [(0.5 - pivot[0]) * size[0], (0.5 - pivot[1]) * size[1]],
                half: [size[0] * 0.5, size[1] * 0.5],
                uv: self.uv,
                tiled: draw_mode == "Tiled",
                tile_repeat,
            };
        }

        let origin = [
            self.offset[0] + self.png_rect[0] - self.base_rect[0] - self.pivot[0],
            self.offset[1] + self.png_rect[1] - self.base_rect[1] - self.pivot[1],
        ];
        let half = [
            self.source_size[0] as f32 / (2.0 * self.ppu),
            self.source_size[1] as f32 / (2.0 * self.ppu),
        ];
        Geometry {
            center_offset: [
                (origin[0] + self.source_size[0] as f32 * 0.5) / self.ppu,
                (origin[1] + self.source_size[1] as f32 * 0.5) / self.ppu,
            ],
            half,
            uv: self.uv,
            tiled: false,
            tile_repeat: [1.0, 1.0],
        }
    }

    fn geometry_fill(&self, fill: f32) -> Option<Geometry> {
        if fill <= 0.0 || self.source_size[1] == 0 {
            return None;
        }
        let height = self.source_size[1];
        let keep = ((height as f32) * fill).ceil() as u32;
        if keep == 0 {
            return None;
        }
        let keep = keep.min(height);
        let full = self.geometry("Simple", None);
        let v_bottom = self.uv[1];
        let v_top = self.uv[3];
        let v_crop_top = if keep == height || height <= 1 {
            if height <= 1 { v_bottom } else { v_top }
        } else {
            v_bottom + ((keep as f32 - 1.0) / (height as f32 - 1.0)) * (v_top - v_bottom)
        };
        Some(Geometry {
            center_offset: [
                full.center_offset[0],
                full.center_offset[1] - (height - keep) as f32 / (2.0 * self.ppu),
            ],
            half: [full.half[0], keep as f32 / (2.0 * self.ppu)],
            uv: [self.uv[0], v_bottom, self.uv[2], v_crop_top],
            tiled: false,
            tile_repeat: [1.0, 1.0],
        })
    }
}

fn make_instance(
    position: [f32; 2],
    linear: [[f32; 2]; 2],
    color: Option<[f32; 4]>,
    geometry: Geometry,
    lit: bool,
) -> Instance {
    let color = color.unwrap_or([1.0, 1.0, 1.0, 1.0]);
    let offset = geometry.center_offset;
    let mut flags = if geometry.tiled { FLAG_TILED } else { 0 };
    if lit {
        flags |= FLAG_LIT;
    }
    Instance {
        center: [
            position[0] + linear[0][0] * offset[0] + linear[0][1] * offset[1],
            position[1] + linear[1][0] * offset[0] + linear[1][1] * offset[1],
        ],
        axis_x: [
            linear[0][0] * geometry.half[0],
            linear[1][0] * geometry.half[0],
        ],
        axis_y: [
            linear[0][1] * geometry.half[1],
            linear[1][1] * geometry.half[1],
        ],
        uv: geometry.uv,
        color: [
            srgb_to_linear(color[0]),
            srgb_to_linear(color[1]),
            srgb_to_linear(color[2]),
            color[3],
        ],
        flags,
        tile_repeat: geometry.tile_repeat,
        type_id: 0,
        object_id: 0,
    }
}

fn make_flat(
    center: [f32; 2],
    half: [f32; 2],
    color: [f32; 4],
    uv: [f32; 4],
    lit: bool,
) -> Instance {
    Instance {
        center,
        axis_x: [half[0], 0.0],
        axis_y: [0.0, half[1]],
        uv,
        color: [
            srgb_to_linear(color[0]),
            srgb_to_linear(color[1]),
            srgb_to_linear(color[2]),
            color[3],
        ],
        flags: if lit { FLAG_LIT } else { 0 },
        tile_repeat: [1.0, 1.0],
        type_id: 0,
        object_id: 0,
    }
}

fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

trait ColorMap {
    fn map_rgb(self, f: impl Fn(f32) -> f32) -> [f32; 4];
}

impl ColorMap for [f32; 4] {
    fn map_rgb(self, f: impl Fn(f32) -> f32) -> [f32; 4] {
        [f(self[0]), f(self[1]), f(self[2]), self[3]]
    }
}

fn rotation_matrix(degrees: f32) -> [[f32; 2]; 2] {
    let radians = degrees.to_radians();
    let (sin, cos) = radians.sin_cos();
    [[cos, -sin], [sin, cos]]
}

fn decode_xform(code: u8, extra: Option<&[f32; 16]>) -> Option<[[f32; 2]; 2]> {
    if code & 0x80 != 0 {
        let matrix = extra?;
        return Some([[matrix[0], matrix[4]], [matrix[1], matrix[5]]]);
    }
    let quarter = code & 0x03;
    let (sin, cos) = match quarter {
        0 => (0.0, 1.0),
        1 => (1.0, 0.0),
        2 => (0.0, -1.0),
        _ => (-1.0, 0.0),
    };
    let mirror = if code & 0x04 != 0 { -1.0 } else { 1.0 };
    Some([[cos * mirror, -sin], [sin * mirror, cos]])
}

fn sort_key(
    sorting: Option<&Sorting>,
    layer_values: &HashMap<i64, i64>,
    fallback: (i64, i64),
) -> (i64, i64) {
    let Some(sorting) = sorting else {
        return fallback;
    };
    let value = sorting
        .layer_value
        .or_else(|| {
            sorting
                .layer_id
                .and_then(|id| layer_values.get(&id).copied())
        })
        .unwrap_or(fallback.0);
    let order = sorting.order.unwrap_or(fallback.1);
    (value, order)
}

struct TilemapCell<'a> {
    x: f32,
    y: f32,
    asset: &'a str,
    code: u8,
    color: Option<[f32; 4]>,
    matrix: Option<[f32; 16]>,
}

fn parse_tilemap_cell(cell: &[Value]) -> Option<TilemapCell<'_>> {
    let x = cell.first()?.as_f64()? as f32;
    let y = cell.get(1)?.as_f64()? as f32;
    let asset = cell.get(2)?.as_str()?;
    let code = cell.get(3)?.as_u64()? as u8;
    let color = cell.get(4).and_then(color_from_value);
    let matrix = cell.get(5).and_then(|value| {
        let values = value.as_array()?;
        if values.len() != 16 {
            return None;
        }
        let mut matrix = [0.0f32; 16];
        for (slot, value) in matrix.iter_mut().zip(values) {
            *slot = value.as_f64()? as f32;
        }
        Some(matrix)
    });
    Some(TilemapCell {
        x,
        y,
        asset,
        code,
        color,
        matrix,
    })
}

fn multiply_colors(colors: [Option<[f32; 4]>; 3]) -> [f32; 4] {
    let mut out = [1.0, 1.0, 1.0, 1.0];
    for color in colors.into_iter().flatten() {
        for (slot, value) in out.iter_mut().zip(color) {
            *slot *= value;
        }
    }
    out
}

fn line_color(value: &Value) -> Option<[f32; 4]> {
    if let Some(color) = color_from_value(value) {
        return Some(color);
    }
    let object = value.as_object()?;
    let get = |key: &str| object.get(key).and_then(Value::as_f64).map(|v| v as f32);
    Some([get("r")?, get("g")?, get("b")?, get("a").unwrap_or(1.0)])
}

fn color_from_value(value: &Value) -> Option<[f32; 4]> {
    let values = value.as_array()?;
    if values.len() < 3 {
        return None;
    }
    Some([
        values[0].as_f64()? as f32,
        values[1].as_f64()? as f32,
        values[2].as_f64()? as f32,
        values.get(3).and_then(Value::as_f64).unwrap_or(1.0) as f32,
    ])
}

/// Port of `FluidManager.SimulationStep`, run until nothing falls for a while.
/// The game only simulates near the camera, so the export can still hold fluid that
/// would fall or drain as soon as the player approached it.
///
/// The private renderer's `liquids.py` also drains the bottom rows and merges
/// groundwater with algae. Those extra rules have no independent source, so they
/// are deliberately not applied here.
/// Let liquid fall and spread sideways until it stops falling (or 600 steps).
///
/// Semantics (pinned by `settling_matches_full_scan_reference`): each step visits
/// the interior liquid cells present at the start of the step in column-major
/// order and moves each at most once, down first, else to a free side.
///
/// The original rescanned the whole byte grid every step and retried every cell;
/// L4 runs all 600 steps over 1024×1024 cells, which cost ~1.6 s in wasm. Instead:
/// - `occupied` is a bitset of interior liquid cells, read in index order;
/// - `awake` marks cells that might move. A blocked cell only becomes movable when
///   the cell below or beside it empties, so emptying a cell wakes its upper, left
///   and right neighbours. Wakes later in the visit order take effect in the same
///   step, earlier ones in the next, matching the in-place sweep. Blocked cells
///   consume no random numbers, so skipping them keeps the output identical.
fn settle_fluid(mut fluid: Vec<u8>, solid: &[bool], width: u32, height: u32) -> Vec<u8> {
    let width = width as usize;
    let height = height as usize;
    if width < 4 || height < 4 {
        return fluid;
    }
    let interior = |index: usize| {
        let (x, y) = (index / height, index % height);
        (1..width - 2).contains(&x) && (1..height - 2).contains(&y)
    };
    let set = |bits: &mut [u64], index: usize| bits[index / 64] |= 1 << (index % 64);
    let clear = |bits: &mut [u64], index: usize| bits[index / 64] &= !(1 << (index % 64));
    let free = |fluid: &[u8], index: usize| fluid[index] == 0 && !solid[index];

    let words = fluid.len().div_ceil(64);
    let mut occupied = vec![0u64; words];
    for (index, value) in fluid.iter().enumerate() {
        if *value != 0 && interior(index) {
            set(&mut occupied, index);
        }
    }
    let mut awake = occupied.clone();
    let mut start = vec![0u64; words];
    let mut seed = 0x1234_5678u32;
    let mut quiet = 0u32;
    for _ in 0..600 {
        start.copy_from_slice(&occupied);
        let mut moved = 0u32;
        for word_index in 0..words {
            let base = word_index * 64;
            // Re-read `awake` after each visit: a move can wake later cells in this word.
            let mut done = 0u64;
            loop {
                let pending = start[word_index] & awake[word_index] & !done;
                if pending == 0 {
                    break;
                }
                let bit = pending.trailing_zeros();
                // Cells below `bit` in this word are behind the sweep for this step.
                done |= (2u64 << bit).wrapping_sub(1);
                let index = base + bit as usize;
                let value = fluid[index];
                let below_index = index - 1;
                let destination = if free(&fluid, below_index) {
                    moved += 1;
                    below_index
                } else {
                    let right_index = index + height;
                    let left_index = index - height;
                    let right = free(&fluid, right_index);
                    let left = free(&fluid, left_index);
                    if right && left {
                        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        if seed >> 31 != 0 {
                            right_index
                        } else {
                            left_index
                        }
                    } else if right {
                        right_index
                    } else if left {
                        left_index
                    } else {
                        clear(&mut awake, index);
                        continue;
                    }
                };
                fluid[index] = 0;
                fluid[destination] = value;
                clear(&mut occupied, index);
                clear(&mut awake, index);
                if interior(destination) {
                    set(&mut occupied, destination);
                    set(&mut awake, destination);
                }
                for neighbour in [index + 1, index - height, index + height] {
                    set(&mut awake, neighbour);
                }
            }
        }
        quiet = if moved == 0 { quiet + 1 } else { 0 };
        if quiet >= 20 {
            break;
        }
    }
    fluid
}

fn category_flag(category: &str) -> u32 {
    let category = match category {
        "player" => 1,
        "scene" => 2,
        _ => 0,
    };
    category << FLAG_CATEGORY_SHIFT
}

fn build_active_map(objects: &[ObjectRecord]) -> HashMap<i64, bool> {
    let mut active = HashMap::new();
    for object in objects {
        let own = object.active_self.unwrap_or(object.active_in_hierarchy)
            || object.inactive_by.is_some();
        let parent = object
            .parent
            .and_then(|parent| active.get(&parent).copied())
            .unwrap_or(true);
        active.insert(object.id, own && parent);
    }
    active
}

/// A sprite child inherits its entity's filter and pick identity within the same display group.
fn named_entity_owners<'a>(
    objects: &'a [ObjectRecord],
    groups: &HashMap<i64, Option<String>>,
) -> HashMap<i64, &'a ObjectRecord> {
    let mut children: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut owners = HashMap::new();
    let mut pending = Vec::new();
    for object in objects {
        if let Some(parent) = object.parent {
            children.entry(parent).or_default().push(object.id);
        }
        if object.name_ref.as_ref().is_some_and(|reference| {
            reference.ns.as_deref().is_some_and(|ns| !ns.is_empty())
                && reference.key.as_deref().is_some_and(|key| !key.is_empty())
        }) {
            owners.insert(object.id, object);
            pending.push((object.id, object));
        }
    }
    while let Some((parent, owner)) = pending.pop() {
        for &child in children.get(&parent).into_iter().flatten() {
            if groups.get(&child) == groups.get(&parent)
                && let std::collections::hash_map::Entry::Vacant(entry) = owners.entry(child)
            {
                entry.insert(owner);
                pending.push((child, owner));
            }
        }
    }
    owners
}

fn type_key(group: &str, object: &ObjectRecord, owners: &HashMap<i64, &ObjectRecord>) -> String {
    if let Some(reference) = owners
        .get(&object.id)
        .and_then(|owner| owner.name_ref.as_ref())
        && let (Some(ns), Some(key)) = (&reference.ns, &reference.key)
    {
        let id = reference
            .id
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(key);
        return format!("{group}/{ns}/{id}");
    }
    format!("{group}/{}", normalize_type_name(&object.base_name))
}

fn build_type_table(
    objects: &[ObjectRecord],
    groups: &HashMap<i64, Option<String>>,
    owners: &HashMap<i64, &ObjectRecord>,
    object_index: &HashMap<i64, u32>,
) -> (Vec<TypeMeta>, HashMap<u32, u32>) {
    let mut groups_by_key = BTreeMap::new();
    for object in objects {
        if let Some(Some(group)) = groups.get(&object.id) {
            groups_by_key
                .entry(type_key(group, object, owners))
                .or_insert_with(|| group.clone());
        }
    }

    let mut types = vec![TypeMeta {
        key: "__always__".to_owned(),
        name: "__always__".to_owned(),
        group: String::new(),
    }];
    let mut ids = HashMap::new();
    for (index, (key, group)) in groups_by_key.into_iter().enumerate() {
        let id = (index + 1) as u32;
        let name = key
            .split_once('/')
            .map_or(key.as_str(), |(_, name)| name)
            .to_owned();
        ids.insert(key.clone(), id);
        types.push(TypeMeta { key, name, group });
    }
    let object_types = objects
        .iter()
        .filter_map(|object| {
            let group = groups.get(&object.id)?.as_ref()?;
            let key = type_key(group, object, owners);
            let index = object_index.get(&object.id)?;
            ids.get(&key).map(|id| (*index, *id))
        })
        .collect();
    (types, object_types)
}

fn collect_group_stats(
    objects: &[ObjectRecord],
    groups: &HashMap<i64, Option<String>>,
    owners: &HashMap<i64, &ObjectRecord>,
    active: &HashMap<i64, bool>,
    mut record_root: impl FnMut(&ObjectRecord),
) -> (BTreeMap<String, u64>, BTreeMap<String, u64>) {
    const RENDERABLE: [&str; 4] = [
        "UnityEngine.SpriteRenderer",
        "UnityEngine.LineRenderer",
        "UnityEngine.Rendering.Universal.Light2D",
        "UnityEngine.Tilemaps.Tilemap",
    ];

    let mut children: HashMap<i64, Vec<i64>> = HashMap::new();
    for object in objects {
        if let Some(parent) = object.parent {
            children.entry(parent).or_default().push(object.id);
        }
    }

    let mut has_render: HashMap<i64, bool> = HashMap::new();
    for object in objects.iter().rev() {
        let own = active.get(&object.id).copied().unwrap_or(false)
            && object
                .components
                .iter()
                .any(|component| RENDERABLE.contains(&component.type_name.as_str()));
        let child = children.get(&object.id).is_some_and(|ids| {
            ids.iter()
                .any(|id| has_render.get(id).copied().unwrap_or(false))
        });
        has_render.insert(object.id, own || child);
    }

    let mut group_counts = BTreeMap::new();
    let mut type_counts = BTreeMap::new();
    for object in objects {
        if !active.get(&object.id).copied().unwrap_or(false)
            || !has_render.get(&object.id).copied().unwrap_or(false)
        {
            continue;
        }
        let Some(Some(group)) = groups.get(&object.id) else {
            continue;
        };
        let parent_group = object
            .parent
            .and_then(|parent| groups.get(&parent))
            .and_then(Option::as_ref);
        if parent_group == Some(group) && owners.get(&object.id).is_none_or(|o| o.id != object.id) {
            continue;
        }
        *group_counts.entry(group.clone()).or_insert(0) += 1;
        record_root(object);
        *type_counts
            .entry(type_key(group, object, owners))
            .or_insert(0) += 1;
    }
    (group_counts, type_counts)
}

fn group_for(
    id: i64,
    by_id: &HashMap<i64, &ObjectRecord>,
    groups: &GroupRegistry,
    cache: &mut HashMap<i64, Option<String>>,
) -> Option<String> {
    if let Some(value) = cache.get(&id) {
        return value.clone();
    }
    let object = by_id.get(&id)?;
    let value = if matches!(object.category.as_str(), "ui" | "camera" | "overlay" | "fx") {
        None
    } else if object.player.is_some() || object.category == "player" {
        Some("players".to_owned())
    } else {
        let components: Vec<&str> = object
            .components
            .iter()
            .map(|component| component.type_name.as_str())
            .collect();
        let facts = ObjectFacts {
            player: object.player.is_some(),
            category: &object.category,
            base_name: &object.base_name,
            components: &components,
        };
        if let Some(group) = groups.classify_explicit(&facts) {
            Some(group.to_owned())
        } else {
            object
                .parent
                .and_then(|parent| group_for(parent, by_id, groups, cache))
                .or_else(|| Some(groups.fallback_group().to_owned()))
        }
    };
    cache.insert(id, value.clone());
    value
}

fn immortal_snail(run: &Value) -> bool {
    match run.get("runSettings") {
        Some(Value::Object(settings)) => settings
            .get("immortalsnail")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        Some(Value::Array(settings)) => settings.iter().any(|item| {
            item.as_array().is_some_and(|pair| {
                pair.first().and_then(Value::as_str) == Some("immortalsnail")
                    && pair.get(1).and_then(Value::as_bool) == Some(true)
            })
        }),
        _ => false,
    }
}

fn object_descendants(
    objects: &[ObjectRecord],
    roots: impl IntoIterator<Item = i64>,
) -> HashSet<i64> {
    let parents: HashMap<i64, Option<i64>> = objects
        .iter()
        .map(|object| (object.id, object.parent))
        .collect();
    let roots: HashSet<i64> = roots.into_iter().collect();
    let mut members = HashSet::new();
    for object in objects {
        let mut cursor = Some(object.id);
        let mut seen = HashSet::new();
        while let Some(id) = cursor {
            if !seen.insert(id) {
                break;
            }
            if roots.contains(&id) {
                members.insert(object.id);
                break;
            }
            cursor = parents.get(&id).copied().flatten();
        }
    }
    members
}

fn build_object_meta(
    objects: &[ObjectRecord],
    object_index: &HashMap<i64, u32>,
    world_objects: &HashSet<i64>,
    host_synced_objects: &HashSet<i64>,
) -> Vec<ObjectMeta> {
    objects
        .iter()
        .filter_map(|object| {
            let id = *object_index.get(&object.id)?;
            let parent = object
                .parent
                .and_then(|parent| object_index.get(&parent).copied());
            let observer = object
                .components
                .iter()
                .any(|component| component.type_name == "Observer")
                || normalize_type_name(&object.base_name) == "observer";
            Some(ObjectMeta {
                id,
                raw_id: object.id,
                parent,
                inactive_by: object.inactive_by.is_some(),
                other_player: object.player.is_some_and(|player| !player.local),
                observer,
                active_self: object.active_self.unwrap_or(object.active_in_hierarchy),
                net_synced: object.net_synced,
                world: object.category == "world",
                source_relevant: world_objects.contains(&object.id),
                host_synced: host_synced_objects.contains(&object.id),
                player_index: object.player.map(|player| player.index),
            })
        })
        .collect()
}

const LIQUID_TEXTURE_NAMES: [&str; 7] = [
    "WATERPLEASE",
    "algaewater",
    "oilplease",
    "WATERPLEASE",
    "WATERPLEASE",
    "magmaTex",
    "redsludge",
];

fn material_texture_by_name(material: Option<&Value>, name: &str) -> Option<String> {
    for property in material?.get("properties")?.as_object()?.values() {
        if property.get("type").and_then(Value::as_str) != Some("Texture") {
            continue;
        }
        let value = property.get("value")?;
        if value.get("name").and_then(Value::as_str) == Some(name) {
            return value.get("key")?.as_str().map(str::to_owned);
        }
    }
    None
}

fn load_liquid_image(export: &Export, png: &str, warnings: &mut Vec<String>) -> Option<Vec<u8>> {
    let bytes = match export.read_file(png) {
        Ok(bytes) => bytes,
        Err(ExportError::MissingFile(_)) => {
            warnings.push(format!("liquid texture {png} is missing"));
            return None;
        }
        Err(error) => {
            warnings.push(format!("liquid texture {png}: {error}"));
            return None;
        }
    };
    let image = match image::load_from_memory_with_format(&bytes, image::ImageFormat::Png) {
        Ok(image) => image.to_rgba8(),
        Err(error) => {
            warnings.push(format!("liquid texture {png}: {error}"));
            return None;
        }
    };
    Some(
        image::imageops::resize(&image, 256, 256, image::imageops::FilterType::Triangle).into_raw(),
    )
}

fn build_liquid_textures(
    export: &Export,
    liquids: &[Liquid],
    materials: &BTreeMap<String, Value>,
    warnings: &mut Vec<String>,
) -> Result<Option<LiquidTextures>, SceneError> {
    let textures = match &export.document().textures {
        Ok(textures) => Some(textures),
        Err(error) if error.is_missing() => None,
        Err(error) => return Err(error.into()),
    };
    if liquids.is_empty() {
        return Ok(None);
    }
    let texture_png = |key: &str| textures?.get(key)?.png.as_deref();
    // Liquids often share a texture (L4: one 770×514 PNG used three times); decode once.
    let mut decoded: HashMap<String, Option<Vec<u8>>> = HashMap::new();
    let mut load = |png: &str, warnings: &mut Vec<String>| {
        decoded
            .entry(png.to_owned())
            .or_insert_with(|| load_liquid_image(export, png, warnings))
            .clone()
    };
    let mut layers = Vec::with_capacity(9);
    for (index, liquid) in liquids.iter().enumerate().take(7) {
        let material = liquid.material.as_ref().and_then(|key| materials.get(key));
        let wanted = LIQUID_TEXTURE_NAMES[index];
        let key = material_texture_by_name(material, wanted);
        let mut texture = key
            .as_deref()
            .and_then(texture_png)
            .and_then(|png| load(png, warnings));
        if index == 5
            && let Some(pixels) = texture.as_mut()
            && let Some(tint) = liquid.start_color
            && tint != [1.0; 4]
        {
            for pixel in pixels.as_chunks_mut::<4>().0 {
                for (channel, scale) in pixel.iter_mut().zip(tint) {
                    *channel = (f32::from(*channel) * scale).round() as u8;
                }
            }
        }
        let pixels = texture.unwrap_or_else(|| {
            let color = liquid_color(export, liquid, warnings);
            let rgba = color.map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u8);
            image::RgbaImage::from_pixel(256, 256, image::Rgba(rgba)).into_raw()
        });
        layers.push(LiquidTexture { pixels });
    }
    layers.resize_with(7, || LiquidTexture {
        pixels: vec![255; 256 * 256 * 4],
    });
    let magma = liquids
        .get(5)
        .and_then(|liquid| materials.get(liquid.material.as_ref()?));
    // 149 sRGB decodes to the neutral 0.3 distortion value. White preserves full emission.
    for (name, fallback) in [("magmaPerlin", 149), ("magmaEmmisMap", 255)] {
        let pixels = material_texture_by_name(magma, name)
            .as_deref()
            .and_then(texture_png)
            .and_then(|png| load(png, warnings))
            .unwrap_or_else(|| vec![fallback; 256 * 256 * 4]);
        layers.push(LiquidTexture { pixels });
    }
    let mask = liquids
        .iter()
        .filter_map(|liquid| liquid.material.as_ref())
        .filter_map(|key| materials.get(key))
        .find_map(|material| material_texture_by_name(Some(material), "LIQUIDCIRCLE"))
        .and_then(|key| texture_png(&key))
        .and_then(|png| load(png, warnings))
        .unwrap_or_else(|| vec![255; 256 * 256 * 4]);
    Ok(Some(LiquidTextures {
        layers,
        mask: LiquidTexture { pixels: mask },
    }))
}

fn liquid_color(export: &Export, liquid: &Liquid, warnings: &mut Vec<String>) -> [f32; 4] {
    if let Some(swatch) = &liquid.swatch
        && let Ok(bytes) = export.read_file(swatch)
        && let Ok(image) = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
    {
        let image = image.to_rgba8();
        let mut rgb = [0.0f64; 3];
        let mut alpha_sum = 0.0f64;
        let mut alpha_count = 0u64;
        for pixel in image.pixels() {
            let alpha = f64::from(pixel[3]) / 255.0;
            if alpha <= 0.0 {
                continue;
            }
            for (slot, channel) in rgb.iter_mut().zip(pixel.0[..3].iter()) {
                *slot += f64::from(*channel) / 255.0 * alpha;
            }
            alpha_sum += alpha;
            alpha_count += 1;
        }
        if alpha_sum > 0.0 {
            return [
                (rgb[0] / alpha_sum) as f32,
                (rgb[1] / alpha_sum) as f32,
                (rgb[2] / alpha_sum) as f32,
                (alpha_sum / alpha_count as f64) as f32,
            ];
        }
        warnings.push(format!("liquid swatch {swatch} is fully transparent"));
    }
    liquid.start_color.unwrap_or([0.3, 0.5, 0.9, 0.8])
}

struct Atlas {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    entries: HashMap<String, AtlasEntry>,
}

#[derive(Clone, Copy)]
struct AtlasEntry {
    uv: [f32; 4],
    source_size: [u32; 2],
}

struct AtlasData {
    atlas: Atlas,
    sprites: HashMap<String, SpriteRef>,
    lines: HashMap<String, SpriteRef>,
}

fn build_atlas(
    export: &Export,
    sprites: &BTreeMap<String, SpriteInfo>,
    line_texture_keys: &BTreeSet<String>,
    warnings: &mut Vec<String>,
) -> Result<AtlasData, SceneError> {
    let mut images: BTreeMap<String, RgbaImage> = BTreeMap::new();
    let mut missing = 0usize;
    for info in sprites.values() {
        let Some(path) = &info.png else {
            continue;
        };
        if images.contains_key(path) {
            continue;
        }
        match export.read_file(path) {
            Ok(bytes) => {
                let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                    .map_err(|source| SceneError::Image {
                        path: path.clone(),
                        source,
                    })?
                    .to_rgba8();
                images.insert(path.clone(), image);
            }
            Err(ExportError::MissingFile(_)) => {
                missing += 1;
            }
            Err(error) => return Err(error.into()),
        }
    }
    if missing > 0 {
        warnings.push(format!("{missing} sprite PNGs are missing"));
    }

    let textures = export.document().textures.as_ref().ok();
    let mut line_sources: BTreeMap<String, String> = BTreeMap::new();
    for key in line_texture_keys {
        let Some(info) = textures.and_then(|textures| textures.get(key)) else {
            warnings.push(format!("line texture {key} is missing from textures.json"));
            continue;
        };
        let Some(path) = &info.png else {
            warnings.push(format!("line texture {key} has no PNG"));
            continue;
        };
        if let std::collections::btree_map::Entry::Vacant(entry) = images.entry(path.clone()) {
            match export.read_file(path) {
                Ok(bytes) => {
                    let image =
                        image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                            .map_err(|source| SceneError::Image {
                                path: path.clone(),
                                source,
                            })?
                            .to_rgba8();
                    entry.insert(image);
                }
                Err(ExportError::MissingFile(_)) => {
                    warnings.push(format!("line texture PNG {path} is missing"));
                    continue;
                }
                Err(error) => return Err(error.into()),
            }
        }
        line_sources.insert(key.clone(), path.clone());
    }

    let mut white = RgbaImage::new(1, 1);
    white.put_pixel(0, 0, image::Rgba([255, 255, 255, 255]));
    images.insert(WHITE_KEY.to_owned(), white);

    let atlas = pack_atlas(&images)?;
    let mut refs = HashMap::new();
    for (key, info) in sprites {
        let (Some(png), Some(png_rect), Some(entry)) = (
            info.png.as_ref(),
            info.png_rect,
            info.png.as_ref().and_then(|path| atlas.entries.get(path)),
        ) else {
            continue;
        };
        if info.pixels_per_unit <= 0.0 || png.is_empty() {
            continue;
        }
        let base_rect = info.texture_rect.unwrap_or(info.rect);
        let offset = if info.texture_rect.is_some() {
            info.texture_rect_offset.unwrap_or([0.0, 0.0])
        } else {
            [0.0, 0.0]
        };
        refs.insert(
            key.clone(),
            SpriteRef {
                uv: entry.uv,
                source_size: entry.source_size,
                rect: info.rect,
                base_rect,
                png_rect,
                offset,
                pivot: info.pivot,
                ppu: info.pixels_per_unit,
            },
        );
    }

    let mut line_refs = HashMap::new();
    for (key, path) in line_sources {
        let Some(entry) = atlas.entries.get(&path) else {
            continue;
        };
        let Some(image) = images.get(&path) else {
            continue;
        };
        line_refs.insert(
            key,
            SpriteRef {
                uv: entry.uv,
                source_size: entry.source_size,
                rect: [0.0, 0.0, image.width() as f32, image.height() as f32],
                base_rect: [0.0, 0.0, image.width() as f32, image.height() as f32],
                png_rect: [0.0, 0.0, image.width() as f32, image.height() as f32],
                offset: [0.0, 0.0],
                pivot: [0.0, 0.0],
                ppu: 8.0,
            },
        );
    }
    Ok(AtlasData {
        atlas,
        sprites: refs,
        lines: line_refs,
    })
}

fn pack_atlas(images: &BTreeMap<String, RgbaImage>) -> Result<Atlas, SceneError> {
    for size in ATLAS_SIZES {
        if let Some((entries, pixels)) = try_pack(size, images) {
            return Ok(Atlas {
                width: size,
                height: size,
                pixels,
                entries,
            });
        }
    }
    Err(SceneError::AtlasFull)
}

fn try_pack(
    size: u32,
    images: &BTreeMap<String, RgbaImage>,
) -> Option<(HashMap<String, AtlasEntry>, Vec<u8>)> {
    let mut ordered: Vec<(&String, &RgbaImage)> = images.iter().collect();
    ordered.sort_by_key(|(path, image)| (std::cmp::Reverse(image.height()), path.as_str()));

    let mut placements: Vec<(&String, &RgbaImage, u32, u32)> = Vec::new();
    let mut x = ATLAS_PAD;
    let mut y = ATLAS_PAD;
    let mut shelf_height = 0u32;
    for (path, image) in ordered {
        let width = image.width();
        let height = image.height();
        if width == 0
            || height == 0
            || width + ATLAS_PAD * 2 > size
            || height + ATLAS_PAD * 2 > size
        {
            return None;
        }
        if x + width + ATLAS_PAD > size {
            x = ATLAS_PAD;
            y += shelf_height + ATLAS_PAD;
            shelf_height = 0;
        }
        if y + height + ATLAS_PAD > size {
            return None;
        }
        placements.push((path, image, x, y));
        x += width + ATLAS_PAD;
        shelf_height = shelf_height.max(height);
    }

    let mut pixels = vec![0u8; (size as usize) * (size as usize) * 4];
    let mut entries = HashMap::new();
    for (path, image, px, py) in placements {
        let width = image.width();
        let height = image.height();
        for row in 0..height {
            let src = (row * width * 4) as usize;
            let dst = (((py + row) * size + px) * 4) as usize;
            pixels[dst..dst + width as usize * 4]
                .copy_from_slice(&image.as_raw()[src..src + width as usize * 4]);
        }
        let u0 = (px as f32 + 0.5) / size as f32;
        let u1 = ((px + width) as f32 - 0.5) / size as f32;
        let v_bottom = ((py + height) as f32 - 0.5) / size as f32;
        let v_top = (py as f32 + 0.5) / size as f32;
        entries.insert(
            path.clone(),
            AtlasEntry {
                uv: [u0, v_bottom, u1, v_top],
                source_size: [width, height],
            },
        );
    }
    Some((entries, pixels))
}

fn build_wwmr(
    export: &Export,
    world: &World,
    objects: &[ObjectRecord],
    sprites: &BTreeMap<String, SpriteInfo>,
    warnings: &mut Vec<String>,
) -> Result<Option<WwmrLight>, SceneError> {
    let anchor = world
        .camera
        .as_ref()
        .map(|camera| [camera.position[0], camera.position[1]])
        .unwrap_or([0.0, 0.0]);
    for object in objects {
        if !object.active_in_hierarchy
            || !OBJECT_CATEGORIES.contains(&object.category.as_str())
            || !object
                .components
                .iter()
                .any(|component| component.type_name == "WWMRLight")
        {
            continue;
        }
        for component in &object.components {
            if !component.type_name.ends_with("Light2D")
                || component.enabled == Some(false)
                || component.light_type.as_deref() != Some("Sprite")
            {
                continue;
            }
            let Some(cookie) = component.cookie_sprite.as_ref() else {
                continue;
            };
            let Some(info) = sprites.get(cookie) else {
                continue;
            };
            let Some(png) = info.png.as_ref() else {
                continue;
            };
            if info.pixels_per_unit <= 0.0 {
                continue;
            }
            let bytes = match export.read_file(png) {
                Ok(bytes) => bytes,
                Err(ExportError::MissingFile(_)) => {
                    warnings.push(format!("WWMRLight cookie {png} is missing"));
                    continue;
                }
                Err(error) => return Err(error.into()),
            };
            let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                .map_err(|source| SceneError::Image {
                    path: png.clone(),
                    source,
                })?
                .to_rgba8();
            let (width, height) = image.dimensions();
            if width == 0 || height == 0 {
                continue;
            }
            let base = info.texture_rect.unwrap_or(info.rect);
            let offset = if info.texture_rect.is_some() {
                info.texture_rect_offset.unwrap_or([0.0, 0.0])
            } else {
                [0.0, 0.0]
            };
            let png_rect = info.png_rect.unwrap_or(info.rect);
            let pivot = [
                info.pivot[0] - (offset[0] + png_rect[0] - base[0]),
                info.pivot[1] - (offset[1] + png_rect[1] - base[1]),
            ];
            let color = component.color.unwrap_or([1.0, 1.0, 1.0, 1.0]);
            let intensity = component.intensity.unwrap_or(1.0);
            let pivot_world = pivot.map(|pixel| pixel / info.pixels_per_unit);
            let origin = [
                anchor[0] * 0.74 - pivot_world[0],
                anchor[1] * 0.74 - pivot_world[1],
            ];
            return Ok(Some(WwmrLight {
                width,
                height,
                pixels: image.into_raw(),
                origin,
                per_point_origin: pivot_world.map(|axis| -axis),
                inv_size: [
                    info.pixels_per_unit / width as f32,
                    info.pixels_per_unit / height as f32,
                ],
                color: [
                    color[0] * intensity * color[3],
                    color[1] * intensity * color[3],
                    color[2] * intensity * color[3],
                ],
            }));
        }
    }
    Ok(None)
}

fn build_wallhole_sky(
    atlas: &Atlas,
    records: &[WallHoleRecord],
    ground: &[u8],
    ground_width: u32,
    ground_height: u32,
) -> (u32, u32, Vec<u8>) {
    let width = atlas.width;
    let height = atlas.height;
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let mut processed = HashSet::new();
    for record in records {
        let uv = record.hole.instance.uv;
        let x0 = (uv[0].min(uv[2]) * width as f32)
            .round()
            .clamp(0.0, width as f32) as u32;
        let y0 = (uv[1].min(uv[3]) * height as f32)
            .round()
            .clamp(0.0, height as f32) as u32;
        let x1 = (uv[0].max(uv[2]) * width as f32)
            .round()
            .clamp(0.0, width as f32) as u32;
        let y1 = (uv[1].max(uv[3]) * height as f32)
            .round()
            .clamp(0.0, height as f32) as u32;
        let sprite_width = x1.saturating_sub(x0);
        let sprite_height = y1.saturating_sub(y0);
        if sprite_width == 0 || sprite_height == 0 || !processed.insert((x0, y0, x1, y1)) {
            continue;
        }
        let mut alpha = vec![0u8; sprite_width as usize * sprite_height as usize];
        for y in 0..sprite_height {
            for x in 0..sprite_width {
                let source = ((y0 + y) * width + x0 + x) as usize * 4 + 3;
                alpha[(y * sprite_width + x) as usize] = atlas.pixels[source];
            }
        }
        let (centers, count) = blob_centers(&alpha, sprite_width, sprite_height);
        if count == 0 {
            continue;
        }
        for y in 0..sprite_height {
            for x in 0..sprite_width {
                let alpha = alpha[(y * sprite_width + x) as usize];
                if alpha == 0 {
                    continue;
                }
                let center = centers[(y * sprite_width + x) as usize];
                let ux = 0.5 + (x as f32 + 0.5 - center[0]) / 640.0;
                let uy = 0.5 - (y as f32 + 0.5 - center[1]) / 360.0;
                let color = wallhole_sky(
                    [ux, uy],
                    16.0 / 9.0,
                    record.hole.top,
                    record.hole.ground,
                    ground,
                    ground_width,
                    ground_height,
                );
                let index = ((y0 + y) * width + x0 + x) as usize * 4;
                pixels[index] = (color[0].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                pixels[index + 1] = (color[1].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                pixels[index + 2] = (color[2].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                pixels[index + 3] = alpha;
            }
        }
    }
    (width, height, pixels)
}

fn blob_centers(alpha: &[u8], width: u32, height: u32) -> (Vec<[f32; 2]>, usize) {
    const CELL: u32 = 8;
    let grid_width = width.div_ceil(CELL);
    let grid_height = height.div_ceil(CELL);
    let mut grid = vec![false; (grid_width * grid_height) as usize];
    for y in 0..height {
        for x in 0..width {
            if alpha[(y * width + x) as usize] > 0 {
                grid[((y / CELL) * grid_width + x / CELL) as usize] = true;
            }
        }
    }
    let mut labels = vec![-1i32; grid.len()];
    let mut centers = Vec::new();
    for sy in 0..grid_height {
        for sx in 0..grid_width {
            let start = (sy * grid_width + sx) as usize;
            if !grid[start] || labels[start] >= 0 {
                continue;
            }
            let label = centers.len() as i32;
            let mut stack = vec![(sx, sy)];
            labels[start] = label;
            let mut sum_x = 0.0f32;
            let mut sum_y = 0.0f32;
            let mut count = 0u32;
            while let Some((x, y)) = stack.pop() {
                sum_x += (x as f32 + 0.5) * CELL as f32;
                sum_y += (y as f32 + 0.5) * CELL as f32;
                count += 1;
                for (nx, ny) in [
                    (x.wrapping_sub(1), y),
                    (x + 1, y),
                    (x, y.wrapping_sub(1)),
                    (x, y + 1),
                ] {
                    if nx < grid_width && ny < grid_height {
                        let index = (ny * grid_width + nx) as usize;
                        if grid[index] && labels[index] < 0 {
                            labels[index] = label;
                            stack.push((nx, ny));
                        }
                    }
                }
            }
            centers.push([sum_x / count as f32, sum_y / count as f32]);
        }
    }
    let mut per_pixel = vec![[0.0f32; 2]; (width * height) as usize];
    for y in 0..height {
        for x in 0..width {
            let label = labels[((y / CELL) * grid_width + x / CELL) as usize];
            if label >= 0 {
                per_pixel[(y * width + x) as usize] = centers[label as usize];
            }
        }
    }
    (per_pixel, centers.len())
}

fn hash01(ix: i32, iy: i32) -> f32 {
    let a = (iy as u32) ^ 0x41C6_4E6D;
    let mut c = a.wrapping_mul(a.wrapping_add(ix as u32));
    c ^= c >> 5;
    c = c.wrapping_mul(0x27D4_EB2D);
    (c >> 8) as f32 / 16_777_216.0
}

fn value_noise(x: f32, y: f32, scale: f32) -> f32 {
    let px = x * scale;
    let py = y * scale;
    let ix = px.floor();
    let iy = py.floor();
    let fx0 = px - ix;
    let fy0 = py - iy;
    let fx = fx0 * fx0 * (3.0 - 2.0 * fx0);
    let fy = fy0 * fy0 * (3.0 - 2.0 * fy0);
    let ixi = ix as i32;
    let iyi = iy as i32;
    let v00 = hash01(ixi, iyi);
    let v10 = hash01(ixi + 1, iyi);
    let v01 = hash01(ixi, iyi + 1);
    let v11 = hash01(ixi + 1, iyi + 1);
    let bottom = v00 + (v10 - v00) * fx;
    let top = v01 + (v11 - v01) * fx;
    bottom + (top - bottom) * fy
}

fn wallhole_sky(
    [ux, uy]: [f32; 2],
    aspect: f32,
    top: [f32; 4],
    ground_color: [f32; 4],
    ground: &[u8],
    ground_width: u32,
    ground_height: u32,
) -> [f32; 3] {
    let weight = (1.0 - uy.clamp(0.0, 1.0)).powi(2);
    let mut color = [
        ground_color[0] + weight * (top[0] - ground_color[0]),
        ground_color[1] + weight * (top[1] - ground_color[1]),
        ground_color[2] + weight * (top[2] - ground_color[2]),
    ];
    let nx = ux;
    let ny = 1.0 - uy;
    let noise = value_noise(nx, ny, 37.5) * 0.125
        + value_noise(nx, ny, 18.75) * 0.25
        + value_noise(nx, ny, 9.375) * 0.5;
    let shaped = (noise * 0.64 - 0.217638) * 1.25 + 0.217638;
    for channel in &mut color {
        *channel += shaped * weight;
    }
    if ground_width > 0 && ground_height > 0 {
        let gx = (ux * ground_width as f32).clamp(0.0, ground_width as f32 - 1.0) as usize;
        let gy = (uy * ground_height as f32).clamp(0.0, ground_height as f32 - 1.0) as usize;
        let index = (gy * ground_width as usize + gx) * 4;
        let alpha = ground[index + 3] as f32 / 255.0;
        for channel in 0..3 {
            let value = ground[index + channel] as f32 / 255.0;
            color[channel] += (value - color[channel]) * alpha;
        }
    }
    let px = (ux * 2.0 - 1.0) * aspect + 0.7;
    let py = ((1.0 - uy) * 2.0 - 1.0) - 0.5;
    let t = (((px * px + py * py).sqrt() - 0.05) * 20.0).clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    [
        (1.0 + t * (color[0] - 1.0)).clamp(0.0, 1.0),
        (1.0 + t * (color[1] - 1.0)).clamp(0.0, 1.0),
        (1.0 + t * (color[2] - 1.0)).clamp(0.0, 1.0),
    ]
}

fn material_property<'a>(material: Option<&'a Value>, name: &str) -> Option<&'a Value> {
    material?.get("properties")?.get(name)?.get("value")
}

fn material_color(material: Option<&Value>, name: &str) -> Option<[f32; 4]> {
    material_property(material, name).and_then(color_from_value)
}

fn material_texture_key(material: Option<&Value>, name: &str) -> Option<String> {
    material_property(material, name)?
        .get("key")?
        .as_str()
        .map(str::to_owned)
}

fn load_wallhole_ground(
    export: &Export,
    key: Option<&str>,
    warnings: &mut Vec<String>,
) -> Result<(u32, u32, Vec<u8>), SceneError> {
    let transparent = (1, 1, vec![0, 0, 0, 0]);
    let Some(key) = key else {
        return Ok(transparent);
    };
    let textures = match &export.document().textures {
        Ok(textures) => textures,
        Err(error) if error.is_missing() => {
            warnings
                .push("textures.json is missing; wallhole sky uses no ground texture".to_owned());
            return Ok(transparent);
        }
        Err(error) => return Err(error.into()),
    };
    let Some(png) = textures.get(key).and_then(|info| info.png.as_ref()) else {
        warnings.push(format!(
            "wallhole ground texture {key} has no PNG; using a plain sky"
        ));
        return Ok(transparent);
    };
    let bytes = match export.read_file(png) {
        Ok(bytes) => bytes,
        Err(ExportError::MissingFile(_)) => {
            warnings.push(format!("wallhole ground texture {png} is missing"));
            return Ok(transparent);
        }
        Err(error) => return Err(error.into()),
    };
    let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .map_err(|source| SceneError::Image {
            path: png.clone(),
            source,
        })?
        .to_rgba8();
    Ok((image.width(), image.height(), image.into_raw()))
}

fn is_material_lit(materials: &BTreeMap<String, Value>, key: Option<&str>) -> bool {
    let Some(material) = key.and_then(|key| materials.get(key)) else {
        return true;
    };
    if let Some(info) = material.get("shader_info")
        && let Some(lit) = info.get("lit_2d").and_then(Value::as_bool)
    {
        return lit;
    }
    let shader = material.get("shader").and_then(Value::as_str).unwrap_or("");
    shader.contains("Lit") && !shader.contains("Unlit")
}

fn build_lighting(
    export: &Export,
    world: &World,
    objects: &[ObjectRecord],
    active: &HashMap<i64, bool>,
    object_types: &HashMap<u32, u32>,
    object_index: &HashMap<i64, u32>,
    warnings: &mut Vec<String>,
) -> Result<Option<Lighting>, SceneError> {
    let Some(render) = world.render.as_ref() else {
        return Ok(None);
    };
    let Some(falloff_key) = render.falloff_lookup.as_ref() else {
        warnings.push("render.falloff_lookup is missing; lighting is unavailable".to_owned());
        return Ok(None);
    };
    let textures = match &export.document().textures {
        Ok(textures) => textures,
        Err(error) if error.is_missing() => {
            warnings.push("textures.json is missing; lighting is unavailable".to_owned());
            return Ok(None);
        }
        Err(error) => return Err(error.into()),
    };
    let Some(info) = textures.get(falloff_key) else {
        warnings.push(format!(
            "texture {falloff_key} is missing from textures.json; lighting is unavailable"
        ));
        return Ok(None);
    };
    let Some(png) = info.png.as_ref() else {
        warnings.push(format!(
            "texture {falloff_key} has no PNG; lighting is unavailable"
        ));
        return Ok(None);
    };
    let bytes = match export.read_file(png) {
        Ok(bytes) => bytes,
        Err(ExportError::MissingFile(_)) => {
            warnings.push(format!(
                "falloff texture {png} is missing; lighting is unavailable"
            ));
            return Ok(None);
        }
        Err(error) => return Err(error.into()),
    };
    let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .map_err(|source| SceneError::Image {
            path: png.clone(),
            source,
        })?
        .to_rgba8();
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 {
        warnings.push("falloff lookup texture is empty; lighting is unavailable".to_owned());
        return Ok(None);
    }
    let mut falloff_pixels = Vec::with_capacity((width * height * 4) as usize);
    for row in (0..height).rev() {
        let start = (row * width * 4) as usize;
        falloff_pixels.extend_from_slice(&image.as_raw()[start..start + width as usize * 4]);
    }

    let mut ambient = [0.0f32; 3];
    let mut points = Vec::new();
    let mut by_layer = BTreeMap::<i64, Vec<PointLight>>::new();
    for object in objects {
        if !active.get(&object.id).copied().unwrap_or(false)
            || !OBJECT_CATEGORIES.contains(&object.category.as_str())
            || object
                .components
                .iter()
                .any(|component| component.type_name == "WWMRLight")
        {
            continue;
        }
        for component in &object.components {
            if !component.type_name.ends_with("Light2D") || component.enabled == Some(false) {
                continue;
            }
            let color = component.color.unwrap_or([1.0, 1.0, 1.0, 1.0]);
            let intensity = component.intensity.unwrap_or(1.0);
            let value = [
                color[0] * intensity * color[3],
                color[1] * intensity * color[3],
                color[2] * intensity * color[3],
            ];
            match component.light_type.as_deref() {
                Some("Global") => {
                    ambient[0] += value[0];
                    ambient[1] += value[1];
                    ambient[2] += value[2];
                }
                Some("Point") => {
                    let outer_radius = component.outer_radius.unwrap_or(0.0);
                    if outer_radius <= 0.0 {
                        continue;
                    }
                    let inner_radius = component
                        .inner_radius
                        .unwrap_or(0.0)
                        .min(outer_radius * 0.999);
                    let radians = object.euler_z.to_radians();
                    let direction = [-radians.sin(), radians.cos()];
                    let light = PointLight {
                        center: [object.position[0], object.position[1]],
                        outer_radius,
                        inner_radius,
                        color: [value[0], value[1], value[2], 1.0],
                        direction,
                        inner_angle: component.inner_angle.unwrap_or(0.0) / 360.0,
                        outer_angle: component.outer_angle.unwrap_or(360.0) / 360.0,
                        falloff: component.falloff_intensity.unwrap_or(0.5),
                        owner_id: object_index.get(&object.id).copied().unwrap_or(0),
                        type_id: object_index
                            .get(&object.id)
                            .and_then(|index| object_types.get(index).copied())
                            .unwrap_or(0),
                    };
                    points.push(light);
                    if component.volume_enabled
                        && let Some(volume) =
                            component.volume_intensity.filter(|value| *value > 0.0)
                    {
                        // Older exports lack the target list and used a final additive pass.
                        let layer = match &component.sorting_layers {
                            None => i64::MAX,
                            Some(ids) => {
                                let Some(value) = world
                                    .sorting_layers
                                    .iter()
                                    .filter(|layer| ids.contains(&layer.id))
                                    .map(|layer| layer.value)
                                    .max()
                                else {
                                    continue;
                                };
                                value
                            }
                        };
                        by_layer.entry(layer).or_default().push(PointLight {
                            color: [value[0] * volume, value[1] * volume, value[2] * volume, 1.0],
                            ..light
                        });
                    }
                }
                _ => {}
            }
        }
    }

    let mut volumes = Vec::new();
    let mut volume_groups = Vec::new();
    for (layer, members) in by_layer {
        let start = volumes.len() as u32;
        volumes.extend(members);
        volume_groups.push(VolumeGroup {
            layer,
            stage: VolumeStage::Above,
            sprite_offset: 0,
            lights: start..volumes.len() as u32,
        });
    }
    Ok(Some(Lighting {
        volume_groups,
        ambient,
        points,
        volumes,
        falloff_width: width,
        falloff_height: height,
        falloff_srgb: info.srgb,
        falloff_pixels,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visibility::{object_bits, type_bits};
    use cu_world_map_core::ViewSettings;

    const SYNTHETIC: &[u8] = include_bytes!("../../../fixtures/synthetic.cuwe.zip");

    #[test]
    fn descendant_collection_includes_visual_children_and_stops_on_cycles() {
        let object = |id, parent, category: &str, net_synced| ObjectRecord {
            id,
            name: String::new(),
            parent,
            base_name: String::new(),
            name_ref: None,
            category: category.to_owned(),
            active_self: None,
            active_in_hierarchy: true,
            player: None,
            inactive_by: None,
            net_synced,
            position: [0.0; 3],
            euler_z: 0.0,
            lossy_scale: [1.0; 3],
            components: Vec::new(),
        };
        let objects = [
            object(1, None, "world", true),
            object(2, Some(1), "scene", false),
            object(3, None, "world", false),
            object(4, Some(3), "scene", false),
            object(5, Some(6), "scene", false),
            object(6, Some(5), "scene", false),
        ];
        assert_eq!(object_descendants(&objects, [1]), HashSet::from([1, 2]));
    }

    #[test]
    fn wall_layers_draw_behind_later_objects_but_in_front_of_the_backdrop() {
        let sprite = |key, tie| SortedInstance {
            key,
            tie,
            instance: Instance::default(),
        };
        let below = [
            sprite((-1, 0), 1), // Back layer, even though its order is numerically higher.
            sprite((0, -9500), 2),
            sprite((0, -9000), 4), // Same order as the hole, but later in the tie break.
        ];
        let backgrounds = [sprite((0, -9999), 0)];
        let holes = [WallHoleRecord {
            key: (0, -9000),
            tie: 3,
            hole: WallHole::zeroed(),
        }];
        assert_eq!(below_wall_splits(&below, &backgrounds, &holes), [1, 2]);
        assert_eq!(below_wall_splits(&below, &[], &holes), [0, 2]);
        assert_eq!(below_wall_splits(&below, &backgrounds, &[]), [1, 1]);
        assert_eq!(below_wall_splits(&below, &[], &[]), [0, 0]);
    }

    #[test]
    fn flat_wallhole_tint_multiplies_before_srgb_conversion() {
        let hole = WallHole {
            instance: Instance {
                flags: FLAG_LIT,
                ..Instance::default()
            },
            tint: [0.5, 1.0, 0.25, 0.75],
            top: [0.5, 0.5, 0.0, 0.5],
            ..WallHole::zeroed()
        };
        let flat = hole.flat_instance();
        assert!((flat.color[0] - 0.050_876).abs() < 1e-6);
        assert!((flat.color[1] - 0.214_041).abs() < 1e-6);
        assert_eq!(flat.color[2], 0.0);
        assert_eq!(flat.color[3], 0.375);
        assert_eq!(flat.flags, FLAG_LIT);
    }

    #[test]
    fn builds_the_synthetic_scene() {
        let export = Export::open_zip(SYNTHETIC).expect("fixture opens");
        let scene = build_scene(&export, &GroupRegistry::embedded()).expect("scene builds");
        assert_eq!(scene.width, 128);
        assert_eq!(scene.height, 128);
        assert_eq!(scene.stats.block_instances, 11_265);
        assert_eq!(scene.stats.liquid_instances, 217);
        assert_eq!(scene.stats.object_instances, 4);
        assert_eq!(scene.stats.background_instances, 4);
        assert_eq!(scene.stats.tilemap_instances, 135);
        assert_eq!(scene.stats.chunks, 4);
        assert!(scene.stats.atlas_sprites >= 13);
        assert_eq!(scene.atlas_width, 512);
        assert!(scene.lighting.is_none());
        assert!(!scene.stats.lighting_available);
        assert_eq!(scene.backgrounds.len(), 4);
        assert!(scene.wallholes.is_none());
        assert!(scene.wwmr.is_none());
        assert!(!scene.below.is_empty());
        assert!(!scene.above.is_empty());
        assert_eq!(scene.stats.group_counts.get("players"), Some(&1));
        assert_eq!(scene.stats.group_counts.get("items"), Some(&1));
        assert_eq!(scene.stats.group_counts.get("background"), Some(&4));
        assert!(scene.stats.type_counts.contains_key("background/chunk"));
        assert!(scene.stats.type_counts.contains_key("players/experiment"));
        assert!(scene.stats.type_counts.keys().all(|key| key.contains('/')));
        assert!(scene.objects.iter().any(|object| object.raw_id == 1020));
        assert_eq!(scene.objects.len(), 29);

        let player = export
            .world()
            .player
            .as_ref()
            .and_then(|player| player.get("position"))
            .and_then(|position| position.as_array())
            .and_then(|position| {
                Some([
                    position.first()?.as_f64()? as f32,
                    position.get(1)?.as_f64()? as f32,
                ])
            })
            .expect("synthetic player position");
        let settings = ViewSettings::default();
        let picked = scene.pick.pick(
            player[0],
            player[1],
            &type_bits(&settings, &scene.types),
            &object_bits(
                &settings,
                &scene.objects,
                scene.observer_default_hidden,
                scene.client_export,
            ),
        );
        assert!(picked.block.is_some());
        assert!(
            picked
                .objects
                .iter()
                .any(|object| object.group == "players")
        );
    }

    /// The full-grid-scan implementation `settle_fluid` replaced; kept to pin parity.
    fn settle_fluid_reference(
        mut fluid: Vec<u8>,
        solid: &[bool],
        width: u32,
        height: u32,
    ) -> Vec<u8> {
        let width = width as usize;
        let height = height as usize;
        if width < 4 || height < 4 {
            return fluid;
        }
        let mut seed = 0x1234_5678u32;
        let mut quiet = 0u32;
        for _ in 0..600 {
            let mut moved = 0u32;
            let mut positions = Vec::new();
            for x in 1..width - 2 {
                for y in 1..height - 2 {
                    let index = x * height + y;
                    if fluid[index] != 0 {
                        positions.push((x, y));
                    }
                }
            }
            for (x, y) in positions {
                let index = x * height + y;
                let value = fluid[index];
                if value == 0 {
                    continue;
                }
                let below_index = index - 1;
                if fluid[below_index] == 0 && !solid[below_index] {
                    fluid[index] = 0;
                    fluid[below_index] = value;
                    moved += 1;
                    continue;
                }
                let right_index = (x + 1) * height + y;
                let left_index = (x - 1) * height + y;
                let right = fluid[right_index] == 0 && !solid[right_index];
                let left = fluid[left_index] == 0 && !solid[left_index];
                let target = if right && left {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    Some(if seed >> 31 != 0 {
                        right_index
                    } else {
                        left_index
                    })
                } else if right {
                    Some(right_index)
                } else if left {
                    Some(left_index)
                } else {
                    None
                };
                if let Some(target) = target {
                    fluid[target] = value;
                    fluid[index] = 0;
                }
            }
            quiet = if moved == 0 { quiet + 1 } else { 0 };
            if quiet >= 20 {
                break;
            }
        }
        fluid
    }

    #[test]
    fn settling_matches_full_scan_reference() {
        let (width, height) = (37usize, 29usize);
        let mut seed = 0x9e37_79b9u32;
        let mut random = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        // Sparse to dense solids and liquid, so falls, sloshing and blocked pools all occur.
        for (solid_pct, fluid_pct) in [(0, 10), (0, 60), (10, 40), (30, 30), (5, 80)] {
            for _ in 0..40 {
                let mut fluid = vec![0u8; width * height];
                let mut solid = vec![false; width * height];
                for index in 0..width * height {
                    let roll = random() % 100;
                    if roll < solid_pct {
                        solid[index] = true;
                    } else if roll < solid_pct + fluid_pct {
                        fluid[index] = (random() % 3 + 1) as u8;
                    }
                }
                assert_eq!(
                    settle_fluid(fluid.clone(), &solid, width as u32, height as u32),
                    settle_fluid_reference(fluid, &solid, width as u32, height as u32)
                );
            }
        }
    }

    #[test]
    fn settling_keeps_bottom_fluid() {
        let mut fluid = vec![0u8; 36];
        fluid[2 * 6 + 1] = 1;
        let settled = settle_fluid(fluid, &[false; 36], 6, 6);
        assert_eq!(settled[2 * 6], 1);
        assert_eq!(settled[2 * 6 + 1], 0);
    }
}
