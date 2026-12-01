use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use cu_world_map_core::{Export, GroupRegistry};
use cu_world_map_render::{SceneOptions, build_scene, build_scene_with_options};
use serde_json::Value;

const SYNTHETIC: &[u8] = include_bytes!("../../../fixtures/synthetic.cuwe.zip");

struct DirectoryExport(PathBuf);

impl DirectoryExport {
    fn synthetic() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "cuwe-document-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir(&root).unwrap();
        let directory = Self(root);
        let export = Export::open_zip(SYNTHETIC).unwrap();
        directory.write("manifest.json", &export.read_file("manifest.json").unwrap());
        for file in &export.manifest().files {
            directory.write(&file.path, &export.read_file(&file.path).unwrap());
        }
        directory
    }

    fn write(&self, path: &str, bytes: &[u8]) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for DirectoryExport {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn scene_options_control_whether_fluid_settles() {
    let directory = DirectoryExport::synthetic();
    let cells = 128 * 128;
    directory.write("blocks.u16le.bin", &vec![0; cells * 2]);
    let mut fluid = vec![0; cells];
    let bottom = 2 * 128;
    fluid[bottom + 1] = 1;
    directory.write("fluid.u8.bin", &fluid);
    let export = Export::open_directory(directory.path()).unwrap();
    let groups = GroupRegistry::embedded();

    let raw = build_scene_with_options(&export, &groups, SceneOptions { settle: false }).unwrap();
    assert_eq!(raw.pick.fluid, fluid);
    assert_eq!(raw.stats.liquid_instances, 1);

    let settled =
        build_scene_with_options(&export, &groups, SceneOptions { settle: true }).unwrap();
    fluid.swap(bottom, bottom + 1);
    assert_eq!(settled.pick.fluid, fluid);
    assert_eq!(settled.stats.liquid_instances, 0);
    assert_eq!(build_scene(&export, &groups).unwrap().pick.fluid, fluid);
}

#[test]
fn malformed_jsonl_keeps_the_summary_count_and_scene_line_error() {
    let directory = DirectoryExport::synthetic();
    directory.write("objects.jsonl", b"{}\r\n \t\r\n{broken}\r\n{}\n");
    directory.write("placements.jsonl", b"{}\r\n \t\r\nnot-json\n");
    let export = Export::open_directory(directory.path()).expect("metadata remains available");
    assert_eq!(export.summary().counts.objects, 3);
    assert_eq!(export.summary().counts.placements, 2);
    assert!(
        export
            .summary()
            .warnings
            .iter()
            .all(|warning| !warning.contains("objects.jsonl")
                && !warning.contains("placements.jsonl"))
    );
    let error = build_scene(&export, &GroupRegistry::embedded())
        .err()
        .unwrap();
    assert!(
        error
            .to_string()
            .starts_with("invalid JSONL in objects.jsonl line 3: ")
    );
}

#[test]
fn incompatible_chunk_record_keeps_its_summary_count() {
    let directory = DirectoryExport::synthetic();
    directory.write(
        "chunks.json",
        br#"{"chunk_width":2,"chunk_height":2,"chunks":[{}, {}, {}, {}]}"#,
    );
    let export = Export::open_directory(directory.path()).expect("metadata remains available");
    assert_eq!(export.summary().counts.chunks, 4);
    assert!(
        export
            .summary()
            .warnings
            .iter()
            .all(|warning| !warning.contains("chunks.json"))
    );
    let error = build_scene(&export, &GroupRegistry::embedded())
        .err()
        .unwrap();
    assert!(
        error
            .to_string()
            .starts_with("invalid JSON in chunks.json: missing field `cx`")
    );
}

#[test]
fn optional_textures_and_missing_png_keep_their_fallbacks() {
    let directory = DirectoryExport::synthetic();
    let export = Export::open_zip(SYNTHETIC).unwrap();
    let sprites: Value =
        serde_json::from_slice(&export.read_file("sprites.json").unwrap()).unwrap();
    let png = sprites
        .as_object()
        .unwrap()
        .values()
        .find_map(|sprite| sprite["png"].as_str())
        .unwrap();
    fs::remove_file(directory.path().join(png)).unwrap();
    let textures = directory.path().join("textures.json");
    if textures.exists() {
        fs::remove_file(textures).unwrap();
    }
    let export = Export::open_directory(directory.path()).unwrap();
    assert_eq!(export.summary().counts.textures, 0);
    assert_eq!(export.summary().counts.sprite_pngs, 12);
    assert!(
        export
            .summary()
            .warnings
            .iter()
            .any(|warning| warning == "1 sprite PNGs listed in sprites.json are missing")
    );
    assert!(
        export
            .summary()
            .warnings
            .iter()
            .all(|warning| warning != "missing required file: textures.json")
    );
    let scene =
        build_scene(&export, &GroupRegistry::embedded()).expect("missing assets use fallbacks");
    assert!(
        scene
            .warnings
            .iter()
            .any(|warning| warning.ends_with("sprite PNGs are missing"))
    );
}

#[test]
fn newer_exporter_fields_are_ignored_within_the_supported_schema() {
    let directory = DirectoryExport::synthetic();
    let mut manifest: Value =
        serde_json::from_slice(&fs::read(directory.path().join("manifest.json")).unwrap()).unwrap();
    manifest["exporter"]["version"] = Value::String("99.0.0".into());
    manifest["new_metadata"] = Value::Bool(true);
    directory.write("manifest.json", &serde_json::to_vec(&manifest).unwrap());
    let export = Export::open_directory(directory.path()).unwrap();
    assert_eq!(export.summary().exporter.version, "99.0.0");
    assert!(build_scene(&export, &GroupRegistry::embedded()).is_ok());

    manifest["schema_version"] = Value::from(2);
    directory.write("manifest.json", &serde_json::to_vec(&manifest).unwrap());
    let error = Export::open_directory(directory.path()).unwrap_err();
    assert!(error.to_string().contains("unsupported schema version 2"));
}

#[test]
fn invalid_texture_records_are_reported_at_scene_build() {
    let directory = DirectoryExport::synthetic();
    directory.write("textures.json", br#"{"texture":{"srgb":"not a boolean"}}"#);
    let export = Export::open_directory(directory.path()).unwrap();
    assert_eq!(export.summary().counts.textures, 1);
    assert!(
        export
            .summary()
            .warnings
            .iter()
            .all(|warning| !warning.contains("textures.json"))
    );
    let error = build_scene(&export, &GroupRegistry::embedded())
        .err()
        .unwrap();
    assert!(
        error
            .to_string()
            .starts_with("invalid JSON in textures.json: ")
    );
}

#[test]
fn optional_mod_and_sync_metadata_is_loaded_when_present() {
    let directory = DirectoryExport::synthetic();
    let export = Export::open_directory(directory.path()).unwrap();
    assert!(export.document().mods.as_ref().unwrap().is_none());
    assert!(export.document().sync.as_ref().unwrap().is_none());

    directory.write(
        "mods.json",
        br#"{"cucorelib":{"tiles":[{"index":43,"id":"mytile","owner":null}],"liquid_tiles":null}}"#,
    );
    directory.write(
        "sync.json",
        br#"{"role":"client","sync_chunk_tiles":32,"grid":[1,1],"tiles":{"log":"installed","region_now":{"x":0,"y":0,"w":1,"h":1},"checked_seconds_ago":[[null]]},"fluid":{"regions":[]}}"#,
    );
    let export = Export::open_directory(directory.path()).unwrap();
    let mods = export.document().mods.as_ref().unwrap().as_ref().unwrap();
    let registry = mods.cucorelib.as_ref().unwrap();
    assert_eq!(
        registry.tiles.as_ref().unwrap()[0].id.as_deref(),
        Some("mytile")
    );
    assert!(registry.liquid_tiles.is_none());
    let sync = export.document().sync.as_ref().unwrap().as_ref().unwrap();
    assert_eq!(sync.sync_chunk_tiles, 32);
    assert_eq!(
        sync.tiles.checked_seconds_ago.as_deref(),
        Some([vec![None]].as_slice())
    );
}

#[test]
fn localized_type_uses_current_id_for_counts_picks_and_highlights() {
    let directory = DirectoryExport::synthetic();
    let path = directory.path();
    let mut world: Value =
        serde_json::from_slice(&fs::read(path.join("world.json")).unwrap()).unwrap();
    world["names"] = serde_json::json!({"language": "EN", "entries": {"buildings": {"Merchant": {"text": "Survivor"}}}});
    directory.write("world.json", &serde_json::to_vec(&world).unwrap());
    let rows = fs::read_to_string(path.join("objects.jsonl")).unwrap();
    let mut updated = String::new();
    for line in rows.lines() {
        let mut row: Value = serde_json::from_str(line).unwrap();
        if row["id"] == 1017 {
            // Together can place a real named item in the scene category.
            row["category"] = serde_json::json!("scene");
            row["name_ref"] = serde_json::json!({"ns":"buildings","key":"Merchant","id":"Trader/2","text":"My label"});
        }
        updated.push_str(&row.to_string());
        updated.push('\n');
    }
    directory.write("objects.jsonl", updated.as_bytes());
    let export = Export::open_directory(path).unwrap();
    let scene = build_scene(&export, &GroupRegistry::embedded()).unwrap();
    let key = "containers/buildings/Trader/2";
    assert_eq!(scene.stats.type_counts.get(key), Some(&1));
    let hit = scene
        .pick
        .objects
        .iter()
        .find(|o| o.raw_id == 1017)
        .unwrap();
    assert_eq!(hit.type_key, key);
    assert!(
        scene
            .search_roots
            .iter()
            .any(|root| root.type_id == hit.type_id)
    );
}
