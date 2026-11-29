use cu_world_map_core::Export;
use wasm_bindgen::prelude::*;

/// Route Rust panics to the browser console instead of an opaque wasm trap.
#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
}

#[wasm_bindgen]
pub struct CuExport {
    inner: Export,
}

#[wasm_bindgen]
impl CuExport {
    #[wasm_bindgen(js_name = "openZip")]
    pub fn open_zip(bytes: &[u8]) -> Result<CuExport, JsValue> {
        Export::open_zip(bytes)
            .map(|inner| Self { inner })
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = "summary")]
    pub fn summary(&self) -> Result<JsValue, JsValue> {
        serde_wasm_bindgen::to_value(self.inner.summary()).map_err(to_js)
    }
}

fn to_js(error: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&error.to_string())
}
