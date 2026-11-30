//! GPU rendering for the map viewer.
//!
//! Core map drawing uses render pipelines only, so a future WebGL fallback can
//! reuse the same scene data. Compute shaders, if added, stay optional.

pub mod bloom;
pub mod camera;
pub mod grading;
#[cfg(not(target_arch = "wasm32"))]
pub mod headless;
pub mod renderer;
pub mod scene;

pub use camera::ViewCamera;
pub use renderer::Renderer;
pub use scene::{Scene, SceneError, SceneStats, build_scene};
