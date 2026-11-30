//! Times each `build_scene` phase natively: `scene_profile <export.zip> [runs]`.

use std::time::Instant;

use cu_world_map_core::{Export, GroupRegistry};
use cu_world_map_render::build_scene_profiled;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let input = args
        .next()
        .ok_or("usage: scene_profile <export.zip> [runs]")?;
    let runs: usize = args
        .next()
        .map(|value| value.parse())
        .transpose()?
        .unwrap_or(3);
    let bytes = std::fs::read(&input)?;
    let groups = GroupRegistry::embedded();
    let origin = Instant::now();
    let now = || origin.elapsed().as_secs_f64() * 1000.0;
    for run in 0..runs {
        let started = now();
        let export = Export::open_zip(&bytes)?;
        let opened = now();
        let (scene, phases) = build_scene_profiled(&export, &groups, &now)?;
        let built = now();
        println!(
            "run {run}: open {:.1} ms, build {:.1} ms, blocks {}",
            opened - started,
            built - opened,
            scene.stats.block_instances
        );
        for (phase, ms) in phases {
            println!("  {phase:<18} {ms:>8.1}");
        }
    }
    Ok(())
}
