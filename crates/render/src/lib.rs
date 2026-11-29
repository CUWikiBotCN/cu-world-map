//! GPU rendering for the map viewer.
//!
//! Core map drawing uses render pipelines only, so a future WebGL fallback can
//! reuse the same scene data. Compute shaders, if added, stay optional.

pub mod camera;

pub use camera::ViewCamera;
