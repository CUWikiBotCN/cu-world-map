use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::archive::ExportArchive;
use crate::error::ExportError;
use crate::model::{
    CameraState, Exporter, GameInfo, Layer, Manifest, RenderState, World, WorldSize,
};

/// Metadata shown by the viewer before any pixel is drawn.
#[derive(Debug, Clone, Serialize)]
pub struct ExportSummary {
    pub format: String,
    pub schema_version: u32,
    pub exporter: Exporter,
    pub game: GameInfo,
    pub created_utc: Option<String>,
    pub layer: Layer,
    pub size: WorldSize,
    pub camera: Option<CameraState>,
    pub counts: Counts,
    pub files: FileSummary,
    pub render: RenderSummary,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Counts {
    pub chunks: usize,
    pub chunk_width: u32,
    pub chunk_height: u32,
    pub objects: usize,
    pub tilemaps: usize,
    pub placements: usize,
    pub sprites: usize,
    pub sprite_pngs: usize,
    pub materials: usize,
    pub textures: usize,
    pub liquids: usize,
    pub liquid_cells: u64,
    pub solid_blocks: u64,
    pub palette_tiles: usize,
    pub tile_assets: usize,
    pub xform_extra: usize,
    pub block_damage: usize,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct FileSummary {
    pub count: usize,
    pub uncompressed_bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RenderSummary {
    pub has_render: bool,
    pub falloff_lookup: bool,
    pub post_processing: bool,
    pub view: bool,
    pub screen_passes: bool,
    pub extra_sprites: bool,
    pub notes: Vec<String>,
}

pub(crate) fn build_summary(
    archive: &ExportArchive,
    manifest: &Manifest,
    world: &World,
) -> ExportSummary {
    let mut warnings = manifest.warnings.clone();
    let mut counts = Counts {
        chunk_width: world.size.chunk_width,
        chunk_height: world.size.chunk_height,
        ..Counts::default()
    };

    let expected_cells = u64::from(world.size.width) * u64::from(world.size.height);

    if let Some(chunks) = read_json::<ChunksFile>(archive, "chunks.json", true, &mut warnings) {
        counts.chunks = chunks.chunks.len();
        if chunks.chunk_width != world.size.chunk_width
            || chunks.chunk_height != world.size.chunk_height
        {
            warnings.push(format!(
                "chunks.json says {}x{} chunks, world.json says {}x{}",
                chunks.chunk_width,
                chunks.chunk_height,
                world.size.chunk_width,
                world.size.chunk_height
            ));
        }
    }
    let expected_chunks = u64::from(world.size.chunk_width) * u64::from(world.size.chunk_height);
    if counts.chunks != 0 && counts.chunks as u64 != expected_chunks {
        warnings.push(format!(
            "chunks.json has {} chunks, expected {expected_chunks}",
            counts.chunks
        ));
    }

    if let Some(blocks) = read_bytes(archive, "blocks.u16le.bin", true, &mut warnings) {
        if blocks.len() as u64 == expected_cells * 2 {
            counts.solid_blocks = count_nonzero_u16(&blocks);
        } else {
            warnings.push(format!(
                "blocks.u16le.bin has {} bytes, expected {}",
                blocks.len(),
                expected_cells * 2
            ));
        }
    }

    if let Some(fluid) = read_bytes(archive, "fluid.u8.bin", true, &mut warnings) {
        if fluid.len() as u64 == expected_cells {
            counts.liquid_cells = fluid.iter().filter(|value| **value != 0).count() as u64;
        } else {
            warnings.push(format!(
                "fluid.u8.bin has {} bytes, expected {expected_cells}",
                fluid.len()
            ));
        }
    }

    if let Some(xform) = read_bytes(archive, "tile_xform.u8.bin", true, &mut warnings)
        && xform.len() as u64 != expected_cells
    {
        warnings.push(format!(
            "tile_xform.u8.bin has {} bytes, expected {expected_cells}",
            xform.len()
        ));
    }
    counts.xform_extra = count_jsonl(archive, "tile_xform_extra.jsonl", true, &mut warnings);

    if let Some(palette) = read_json::<PaletteFile>(archive, "palette.json", true, &mut warnings) {
        counts.palette_tiles = palette.tiles.len();
        counts.tile_assets = palette.tile_assets.len();
    }
    if let Some(liquids) = read_json::<LiquidsFile>(archive, "liquids.json", true, &mut warnings) {
        counts.liquids = liquids.liquids.len();
    }

    let sprites =
        read_json::<BTreeMap<String, SpriteEntry>>(archive, "sprites.json", true, &mut warnings);
    if let Some(sprites) = &sprites {
        counts.sprites = sprites.len();
        let pngs: BTreeSet<&str> = sprites
            .values()
            .filter_map(|sprite| sprite.png.as_deref())
            .collect();
        counts.sprite_pngs = pngs.iter().filter(|path| archive.contains(path)).count();
        let missing = pngs.len() - counts.sprite_pngs;
        if missing > 0 {
            warnings.push(format!(
                "{missing} sprite PNGs listed in sprites.json are missing"
            ));
        }
    }

    if let Some(materials) =
        read_json::<BTreeMap<String, Value>>(archive, "materials.json", true, &mut warnings)
    {
        counts.materials = materials.len();
    }

    if let Some(textures) =
        read_json::<BTreeMap<String, Value>>(archive, "textures.json", false, &mut warnings)
    {
        counts.textures = textures.len();
    }

    counts.objects = count_jsonl(archive, "objects.jsonl", true, &mut warnings);
    counts.tilemaps = count_jsonl(archive, "tilemaps.jsonl", true, &mut warnings);
    counts.placements = count_jsonl(archive, "placements.jsonl", true, &mut warnings);

    if let Some(damage) =
        read_json::<Vec<Value>>(archive, "overlays/block_damage.json", true, &mut warnings)
    {
        counts.block_damage = damage.len();
    }

    let mut file_summary = FileSummary {
        count: manifest.files.len(),
        uncompressed_bytes: 0,
    };
    let mut missing_files = 0usize;
    let mut size_mismatches = 0usize;
    for file in &manifest.files {
        file_summary.uncompressed_bytes =
            file_summary.uncompressed_bytes.saturating_add(file.bytes);
        match archive.entry_size(&file.path) {
            None => missing_files += 1,
            Some(size) if size != file.bytes => size_mismatches += 1,
            Some(_) => {}
        }
    }
    if missing_files > 0 {
        warnings.push(format!(
            "{missing_files} files listed in manifest.json are missing"
        ));
    }
    if size_mismatches > 0 {
        warnings.push(format!(
            "{size_mismatches} files have a size different from manifest.json"
        ));
    }

    let render = summarize_render(world.render.as_ref());

    ExportSummary {
        format: manifest.format.clone(),
        schema_version: manifest.schema_version,
        exporter: manifest.exporter.clone(),
        game: manifest.game.clone(),
        created_utc: manifest.created_utc.clone(),
        layer: world.layer.clone(),
        size: world.size.clone(),
        camera: world.camera.clone(),
        counts,
        files: file_summary,
        render,
        warnings: deduplicate(warnings),
    }
}

fn summarize_render(render: Option<&RenderState>) -> RenderSummary {
    let mut summary = RenderSummary {
        has_render: render.is_some(),
        ..RenderSummary::default()
    };
    let Some(render) = render else {
        summary.notes.push(
            "world.json has no render section; lighting and post effects need exporter 0.2.0 or later"
                .to_owned(),
        );
        return summary;
    };

    summary.falloff_lookup = render.falloff_lookup.is_some();
    summary.post_processing = render.post_processing.is_some();
    summary.view = render.view.is_some();
    summary.screen_passes = render.screen_passes.is_some();
    summary.extra_sprites = render.extra_sprites.is_some();

    if !summary.falloff_lookup {
        summary.notes.push(
            "render.falloff_lookup is missing; 2D light falloff cannot match the game".to_owned(),
        );
    }
    if !summary.post_processing {
        summary.notes.push(
            "render.post_processing is missing; biome grading cannot match the game".to_owned(),
        );
    }
    if !summary.screen_passes {
        summary.notes.push(
            "render.screen_passes is missing; posterization cannot match the game".to_owned(),
        );
    }
    summary
}

fn read_json<T: DeserializeOwned>(
    archive: &ExportArchive,
    path: &str,
    required: bool,
    warnings: &mut Vec<String>,
) -> Option<T> {
    match archive.read(path) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(value) => Some(value),
            Err(source) => {
                warnings.push(format!("invalid JSON in {path}: {source}"));
                None
            }
        },
        Err(ExportError::MissingFile(_)) => {
            if required {
                warnings.push(format!("missing required file: {path}"));
            }
            None
        }
        Err(error) => {
            warnings.push(format!("{path}: {error}"));
            None
        }
    }
}

fn read_bytes(
    archive: &ExportArchive,
    path: &str,
    required: bool,
    warnings: &mut Vec<String>,
) -> Option<Vec<u8>> {
    match archive.read(path) {
        Ok(bytes) => Some(bytes),
        Err(ExportError::MissingFile(_)) => {
            if required {
                warnings.push(format!("missing required file: {path}"));
            }
            None
        }
        Err(error) => {
            warnings.push(format!("{path}: {error}"));
            None
        }
    }
}

fn count_jsonl(
    archive: &ExportArchive,
    path: &str,
    required: bool,
    warnings: &mut Vec<String>,
) -> usize {
    read_bytes(archive, path, required, warnings).map_or(0, |bytes| {
        bytes
            .split(|byte| *byte == b'\n')
            .filter(|line| !line.iter().all(|byte| byte.is_ascii_whitespace()))
            .count()
    })
}

fn count_nonzero_u16(data: &[u8]) -> u64 {
    data.as_chunks::<2>()
        .0
        .iter()
        .filter(|pair| pair[0] != 0 || pair[1] != 0)
        .count() as u64
}

fn deduplicate(warnings: Vec<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    warnings
        .into_iter()
        .filter(|warning| seen.insert(warning.clone()))
        .collect()
}

#[derive(serde::Deserialize)]
struct ChunksFile {
    #[serde(default)]
    chunk_width: u32,
    #[serde(default)]
    chunk_height: u32,
    #[serde(default)]
    chunks: Vec<Value>,
}

#[derive(serde::Deserialize)]
struct PaletteFile {
    #[serde(default)]
    tiles: Vec<Value>,
    #[serde(default)]
    tile_assets: BTreeMap<String, Value>,
}

#[derive(serde::Deserialize)]
struct LiquidsFile {
    #[serde(default)]
    liquids: Vec<Value>,
}

#[derive(serde::Deserialize)]
struct SpriteEntry {
    #[serde(default)]
    png: Option<String>,
}
