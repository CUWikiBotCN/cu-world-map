//! Worker transfer format shared by the two wasm instances.
//!
//! The header names independent JS-owned byte buffers. POD values use the wasm
//! layout, and chunk instances and pick buckets each share a contiguous buffer.

use std::borrow::Cow;
use std::collections::HashMap;
use std::mem::{size_of, size_of_val};
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use cu_world_map_render::bloom::BloomSettings;
use cu_world_map_render::grading::Grading;
use cu_world_map_render::pick::{PickIndex, PickObject};
use cu_world_map_render::scene::{
    ChunkInstances, Lighting, LiquidTexture, LiquidTextures, ObjectMeta, PostSettings, Scene,
    SceneStats, TypeMeta, WallHoles, WwmrLight,
};
use cu_world_map_render::sync_trust::{SyncGrid, SyncLayout};
use js_sys::{Array, Uint8Array};
use serde::{Deserialize, Serialize};
use wasm_bindgen::{JsCast, JsValue};

#[derive(Clone, Copy, Deserialize, Serialize)]
pub(crate) struct ViewerMetadata {
    pub focus: [f32; 2],
    pub chunk_size: u32,
    pub chunk_cols: u32,
    pub chunk_rows: u32,
}

#[derive(Deserialize, Serialize)]
struct Header<'a> {
    viewer: ViewerMetadata,
    width: u32,
    height: u32,
    half_width: f32,
    half_height: f32,
    background: [f32; 4],
    types: Cow<'a, [TypeMeta]>,
    objects: BufferId,
    search_roots: BufferId,
    client_export: bool,
    observer_default_hidden: bool,
    pick: PickHeader<'a>,
    atlas_width: u32,
    atlas_height: u32,
    atlas_pixels: BufferId,
    white_uv: [f32; 4],
    chunks: BufferId,
    chunk_instances: BufferId,
    backgrounds: BufferId,
    wallholes: Option<WallHolesHeader>,
    below: BufferId,
    host_synced: BufferId,
    below_wall_splits: [u32; 2],
    above: BufferId,
    block_sort: (i64, i64),
    liquid_sort: (i64, i64),
    lighting: Option<LightingHeader>,
    grading: Option<GradingHeader>,
    bloom: Option<BloomSettings>,
    wwmr: Option<WwmrHeader>,
    liquid_textures: Option<LiquidTexturesHeader>,
    post: PostSettings,
    stats: Cow<'a, SceneStats>,
    warnings: Cow<'a, [String]>,
}

pub(crate) fn pack(scene: &Scene, viewer: ViewerMetadata) -> Result<Array, JsValue> {
    let buffers = Buffers(Array::new());
    let Scene {
        width,
        height,
        half_width,
        half_height,
        background,
        types,
        objects,
        search_roots,
        client_export,
        observer_default_hidden,
        pick,
        atlas_width,
        atlas_height,
        atlas_pixels,
        sprite_regions: _,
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
    } = scene;
    let header = Header {
        viewer,
        width: *width,
        height: *height,
        half_width: *half_width,
        half_height: *half_height,
        background: *background,
        types: Cow::Borrowed(types),
        objects: buffers.write_rows(objects.iter().map(ObjectRow::from))?,
        search_roots: buffers.write(search_roots),
        client_export: *client_export,
        observer_default_hidden: *observer_default_hidden,
        pick: PickHeader::pack(pick, &buffers)?,
        atlas_width: *atlas_width,
        atlas_height: *atlas_height,
        atlas_pixels: buffers.write(atlas_pixels),
        white_uv: *white_uv,
        chunks: buffers.write_rows(chunks.iter().map(ChunkRow::from))?,
        chunk_instances: buffers
            .write_slices(chunks.iter().map(|chunk| chunk.instances.as_slice()))?,
        backgrounds: buffers.write(backgrounds),
        wallholes: wallholes
            .as_ref()
            .map(|value| WallHolesHeader::pack(value, &buffers)),
        below: buffers.write(below),
        host_synced: buffers.write(host_synced),
        below_wall_splits: *below_wall_splits,
        above: buffers.write(above),
        block_sort: *block_sort,
        liquid_sort: *liquid_sort,
        lighting: lighting
            .as_ref()
            .map(|value| LightingHeader::pack(value, &buffers)),
        grading: grading
            .as_ref()
            .map(|value| GradingHeader::pack(value, &buffers)),
        bloom: *bloom,
        wwmr: wwmr.as_ref().map(|value| WwmrHeader::pack(value, &buffers)),
        liquid_textures: liquid_textures
            .as_ref()
            .map(|value| LiquidTexturesHeader::pack(value, &buffers)),
        post: *post,
        stats: Cow::Borrowed(stats),
        warnings: Cow::Borrowed(warnings),
    };
    let serializer =
        serde_wasm_bindgen::Serializer::new().serialize_large_number_types_as_bigints(true);
    let header = header.serialize(&serializer)?;
    let parts = Array::new();
    parts.push(&header);
    parts.push(buffers.0.as_ref());
    Ok(parts)
}

