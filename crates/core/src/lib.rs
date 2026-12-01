//! Reading and validating CUWE exports.
//!
//! The viewer keeps the archive in memory and reads files on demand. Parsed
//! metadata is exposed to the UI, while the raw files stay available for the
//! renderer.

mod archive;
pub mod document;
mod error;
mod groups;
mod model;
mod settings;
mod summary;

#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

pub use archive::ExportArchive;
pub use error::ExportError;
pub use groups::{
    DEFAULT_GROUP_CONFIG, GROUP_CONFIG_VERSION, GroupConfig, GroupConfigError, GroupDef,
    GroupRegistry, GroupRule, ObjectFacts, RuleWhen, normalize_type_name,
};
pub use model::*;
pub use settings::{
    BackgroundSettings, InactiveObjects, LightingMode, LiquidSettings, LiquidShading, Minification,
    ObjectSource, ObserverMode, PostSettings, ViewSettings, WallholeMode, WwmrMode,
};
pub use summary::{Counts, ExportSummary, FileSummary, MapSyncSummary, RenderSummary, SyncSummary};

#[derive(Debug)]
pub struct Export {
    archive: ExportArchive,
    document: document::Document,
    summary: ExportSummary,
}

impl Export {
    pub fn open_zip(bytes: &[u8]) -> Result<Self, ExportError> {
        let archive = ExportArchive::from_zip_bytes(bytes)?;
        Self::from_archive(archive)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_directory(path: impl AsRef<Path>) -> Result<Self, ExportError> {
        let archive = ExportArchive::from_directory(path.as_ref().to_path_buf())?;
        Self::from_archive(archive)
    }

    fn from_archive(archive: ExportArchive) -> Result<Self, ExportError> {
        let (document, inputs) = document::Document::load(&archive)?;
        let summary = summary::build_summary(&archive, &document, &inputs);
        Ok(Self {
            archive,
            document,
            summary,
        })
    }

    pub fn summary(&self) -> &ExportSummary {
        &self.summary
    }

    pub fn document(&self) -> &document::Document {
        &self.document
    }

    pub fn manifest(&self) -> &Manifest {
        &self.document.manifest
    }

    pub fn world(&self) -> &World {
        &self.document.world
    }

    pub fn read_file(&self, path: &str) -> Result<Vec<u8>, ExportError> {
        self.archive.read(path)
    }

    pub fn contains_file(&self, path: &str) -> bool {
        self.archive.contains(path)
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use serde_json::{Value, json};
    use zip::write::SimpleFileOptions;

    use super::*;

    const SYNTHETIC: &[u8] = include_bytes!("../../../fixtures/synthetic.cuwe.zip");
    const PARSED_ENTRIES: &[&str] = &[
        "manifest.json",
        "world.json",
        "palette.json",
        "chunks.json",
        "liquids.json",
        "sprites.json",
        "materials.json",
        "textures.json",
        "objects.jsonl",
        "tilemaps.jsonl",
        "tile_xform_extra.jsonl",
        "placements.jsonl",
        "overlays/block_damage.json",
        "mods.json",
        "sync.json",
    ];

    #[test]
    fn reads_the_synthetic_export() {
        let export = Export::open_zip(SYNTHETIC).expect("fixture opens");
        assert_file_passes(&export);
        let summary = export.summary();

        assert_eq!(summary.format, "cuwe");
        assert_eq!(summary.schema_version, 1);
        assert_eq!(summary.exporter.version, "0.1.0");
        assert_eq!(summary.game.product, "Casualties Unknown");
        assert_eq!(summary.layer.index, 2);
        assert_eq!(summary.layer.title, "Hollows");
        assert_eq!(summary.size.width, 128);
        assert_eq!(summary.size.height, 128);

        assert_eq!(summary.counts.chunks, 4);
        assert_eq!(summary.counts.objects, 29);
        assert_eq!(summary.counts.tilemaps, 1);
        assert_eq!(summary.counts.placements, 3);
        assert_eq!(summary.counts.sprites, 15);
        assert_eq!(summary.counts.sprite_pngs, 13);
        assert_eq!(summary.counts.materials, 8);
        assert_eq!(summary.counts.liquids, 2);
        assert_eq!(summary.counts.liquid_cells, 217);
        assert_eq!(summary.counts.solid_blocks, 11_265);
        assert_eq!(summary.counts.palette_tiles, 6);
        assert_eq!(summary.counts.tile_assets, 7);
        assert_eq!(summary.counts.xform_extra, 2);
        assert_eq!(summary.counts.block_damage, 3);

        assert!(!summary.render.has_render);
        assert!(!summary.render.notes.is_empty());
        assert_eq!(summary.files.count, 31);
        assert!(summary.files.uncompressed_bytes > 100_000);
        assert_eq!(summary.camera.as_ref().unwrap().orthographic_size, 12.0);
        assert!(summary.multiplayer.is_none());
        assert!(summary.sync.is_none());
        assert!(!summary.has_mods);
    }

    #[test]
    fn summarizes_multiplayer_and_map_sync() {
        let export = online_export(
            json!({
                "version": "5.5.6",
                "role": "client",
                "anonymized": false,
                "players": [
                    {
                        "index": 1, "name": "Host", "host": true, "local": false,
                        "char_type": 3, "position": [-59.5, 506.6], "alive": true,
                        "body_frozen": true, "future_player_field": 42
                    },
                    {"index": 2, "local": true, "alive": false, "body_frozen": false},
                    {"index": 3, "name": null, "position": null, "body_frozen": null}
                ],
                "inactive_by_counts": {
                    "casualties_together:chunk_sleep": 185,
                    "casualties_together:cull_world": 1,
                    "casualties_together:wallhole_zones": 98,
                    "future_mod:reason": 2
                },
                "net_synced_objects": 25,
                "lookups_missing": ["example_lookup"],
                "future_multiplayer_field": {}
            }),
            Some(json!({
                "version": "0.1.0",
                "state": "stopped: no host",
                "regions_requested": 63,
                "chunks_received": 912,
                "confirmed_seconds_ago": [[null, 0.0], [55.2, null]],
                "lookups_missing": ["example_sync_lookup"],
                "future_map_sync_field": true
            })),
        );

        let summary = serde_json::to_value(export.summary()).unwrap();
        let mp = &summary["multiplayer"];
        assert_eq!(mp["role"], "client");
        assert_eq!(mp["version"], "5.5.6");
        assert_eq!(mp["anonymized"], false);
        assert_eq!(
            mp["players"][0],
            json!({
                "index": 1, "name": "Host", "host": true, "local": false, "char_type": 3,
                "position": [-59.5, 506.6], "alive": true, "body_frozen": true
            })
        );
        assert_eq!(mp["players"][1]["body_frozen"], false);
        assert!(mp["players"][2]["body_frozen"].is_null());
        assert_eq!(
            mp["inactive_by_counts"]["casualties_together:cull_world"],
            1
        );
        assert_eq!(mp["inactive_by_counts"]["future_mod:reason"], 2);
        assert_eq!(mp["net_synced_objects"], 25);
        assert_eq!(mp["lookups_missing"], json!(["example_lookup"]));

        let sync = export.document().sync.as_ref().unwrap().as_ref().unwrap();
        assert_eq!(sync.tiles.checked_seconds_ago.as_ref().unwrap()[1][0], None);
        assert_eq!(sync.fluid.regions[0].player, 2);
        let map_sync = sync.tiles.map_sync.as_ref().unwrap();
        assert_eq!(
            map_sync.confirmed_seconds_ago.as_ref().unwrap()[1],
            [Some(55.2), None]
        );
        assert_eq!(
            summary["sync"],
            json!({
                "role": "client", "sync_chunk_tiles": 32, "grid": [2, 2], "log": "installed",
                "region_now": {"x": 0, "y": 1, "w": 1, "h": 1},
                "map_sync": {
                    "version": "0.1.0", "state": "stopped: no host",
                    "regions_requested": 63, "chunks_received": 912, "confirmed_chunks": 2,
                    "lookups_missing": ["example_sync_lookup"]
                }
            })
        );
    }

    #[test]
    fn summarizes_legacy_multiplayer_and_sync() {
        let export = online_export(
            json!({
                "role": "client",
                "players": [{"position_frozen": true}, {}],
                "chunk_sleep_objects": 197
            }),
            None,
        );
        let summary = export.summary();
        let mp = summary.multiplayer.as_ref().unwrap();
        assert_eq!(mp.players[0].body_frozen, Some(true));
        assert_eq!(mp.players[1].body_frozen, None);
        assert!(mp.inactive_by_counts.is_none());
        assert!(mp.net_synced_objects.is_none());
        assert!(mp.lookups_missing.is_empty());
        let sync = summary.sync.as_ref().unwrap();
        assert_eq!(sync.log, "installed");
        assert!(sync.map_sync.is_none());
    }

    #[test]
    fn summarizes_disabled_map_sync_without_confirmations() {
        let export = online_export(
            Value::Null,
            Some(json!({
                "version": "0.1.0", "state": "off", "regions_requested": 0,
                "chunks_received": 0, "confirmed_seconds_ago": null
            })),
        );
        let summary = export.summary();
        assert!(summary.multiplayer.is_none());
        let map_sync = summary.sync.as_ref().unwrap().map_sync.as_ref().unwrap();
        assert_eq!(map_sync.state, "off");
        assert_eq!(map_sync.confirmed_chunks, 0);
    }

    fn online_export(multiplayer: Value, map_sync: Option<Value>) -> Export {
        let baseline = Export::open_zip(SYNTHETIC).unwrap();
        let manifest = baseline.read_file("manifest.json").unwrap();
        let mut world: Value =
            serde_json::from_slice(&baseline.read_file("world.json").unwrap()).unwrap();
        world["multiplayer"] = multiplayer;
        let mut sync = json!({
            "role": "client", "sync_chunk_tiles": 32, "grid": [2, 2],
            "tiles": {
                "log": "installed", "region_now": {"x": 0, "y": 1, "w": 1, "h": 1},
                "checked_seconds_ago": [[null, 2.0], [null, 3.0]]
            },
            "fluid": {"regions": [{"player": 2, "chunks": {"x": 0, "y": 0, "w": 1, "h": 1}}]}
        });
        if let Some(map_sync) = map_sync {
            sync["tiles"]["map_sync"] = map_sync;
        }
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in [
            ("manifest.json", manifest),
            ("world.json", serde_json::to_vec(&world).unwrap()),
            ("sync.json", serde_json::to_vec(&sync).unwrap()),
        ] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(&bytes).unwrap();
        }
        Export::open_zip(&zip.finish().unwrap().into_inner()).unwrap()
    }

    #[test]
    fn rejects_other_archives() {
        let error = Export::open_zip(b"not a zip").expect_err("plain bytes are not a zip");
        assert!(matches!(error, ExportError::Zip(_)));
    }

    #[test]
    fn reads_individual_files() {
        let export = Export::open_zip(SYNTHETIC).expect("fixture opens");
        let blocks = export.read_file("blocks.u16le.bin").expect("blocks exist");
        assert_eq!(blocks.len(), 128 * 128 * 2);
        assert!(export.contains_file("sprites.json"));
        assert!(!export.contains_file("missing.json"));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "requires CUWE_PARSE_INVENTORY with local export paths"]
    fn reports_real_export_parse_passes() {
        let paths = std::env::var_os("CUWE_PARSE_INVENTORY").expect("provide local export paths");
        for path in std::env::split_paths(&paths) {
            println!("{}", path.display());
            let bytes = std::fs::read(path).expect("read export ZIP");
            let export = Export::open_zip(&bytes).expect("open export ZIP");
            assert_file_passes(&export);
        }
    }

    fn assert_file_passes(export: &Export) {
        let passes = document::take_file_passes();
        for path in PARSED_ENTRIES {
            let count = passes.get(path).copied().unwrap_or(0);
            assert_eq!(count, usize::from(export.contains_file(path)), "{path}");
            println!("{path}={count}");
        }
    }
}
