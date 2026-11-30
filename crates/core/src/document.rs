//! The parsed metadata for one opened CUWE export.

mod tables;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::sync::Arc;

use serde::de::{DeserializeOwned, IgnoredAny, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::{ExportArchive, ExportError, Manifest, World};

pub use tables::*;

/// Metadata shared by the export summary and scene builder.
/// Errors in scene inputs are kept here until the consumer needs that input.
#[derive(Debug)]
pub struct Document {
    pub manifest: Manifest,
    pub world: World,
    pub block_sorting: Option<Sorting>,
    pub palette: Result<PaletteFile, DocumentError>,
    pub chunks: Result<ChunksFile, DocumentError>,
    pub liquids: Result<LiquidsFile, DocumentError>,
    pub sprites: Result<BTreeMap<String, SpriteInfo>, DocumentError>,
    pub materials: Result<BTreeMap<String, Value>, DocumentError>,
    pub textures: Result<BTreeMap<String, TextureInfo>, DocumentError>,
    pub objects: Result<Vec<ObjectRecord>, DocumentError>,
    pub tilemaps: Result<Vec<TilemapRecord>, DocumentError>,
    pub extra_xforms: Result<HashMap<(i32, i32), [f32; 16]>, DocumentError>,
    pub mods: Result<Option<ModsFile>, DocumentError>,
    pub sync: Result<Option<SyncFile>, DocumentError>,
}

/// A read or decoding error stored for a deferred document consumer.
#[derive(Debug, Clone, thiserror::Error)]
pub enum DocumentError {
    #[error(transparent)]
    Read(Arc<ExportError>),
    #[error("invalid JSON in {path}: {source}")]
    Json {
        path: &'static str,
        source: Arc<serde_json::Error>,
    },
    #[error("invalid JSONL in {path} line {line}: {source}")]
    JsonLine {
        path: &'static str,
        line: usize,
        source: Arc<serde_json::Error>,
    },
}

impl DocumentError {
    pub fn is_missing(&self) -> bool {
        matches!(self, Self::Read(error) if matches!(error.as_ref(), ExportError::MissingFile(_)))
    }

    fn json(path: &'static str, source: serde_json::Error) -> Self {
        Self::Json {
            path,
            source: Arc::new(source),
        }
    }
}

// The summary has historically accepted some entries the scene cannot render.
// Only these projections are needed alongside the document to build a summary.
pub(crate) struct SummaryInputs {
    pub chunks: Result<ChunkCounts, DocumentError>,
    pub palette: Result<PaletteCounts, DocumentError>,
    pub liquids: Result<usize, DocumentError>,
    pub sprites: Result<SpriteCounts, DocumentError>,
    pub textures: Result<usize, DocumentError>,
    pub objects: Result<usize, DocumentError>,
    pub tilemaps: Result<usize, DocumentError>,
    pub extra_xforms: Result<usize, DocumentError>,
    pub placements: Result<usize, DocumentError>,
    pub block_damage: Result<usize, DocumentError>,
}

impl Document {
    pub(crate) fn load(archive: &ExportArchive) -> Result<(Self, SummaryInputs), ExportError> {
        let manifest: Manifest = decode_json(archive, "manifest.json")?;
        if manifest.format != "cuwe" {
            return Err(ExportError::Format(format!(
                "manifest format is {:?}, expected \"cuwe\"",
                manifest.format
            )));
        }
        if manifest.schema_version != 1 {
            return Err(ExportError::Format(format!(
                "unsupported schema version {}; this viewer reads version 1",
                manifest.schema_version
            )));
        }

        let world: World = decode_json(archive, "world.json")?;
        if world.size.width == 0 || world.size.height == 0 {
            return Err(ExportError::Format(
                "world.json describes an empty world".to_owned(),
            ));
        }
        if world.size.chunk_size == 0 {
            return Err(ExportError::Format(
                "world.json has chunk_size 0".to_owned(),
            ));
        }
        let block_sorting = world
            .world_tilemap
            .get("renderer")
            .and_then(|renderer| renderer.get("sorting"))
            .and_then(|sorting| Sorting::deserialize(sorting).ok());

        let (palette, palette_counts) = read_projected(archive, "palette.json", |value| {
            PaletteCounts::deserialize(value)
        });
        let (chunks, chunk_counts) = read_projected(archive, "chunks.json", |value| {
            ChunkCounts::deserialize(value)
        });
        let (liquids, liquid_count) = read_projected(archive, "liquids.json", |value| {
            LiquidCount::deserialize(value).map(|count| count.liquids)
        });
        let (sprites, sprite_counts) = read_projected(archive, "sprites.json", |value| {
            project_sprites(archive, value)
        });
        let (textures, texture_count) =
            read_projected(archive, "textures.json", |value| count_keys(value));
        let materials = read_json(archive, "materials.json");

        let (objects, object_count) = read_jsonl(archive, "objects.jsonl", Vec::push);
        let (tilemaps, tilemap_count) = read_jsonl(archive, "tilemaps.jsonl", Vec::push);
        let (extra_xforms, extra_xform_count) = read_jsonl(
            archive,
            "tile_xform_extra.jsonl",
            |records: &mut HashMap<_, _>, record: ExtraXform| {
                records.insert((record.x, record.y), record.m);
            },
        );
        let placement_count = read_entry(archive, "placements.jsonl")
            .map(|bytes| nonblank_lines(&bytes).count())
            .map_err(|error| DocumentError::Read(Arc::new(error)));
        let block_damage_count = read_json::<Vec<Value>>(archive, "overlays/block_damage.json")
            .map(|damage| damage.len());

        Ok((
            Self {
                manifest,
                world,
                block_sorting,
                palette,
                chunks,
                liquids,
                sprites,
                materials,
                textures,
                objects,
                tilemaps,
                extra_xforms,
                mods: read_optional(archive, "mods.json"),
                sync: read_optional(archive, "sync.json"),
            },
            SummaryInputs {
                chunks: chunk_counts,
                palette: palette_counts,
                liquids: liquid_count,
                sprites: sprite_counts,
                textures: texture_count,
                objects: object_count,
                tilemaps: tilemap_count,
                extra_xforms: extra_xform_count,
                placements: placement_count,
                block_damage: block_damage_count,
            },
        ))
    }
}

fn read_entry(archive: &ExportArchive, path: &'static str) -> Result<Vec<u8>, ExportError> {
    let bytes = archive.read_uncached(path)?;
    #[cfg(test)]
    FILE_PASSES.with_borrow_mut(|passes| *passes.entry(path).or_default() += 1);
    Ok(bytes)
}

fn decode_json<T: DeserializeOwned>(
    archive: &ExportArchive,
    path: &'static str,
) -> Result<T, ExportError> {
    let bytes = read_entry(archive, path)?;
    serde_json::from_slice(&bytes).map_err(|source| ExportError::Json {
        path: path.to_owned(),
        source,
    })
}

fn read_json<T: DeserializeOwned>(
    archive: &ExportArchive,
    path: &'static str,
) -> Result<T, DocumentError> {
    decode_json(archive, path).map_err(|error| match error {
        ExportError::Json { source, .. } => DocumentError::json(path, source),
        error => DocumentError::Read(Arc::new(error)),
    })
}

fn read_optional<T: DeserializeOwned>(
    archive: &ExportArchive,
    path: &'static str,
) -> Result<Option<T>, DocumentError> {
    match read_json(archive, path) {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.is_missing() => Ok(None),
        Err(error) => Err(error),
    }
}

fn read_projected<T: DeserializeOwned, P>(
    archive: &ExportArchive,
    path: &'static str,
    project: impl FnOnce(&Value) -> serde_json::Result<P>,
) -> (Result<T, DocumentError>, Result<P, DocumentError>) {
    let value = match read_json(archive, path) {
        Ok(value) => value,
        Err(error) => return (Err(error.clone()), Err(error)),
    };
    let projection = project(&value).map_err(|source| DocumentError::json(path, source));
    let typed = serde_json::from_value(value).map_err(|source| DocumentError::json(path, source));
    (typed, projection)
}

fn nonblank_lines(bytes: &[u8]) -> impl Iterator<Item = (usize, &[u8])> {
    bytes
        .split(|byte| *byte == b'\n')
        .enumerate()
        .filter(|(_, line)| !line.iter().all(u8::is_ascii_whitespace))
}

fn read_jsonl<T: DeserializeOwned, C: Default>(
    archive: &ExportArchive,
    path: &'static str,
    mut push: impl FnMut(&mut C, T),
) -> (Result<C, DocumentError>, Result<usize, DocumentError>) {
    let bytes = match read_entry(archive, path) {
        Ok(bytes) => bytes,
        Err(error) => {
            let error = DocumentError::Read(Arc::new(error));
            return (Err(error.clone()), Err(error));
        }
    };
    let mut records = Ok(C::default());
    let mut count = 0;
    for (index, line) in nonblank_lines(&bytes) {
        // The summary includes every nonblank row, even after the first bad row.
        count += 1;
        if let Ok(rows) = &mut records {
            match serde_json::from_slice(line) {
                Ok(record) => push(rows, record),
                Err(source) => {
                    records = Err(DocumentError::JsonLine {
                        path,
                        line: index + 1,
                        source: Arc::new(source),
                    });
                }
            }
        }
    }
    (records, Ok(count))
}

#[derive(Deserialize)]
struct ExtraXform {
    x: i32,
    y: i32,
    m: [f32; 16],
}

#[derive(Deserialize)]
#[serde(rename = "ChunksFile")]
pub(crate) struct ChunkCounts {
    #[serde(default)]
    pub chunk_width: u32,
    #[serde(default)]
    pub chunk_height: u32,
    #[serde(default, deserialize_with = "count_array")]
    pub chunks: usize,
}

#[derive(Deserialize)]
#[serde(rename = "PaletteFile")]
pub(crate) struct PaletteCounts {
    #[serde(default, deserialize_with = "count_array")]
    pub tiles: usize,
    #[serde(default, deserialize_with = "count_keys")]
    pub tile_assets: usize,
}

#[derive(Deserialize)]
#[serde(rename = "LiquidsFile")]
struct LiquidCount {
    #[serde(default, deserialize_with = "count_array")]
    liquids: usize,
}

pub(crate) struct SpriteCounts {
    pub sprites: usize,
    pub pngs: usize,
    pub missing_pngs: usize,
}

fn project_sprites(archive: &ExportArchive, value: &Value) -> serde_json::Result<SpriteCounts> {
    #[derive(Deserialize)]
    #[serde(rename = "SpriteEntry")]
    struct PngRef<'a> {
        #[serde(default, borrow)]
        png: Option<&'a str>,
    }

    let sprites = BTreeMap::<&str, PngRef<'_>>::deserialize(value)?;
    let pngs: BTreeSet<_> = sprites.values().filter_map(|sprite| sprite.png).collect();
    let present = pngs.iter().filter(|path| archive.contains(path)).count();
    Ok(SpriteCounts {
        sprites: sprites.len(),
        pngs: present,
        missing_pngs: pngs.len() - present,
    })
}

fn count_array<'de, D: Deserializer<'de>>(deserializer: D) -> Result<usize, D::Error> {
    Vec::<IgnoredAny>::deserialize(deserializer).map(|values| values.len())
}

fn count_keys<'de, D: Deserializer<'de>>(deserializer: D) -> Result<usize, D::Error> {
    struct CountKeys;

    impl<'de> Visitor<'de> for CountKeys {
        type Value = usize;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("a map")
        }

        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<usize, M::Error> {
            let mut count = 0;
            while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {
                count += 1;
            }
            Ok(count)
        }
    }

    deserializer.deserialize_map(CountKeys)
}

#[cfg(test)]
std::thread_local! {
    static FILE_PASSES: std::cell::RefCell<BTreeMap<&'static str, usize>> =
        const { std::cell::RefCell::new(BTreeMap::new()) };
}

#[cfg(test)]
pub(crate) fn take_file_passes() -> BTreeMap<&'static str, usize> {
    FILE_PASSES.with_borrow_mut(std::mem::take)
}