pub(crate) fn unpack(header: JsValue, buffers: Array) -> Result<(Scene, ViewerMetadata), JsValue> {
    let header: Header<'static> = serde_wasm_bindgen::from_value(header)?;
    let buffers = Buffers(buffers);
    let mut instances = buffers.cursor(header.chunk_instances)?;
    let chunks = buffers
        .rows::<ChunkRow>(header.chunks)?
        .map(|row| row.unpack(&mut instances))
        .collect::<Result<_, _>>()?;
    instances.finish()?;
    let scene = Scene {
        width: header.width,
        height: header.height,
        half_width: header.half_width,
        half_height: header.half_height,
        background: header.background,
        types: header.types.into_owned(),
        search_roots: buffers.read(header.search_roots)?,
        objects: buffers
            .rows::<ObjectRow>(header.objects)?
            .map(ObjectMeta::from)
            .collect(),
        client_export: header.client_export,
        observer_default_hidden: header.observer_default_hidden,
        pick: Arc::new(header.pick.unpack(&buffers)?),
        atlas_width: header.atlas_width,
        atlas_height: header.atlas_height,
        atlas_pixels: buffers.read(header.atlas_pixels)?,
        sprite_regions: Default::default(),
        white_uv: header.white_uv,
        chunks,
        backgrounds: buffers.read(header.backgrounds)?,
        wallholes: header
            .wallholes
            .map(|value| value.unpack(&buffers))
            .transpose()?,
        below: buffers.read(header.below)?,
        host_synced: buffers.read(header.host_synced)?,
        below_wall_splits: header.below_wall_splits,
        above: buffers.read(header.above)?,
        block_sort: header.block_sort,
        liquid_sort: header.liquid_sort,
        lighting: header
            .lighting
            .map(|value| value.unpack(&buffers))
            .transpose()?,
        grading: header
            .grading
            .map(|value| value.unpack(&buffers))
            .transpose()?,
        bloom: header.bloom,
        wwmr: header
            .wwmr
            .map(|value| value.unpack(&buffers))
            .transpose()?,
        liquid_textures: header
            .liquid_textures
            .map(|value| value.unpack(&buffers))
            .transpose()?,
        post: header.post,
        stats: header.stats.into_owned(),
        warnings: header.warnings.into_owned(),
    };
    Ok((scene, header.viewer))
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ChunkRow {
    cx: i32,
    cy: i32,
    min: [f32; 2],
    max: [f32; 2],
    instance_count: u32,
    block_count: u32,
    liquid_below_count: u32,
    liquid_above_count: u32,
    liquid_count: u32,
}

impl From<&ChunkInstances> for ChunkRow {
    fn from(chunk: &ChunkInstances) -> Self {
        let ChunkInstances {
            cx,
            cy,
            min,
            max,
            instances,
            block_count,
            liquid_below_count,
            liquid_above_count,
            liquid_count,
        } = chunk;
        Self {
            cx: *cx,
            cy: *cy,
            min: *min,
            max: *max,
            instance_count: instances.len() as u32,
            block_count: *block_count,
            liquid_below_count: *liquid_below_count,
            liquid_above_count: *liquid_above_count,
            liquid_count: *liquid_count,
        }
    }
}

impl ChunkRow {
    fn unpack(self, instances: &mut BufferCursor) -> Result<ChunkInstances, JsValue> {
        Ok(ChunkInstances {
            cx: self.cx,
            cy: self.cy,
            min: self.min,
            max: self.max,
            instances: instances.read(self.instance_count as usize)?,
            block_count: self.block_count,
            liquid_below_count: self.liquid_below_count,
            liquid_above_count: self.liquid_above_count,
            liquid_count: self.liquid_count,
        })
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ObjectRow {
    raw_id: i64,
    player_index: i64,
    id: u32,
    parent: u32,
    inactive_by: u8,
    other_player: u8,
    observer: u8,
    active_self: u8,
    net_synced: u8,
    has_parent: u8,
    has_player_index: u8,
    world: u8,
    source_relevant: u8,
    host_synced: u8,
    _padding: [u8; 6],
}

impl From<&ObjectMeta> for ObjectRow {
    fn from(object: &ObjectMeta) -> Self {
        let ObjectMeta {
            id,
            raw_id,
            parent,
            inactive_by,
            other_player,
            observer,
            active_self,
            net_synced,
            world,
            source_relevant,
            host_synced,
            player_index,
        } = *object;
        Self {
            raw_id,
            player_index: player_index.unwrap_or_default(),
            id,
            parent: parent.unwrap_or_default(),
            inactive_by: inactive_by.into(),
            other_player: other_player.into(),
            observer: observer.into(),
            active_self: active_self.into(),
            net_synced: net_synced.into(),
            has_parent: parent.is_some().into(),
            has_player_index: player_index.is_some().into(),
            world: world.into(),
            source_relevant: source_relevant.into(),
            host_synced: host_synced.into(),
            _padding: [0; 6],
        }
    }
}

impl From<ObjectRow> for ObjectMeta {
    fn from(row: ObjectRow) -> Self {
        Self {
            id: row.id,
            raw_id: row.raw_id,
            parent: (row.has_parent != 0).then_some(row.parent),
            inactive_by: row.inactive_by != 0,
            other_player: row.other_player != 0,
            observer: row.observer != 0,
            active_self: row.active_self != 0,
            net_synced: row.net_synced != 0,
            world: row.world != 0,
            source_relevant: row.source_relevant != 0,
            host_synced: row.host_synced != 0,
            player_index: (row.has_player_index != 0).then_some(row.player_index),
        }
    }
}

#[derive(Deserialize, Serialize)]
struct PickHeader<'a> {
    width: u32,
    height: u32,
    half_width: f32,
    half_height: f32,
    chunk_size: u32,
    sync: Option<(SyncLayout, BufferId)>,
    blocks: BufferId,
    fluid: BufferId,
    block_names: Cow<'a, [String]>,
    liquid_names: Cow<'a, [String]>,
    objects: BufferId,
    strings: Vec<Cow<'a, str>>,
    bucket_rows: BufferId,
    bucket_indices: BufferId,
}

impl<'a> PickHeader<'a> {
    fn pack(pick: &'a PickIndex, buffers: &Buffers) -> Result<Self, JsValue> {
        let PickIndex {
            width,
            height,
            half_width,
            half_height,
            chunk_size,
            blocks,
            fluid,
            block_names,
            liquid_names,
            objects,
            buckets,
            sync,
        } = pick;
        let mut strings = StringTable::default();
        let objects = buffers.write_rows(
            objects
                .iter()
                .map(|object| PickRow::pack(object, &mut strings)),
        )?;
        let bucket_rows =
            buffers.write_rows(buckets.iter().map(|(&(cx, cy), indices)| BucketRow {
                cx,
                cy,
                count: indices.len() as u32,
            }))?;
        Ok(Self {
            width: *width,
            height: *height,
            half_width: *half_width,
            half_height: *half_height,
            chunk_size: *chunk_size,
            sync: sync
                .as_ref()
                .map(|grid| (grid.layout, buffers.write(&grid.cells))),
            blocks: buffers.write(blocks),
            fluid: buffers.write(fluid),
            block_names: Cow::Borrowed(block_names),
            liquid_names: Cow::Borrowed(liquid_names),
            objects,
            strings: strings.values,
            bucket_rows,
            bucket_indices: buffers.write_slices(buckets.values().map(Vec::as_slice))?,
        })
    }

    fn unpack(self, buffers: &Buffers) -> Result<PickIndex, JsValue> {
        let objects = buffers
            .rows::<PickRow>(self.objects)?
            .map(|row| row.unpack(&self.strings))
            .collect::<Result<_, _>>()?;
        let mut indices = buffers.cursor(self.bucket_indices)?;
        let buckets = buffers
            .rows::<BucketRow>(self.bucket_rows)?
            .map(|row| Ok(((row.cx, row.cy), indices.read(row.count as usize)?)))
            .collect::<Result<_, JsValue>>()?;
        indices.finish()?;
        Ok(PickIndex {
            width: self.width,
            height: self.height,
            half_width: self.half_width,
            half_height: self.half_height,
            chunk_size: self.chunk_size,
            sync: match self.sync {
                Some((layout, id)) => Some(SyncGrid {
                    layout,
                    cells: buffers.read(id)?,
                }),
                None => None,
            },
            blocks: buffers.read(self.blocks)?,
            fluid: buffers.read(self.fluid)?,
            block_names: self.block_names.into_owned(),
            liquid_names: self.liquid_names.into_owned(),
            objects,
            buckets,
        })
    }
}

#[derive(Default)]
struct StringTable<'a> {
    indices: HashMap<&'a str, u32>,
    values: Vec<Cow<'a, str>>,
}

impl<'a> StringTable<'a> {
    fn index(&mut self, text: &'a str) -> u32 {
        *self.indices.entry(text).or_insert_with(|| {
            let index = self.values.len() as u32;
            self.values.push(Cow::Borrowed(text));
            index
        })
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PickRow {
    raw_id: i64,
    key: [i64; 2],
    tie: u64,
    bounds: [f32; 4],
    id: u32,
    type_id: u32,
    strings: [u32; 4],
}

impl PickRow {
    fn pack<'a>(object: &'a PickObject, strings: &mut StringTable<'a>) -> Self {
        let PickObject {
            id,
            raw_id,
            name,
            base_name,
            group,
            type_key,
            type_id,
            bounds,
            key,
            tie,
        } = object;
        Self {
            raw_id: *raw_id,
            key: [key.0, key.1],
            tie: *tie,
            bounds: *bounds,
            id: *id,
            type_id: *type_id,
            strings: [name, base_name, group, type_key].map(|text| strings.index(text)),
        }
    }

    fn unpack(self, strings: &[Cow<'_, str>]) -> Result<PickObject, JsValue> {
        let string = |index: u32| {
            strings
                .get(index as usize)
                .map(ToString::to_string)
                .ok_or_else(|| error("Invalid scene pick string index"))
        };
        let [name, base_name, group, type_key] = self.strings;
        Ok(PickObject {
            id: self.id,
            raw_id: self.raw_id,
            name: string(name)?,
            base_name: string(base_name)?,
            group: string(group)?,
            type_key: string(type_key)?,
            type_id: self.type_id,
            bounds: self.bounds,
            key: (self.key[0], self.key[1]),
            tie: self.tie,
        })
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BucketRow {
    cx: i32,
    cy: i32,
    count: u32,
}

#[derive(Deserialize, Serialize)]
struct WallHolesHeader {
    ground_width: u32,
    ground_height: u32,
    ground_pixels: BufferId,
    sky_width: u32,
    sky_height: u32,
    sky_pixels: BufferId,
    holes: BufferId,
}

impl WallHolesHeader {
    fn pack(value: &WallHoles, buffers: &Buffers) -> Self {
        let WallHoles {
            ground_width,
            ground_height,
            ground_pixels,
            sky_width,
            sky_height,
            sky_pixels,
            holes,
        } = value;
        Self {
            ground_width: *ground_width,
            ground_height: *ground_height,
            ground_pixels: buffers.write(ground_pixels),
            sky_width: *sky_width,
            sky_height: *sky_height,
            sky_pixels: buffers.write(sky_pixels),
            holes: buffers.write(holes),
        }
    }

    fn unpack(self, buffers: &Buffers) -> Result<WallHoles, JsValue> {
        Ok(WallHoles {
            ground_width: self.ground_width,
            ground_height: self.ground_height,
            ground_pixels: buffers.read(self.ground_pixels)?,
            sky_width: self.sky_width,
            sky_height: self.sky_height,
            sky_pixels: buffers.read(self.sky_pixels)?,
            holes: buffers.read(self.holes)?,
        })
    }
}

#[derive(Deserialize, Serialize)]
struct LightingHeader {
    ambient: [f32; 3],
    points: BufferId,
    volumes: BufferId,
    volume_groups: Vec<cu_world_map_render::scene::VolumeGroup>,
    falloff_width: u32,
    falloff_height: u32,
    falloff_srgb: bool,
    falloff_pixels: BufferId,
}

impl LightingHeader {
    fn pack(value: &Lighting, buffers: &Buffers) -> Self {
        let Lighting {
            ambient,
            points,
            volumes,
            volume_groups,
            falloff_width,
            falloff_height,
            falloff_srgb,
            falloff_pixels,
        } = value;
        Self {
            ambient: *ambient,
            points: buffers.write(points),
            volumes: buffers.write(volumes),
            volume_groups: volume_groups.clone(),
            falloff_width: *falloff_width,
            falloff_height: *falloff_height,
            falloff_srgb: *falloff_srgb,
            falloff_pixels: buffers.write(falloff_pixels),
        }
    }

    fn unpack(self, buffers: &Buffers) -> Result<Lighting, JsValue> {
        Ok(Lighting {
            ambient: self.ambient,
            points: buffers.read(self.points)?,
            volumes: buffers.read(self.volumes)?,
            volume_groups: self.volume_groups,
            falloff_width: self.falloff_width,
            falloff_height: self.falloff_height,
            falloff_srgb: self.falloff_srgb,
            falloff_pixels: buffers.read(self.falloff_pixels)?,
        })
    }
}

#[derive(Deserialize, Serialize)]
struct GradingHeader {
    size: u32,
    pixels: BufferId,
    exposure: f32,
}

impl GradingHeader {
    fn pack(value: &Grading, buffers: &Buffers) -> Self {
        let Grading {
            size,
            pixels,
            exposure,
        } = value;
        Self {
            size: *size,
            pixels: buffers.write(pixels),
            exposure: *exposure,
        }
    }

    fn unpack(self, buffers: &Buffers) -> Result<Grading, JsValue> {
        Ok(Grading {
            size: self.size,
            pixels: buffers.read(self.pixels)?,
            exposure: self.exposure,
        })
    }
}

#[derive(Deserialize, Serialize)]
struct WwmrHeader {
    width: u32,
    height: u32,
    pixels: BufferId,
    origin: [f32; 2],
    per_point_origin: [f32; 2],
    inv_size: [f32; 2],
    color: [f32; 3],
}

impl WwmrHeader {
    fn pack(value: &WwmrLight, buffers: &Buffers) -> Self {
        let WwmrLight {
            width,
            height,
            pixels,
            origin,
            per_point_origin,
            inv_size,
            color,
        } = value;
        Self {
            width: *width,
            height: *height,
            pixels: buffers.write(pixels),
            origin: *origin,
            per_point_origin: *per_point_origin,
            inv_size: *inv_size,
            color: *color,
        }
    }

    fn unpack(self, buffers: &Buffers) -> Result<WwmrLight, JsValue> {
        Ok(WwmrLight {
            width: self.width,
            height: self.height,
            pixels: buffers.read(self.pixels)?,
            origin: self.origin,
            per_point_origin: self.per_point_origin,
            inv_size: self.inv_size,
            color: self.color,
        })
    }
}

#[derive(Deserialize, Serialize)]
struct LiquidTexturesHeader {
    layers: Vec<BufferId>,
    mask: BufferId,
}

impl LiquidTexturesHeader {
    fn pack(value: &LiquidTextures, buffers: &Buffers) -> Self {
        let LiquidTextures { layers, mask } = value;
        let write = |LiquidTexture { pixels }: &LiquidTexture| buffers.write(pixels);
        Self {
            layers: layers.iter().map(write).collect(),
            mask: write(mask),
        }
    }

    fn unpack(self, buffers: &Buffers) -> Result<LiquidTextures, JsValue> {
        let read = |id| {
            Ok(LiquidTexture {
                pixels: buffers.read(id)?,
            })
        };
        Ok(LiquidTextures {
            layers: self
                .layers
                .into_iter()
                .map(read)
                .collect::<Result<_, JsValue>>()?,
            mask: read(self.mask)?,
        })
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(transparent)]
struct BufferId(u32);

// Batches bound the Rust scratch space when converting records to and from POD rows.
const ROW_BATCH: usize = 128;

struct Buffers(Array);

impl Buffers {
    fn push(&self, data: Uint8Array) -> BufferId {
        BufferId(self.0.push(data.as_ref()) - 1)
    }

    fn get(&self, id: BufferId) -> Result<Uint8Array, JsValue> {
        self.0
            .get(id.0)
            .dyn_into()
            .map_err(|_| error("Invalid scene buffer reference"))
    }

    fn cursor(&self, id: BufferId) -> Result<BufferCursor, JsValue> {
        Ok(BufferCursor::new(self.get(id)?))
    }

    fn write<T: Pod>(&self, data: &[T]) -> BufferId {
        self.push(Uint8Array::new_from_slice(bytemuck::cast_slice(data)))
    }

    fn write_slices<'a, T: Pod>(
        &self,
        parts: impl Iterator<Item = &'a [T]> + Clone,
    ) -> Result<BufferId, JsValue> {
        let length = parts
            .clone()
            .map(size_of_val)
            .try_fold(0, usize::checked_add)
            .and_then(|bytes| u32::try_from(bytes).ok())
            .ok_or_else(|| error("Scene buffer is too large"))?;
        let mut cursor = BufferCursor::new(Uint8Array::new_with_length(length));
        for part in parts {
            cursor.write(part)?;
        }
        Ok(self.push(cursor.data))
    }

    fn write_rows<T: Pod>(
        &self,
        mut rows: impl ExactSizeIterator<Item = T>,
    ) -> Result<BufferId, JsValue> {
        let length = byte_len::<T>(rows.len())?;
        let mut cursor = BufferCursor::new(Uint8Array::new_with_length(length));
        let mut batch = [T::zeroed(); ROW_BATCH];
        while rows.len() != 0 {
            let count = rows.len().min(ROW_BATCH);
            let batch = &mut batch[..count];
            for (slot, row) in batch.iter_mut().zip(rows.by_ref()) {
                *slot = row;
            }
            cursor.write(batch)?;
        }
        Ok(self.push(cursor.data))
    }

    fn read<T: Pod>(&self, id: BufferId) -> Result<Vec<T>, JsValue> {
        let data = self.get(id)?;
        copy_vec(&data, value_count::<T>(data.length())?)
    }

    fn rows<T: Pod>(&self, id: BufferId) -> Result<impl ExactSizeIterator<Item = T>, JsValue> {
        let data = self.get(id)?;
        let count = value_count::<T>(data.length())?;
        let mut batch = [T::zeroed(); ROW_BATCH];
        Ok((0..count).map(move |index| {
            let slot = index % ROW_BATCH;
            if slot == 0 {
                let len = (count - index).min(ROW_BATCH);
                let start = (index * size_of::<T>()) as u32;
                let end = ((index + len) * size_of::<T>()) as u32;
                data.subarray(start, end)
                    .copy_to(bytemuck::cast_slice_mut(&mut batch[..len]));
            }
            batch[slot]
        }))
    }
}

struct BufferCursor {
    data: Uint8Array,
    offset: u32,
    length: u32,
}

impl BufferCursor {
    fn new(data: Uint8Array) -> Self {
        let length = data.length();
        Self {
            data,
            offset: 0,
            length,
        }
    }

    fn take(&mut self, length: u32) -> Result<Uint8Array, JsValue> {
        let end = self
            .offset
            .checked_add(length)
            .filter(|end| *end <= self.length)
            .ok_or_else(|| error("Truncated scene buffer"))?;
        let data = self.data.subarray(self.offset, end);
        self.offset = end;
        Ok(data)
    }

    fn write<T: Pod>(&mut self, data: &[T]) -> Result<(), JsValue> {
        let bytes = bytemuck::cast_slice(data);
        if !bytes.is_empty() {
            self.take(bytes.len() as u32)?.copy_from(bytes);
        }
        Ok(())
    }

    fn read<T: Pod>(&mut self, count: usize) -> Result<Vec<T>, JsValue> {
        if count == 0 {
            return Ok(Vec::new());
        }
        copy_vec(&self.take(byte_len::<T>(count)?)?, count)
    }

    fn finish(self) -> Result<(), JsValue> {
        if self.offset != self.length {
            return Err(error("Unexpected trailing bytes in scene buffer"));
        }
        Ok(())
    }
}

fn byte_len<T>(count: usize) -> Result<u32, JsValue> {
    count
        .checked_mul(size_of::<T>())
        .and_then(|bytes| u32::try_from(bytes).ok())
        .ok_or_else(|| error("Scene buffer is too large"))
}

fn value_count<T>(bytes: u32) -> Result<usize, JsValue> {
    let bytes = bytes as usize;
    if !bytes.is_multiple_of(size_of::<T>()) {
        return Err(error("Invalid scene buffer length"));
    }
    Ok(bytes / size_of::<T>())
}

fn copy_vec<T: Pod>(source: &Uint8Array, count: usize) -> Result<Vec<T>, JsValue> {
    let mut data = Vec::<T>::new();
    data.try_reserve_exact(count)
        .map_err(|_| error("Unable to allocate scene buffer"))?;
    if count != 0 {
        // SAFETY: The vector has space for count values. The copy initializes
        // all their bytes before set_len, and every bit pattern is valid for T.
        unsafe {
            let bytes =
                std::slice::from_raw_parts_mut(data.as_mut_ptr().cast(), count * size_of::<T>());
            source.copy_to_uninit(bytes);
            data.set_len(count);
        }
    }
    Ok(data)
}

fn error(message: &str) -> JsValue {
    JsValue::from_str(message)
}
