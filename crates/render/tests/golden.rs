use cu_world_map_core::{Export, GroupRegistry};
use cu_world_map_render::headless::{HeadlessError, HeadlessRenderer};
use cu_world_map_render::{ViewCamera, build_scene};

const SYNTHETIC: &[u8] = include_bytes!("../../../fixtures/synthetic.cuwe.zip");
const GOLDEN: &[u8] = include_bytes!("../../../fixtures/golden/synthetic.png");
const SIZE: u32 = 256;

#[test]
fn synthetic_scene_matches_the_golden_image() {
    let export = Export::open_zip(SYNTHETIC).expect("fixture opens");
    let scene = build_scene(&export, &GroupRegistry::embedded()).expect("scene builds");
    let camera = ViewCamera::new([0.0, 0.0], 2.0, [SIZE as f32, SIZE as f32]);
    let mut renderer = match HeadlessRenderer::new(&scene) {
        Ok(renderer) => renderer,
        Err(HeadlessError::Adapter(message) | HeadlessError::Device(message)) => {
            eprintln!("skipping GPU golden test: {message}");
            return;
        }
        Err(error) => panic!("headless renderer setup failed: {error}"),
    };
    renderer.set_fullbright(true);
    renderer.set_post_enabled(false);
    let actual = renderer
        .render(SIZE, SIZE, &camera)
        .expect("golden render succeeds");
    let expected = image::load_from_memory(GOLDEN)
        .expect("golden PNG loads")
        .to_rgba8();
    assert_eq!(actual.len(), expected.as_raw().len());

    let mut total_diff = 0u64;
    let mut max_diff = 0u8;
    for (actual, expected) in actual.iter().zip(expected.as_raw()) {
        let diff = actual.abs_diff(*expected);
        total_diff += u64::from(diff);
        max_diff = max_diff.max(diff);
    }
    let mean_diff = total_diff as f64 / actual.len() as f64;
    assert!(
        mean_diff <= 2.0 && max_diff <= 32,
        "golden mismatch: mean={mean_diff:.3}, max={max_diff}"
    );
}
