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
pub use summary::{Counts, ExportSummary, FileSummary, RenderSummary};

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
