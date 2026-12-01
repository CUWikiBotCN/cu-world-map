use std::collections::BTreeSet;

use serde::Serialize;

use crate::archive::ExportArchive;
use crate::document::{Document, DocumentError, MapSync, SummaryInputs, SyncFile, SyncRegion};
use crate::error::ExportError;
use crate::model::{CameraState, Exporter, GameInfo, Layer, Multiplayer, RenderState, WorldSize};

/// Metadata shown by the viewer before any pixel is drawn.
#[derive(Debug, Clone, Serialize)]
pub struct ExportSummary {
    pub names: Option<crate::ExportNames>,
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
    pub multiplayer: Option<Multiplayer>,
    pub sync: Option<SyncSummary>,
    pub has_mods: bool,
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

/// Sync metadata for the Inspector; the per-chunk timestamps stay in the document.
#[derive(Debug, Clone, Serialize)]
pub struct SyncSummary {
    pub role: String,
    pub sync_chunk_tiles: u32,
    pub grid: [u32; 2],
    pub log: String,
    pub region_now: SyncRegion,
    pub map_sync: Option<MapSyncSummary>,
}

impl From<&SyncFile> for SyncSummary {
    fn from(sync: &SyncFile) -> Self {
        Self {
            role: sync.role.clone(),
            sync_chunk_tiles: sync.sync_chunk_tiles,
            grid: sync.grid,
            log: sync.tiles.log.clone().unwrap_or_default(),
            region_now: sync.tiles.region_now,
            map_sync: sync.tiles.map_sync.as_ref().map(MapSyncSummary::from),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct MapSyncSummary {
    pub version: String,
    pub state: String,
    pub regions_requested: u32,
    pub chunks_received: u32,
    pub confirmed_chunks: usize,
    pub lookups_missing: Vec<String>,
}

impl From<&MapSync> for MapSyncSummary {
    fn from(map_sync: &MapSync) -> Self {
        Self {
            version: map_sync.version.clone(),
            state: map_sync.state.clone(),
            regions_requested: map_sync.regions_requested,
            chunks_received: map_sync.chunks_received,
            confirmed_chunks: map_sync
                .confirmed_seconds_ago
                .iter()
                .flatten()
                .flatten()
                .filter(|time| time.is_some())
                .count(),
            lookups_missing: map_sync.lookups_missing.clone(),
        }
    }
}

pub(crate) fn build_summary(
    archive: &ExportArchive,
    document: &Document,
    inputs: &SummaryInputs,
) -> ExportSummary {
    let manifest = &document.manifest;
    let world = &document.world;
    let mut warnings = manifest.warnings.clone();
    let mut counts = Counts {
        chunk_width: world.size.chunk_width,
        chunk_height: world.size.chunk_height,
        ..Counts::default()
    };

    let expected_cells = u64::from(world.size.width) * u64::from(world.size.height);

    if let Some(chunks) = entry(&inputs.chunks, "chunks.json", true, &mut warnings) {
        counts.chunks = chunks.chunks;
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
    counts.xform_extra = count(
        &inputs.extra_xforms,
        "tile_xform_extra.jsonl",
        true,
        &mut warnings,
    );

    if let Some(palette) = entry(&inputs.palette, "palette.json", true, &mut warnings) {
        counts.palette_tiles = palette.tiles;
        counts.tile_assets = palette.tile_assets;
    }
    counts.liquids = count(&inputs.liquids, "liquids.json", true, &mut warnings);

    if let Some(sprites) = entry(&inputs.sprites, "sprites.json", true, &mut warnings) {
        counts.sprites = sprites.sprites;
        counts.sprite_pngs = sprites.pngs;
        if sprites.missing_pngs > 0 {
            warnings.push(format!(
                "{} sprite PNGs listed in sprites.json are missing",
                sprites.missing_pngs
            ));
        }
    }

    if let Some(materials) = entry(&document.materials, "materials.json", true, &mut warnings) {
        counts.materials = materials.len();
    }

    counts.textures = count(&inputs.textures, "textures.json", false, &mut warnings);
    counts.objects = count(&inputs.objects, "objects.jsonl", true, &mut warnings);
    counts.tilemaps = count(&inputs.tilemaps, "tilemaps.jsonl", true, &mut warnings);
    counts.placements = count(&inputs.placements, "placements.jsonl", true, &mut warnings);
    counts.block_damage = count(
        &inputs.block_damage,
        "overlays/block_damage.json",
        true,
        &mut warnings,
    );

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
    let sync = entry(&document.sync, "sync.json", false, &mut warnings)
        .and_then(Option::as_ref)
        .map(SyncSummary::from);

    ExportSummary {
        format: manifest.format.clone(),
        schema_version: manifest.schema_version,
        exporter: manifest.exporter.clone(),
        game: manifest.game.clone(),
        created_utc: manifest.created_utc.clone(),
        names: world.names.clone(),
        layer: world.layer.clone(),
        size: world.size.clone(),
        camera: world.camera.clone(),
        counts,
        files: file_summary,
        render,
        multiplayer: world.multiplayer.clone(),
        sync,
        has_mods: archive.contains("mods.json"),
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

fn entry<'a, T>(
    result: &'a Result<T, DocumentError>,
    path: &str,
    required: bool,
    warnings: &mut Vec<String>,
) -> Option<&'a T> {
    match result {
        Ok(value) => Some(value),
        Err(DocumentError::Read(error)) => {
            warn_read(path, required, error, warnings);
            None
        }
        Err(error) => {
            warnings.push(error.to_string());
            None
        }
    }
}

fn count(
    result: &Result<usize, DocumentError>,
    path: &str,
    required: bool,
    warnings: &mut Vec<String>,
) -> usize {
    entry(result, path, required, warnings)
        .copied()
        .unwrap_or_default()
}

fn read_bytes(
    archive: &ExportArchive,
    path: &str,
    required: bool,
    warnings: &mut Vec<String>,
) -> Option<Vec<u8>> {
    match archive.read(path) {
        Ok(bytes) => Some(bytes),
        Err(error) => {
            warn_read(path, required, &error, warnings);
            None
        }
    }
}

fn warn_read(path: &str, required: bool, error: &ExportError, warnings: &mut Vec<String>) {
    if matches!(error, ExportError::MissingFile(_)) {
        if required {
            warnings.push(format!("missing required file: {path}"));
        }
    } else {
        warnings.push(format!("{path}: {error}"));
    }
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
