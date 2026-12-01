//! GPU rendering for the map viewer.
//!
//! Core map drawing uses render pipelines only, so a future WebGL fallback can
//! reuse the same scene data. Compute shaders, if added, stay optional.

pub mod bloom;
pub mod camera;
pub mod export;
pub mod grading;
#[cfg(not(target_arch = "wasm32"))]
pub mod headless;
pub mod pick;
pub mod renderer;
pub mod scene;
mod search;
pub mod sync_trust;
pub mod visibility;

pub use camera::ViewCamera;
pub use renderer::Renderer;
pub use scene::{
    Scene, SceneError, SceneOptions, ScenePhases, SceneStats, build_scene, build_scene_profiled,
    build_scene_with_options,
};

#[cfg(test)]
mod shader_tests {
    #[test]
    fn all_wgsl_shaders_parse() {
        for (name, source) in [
            ("blit.wgsl", include_str!("blit.wgsl")),
            ("bloom_blur.wgsl", include_str!("bloom_blur.wgsl")),
            ("bloom_prefilter.wgsl", include_str!("bloom_prefilter.wgsl")),
            ("light.wgsl", include_str!("light.wgsl")),
            ("liquid.wgsl", include_str!("liquid.wgsl")),
            ("map.wgsl", include_str!("map.wgsl")),
            ("sync_trust.wgsl", include_str!("sync_trust.wgsl")),
            ("post.wgsl", include_str!("post.wgsl")),
            ("search.wgsl", include_str!("search.wgsl")),
            ("wallhole.wgsl", include_str!("wallhole.wgsl")),
            ("wwmr.wgsl", include_str!("wwmr.wgsl")),
        ] {
            let module = naga::front::wgsl::parse_str(source)
                .unwrap_or_else(|error| panic!("{name}: {error:?}"));
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::all(),
            )
            .validate(&module)
            .unwrap_or_else(|error| panic!("{name}: {error:?}"));
        }
    }
}
