//! Bloom settings from the exported post-processing volume.

use serde_json::Value;

#[derive(Clone, Copy, serde::Deserialize, serde::Serialize)]
pub struct BloomSettings {
    pub threshold: f32,
    pub knee: f32,
    pub clamp: f32,
    pub intensity: f32,
    pub tint: [f32; 3],
    pub scatter: f32,
    pub iterations: u32,
}

impl BloomSettings {
    pub fn from_post_processing(post: Option<&Value>) -> Option<Self> {
        let components = post?.get("components")?.as_object()?;
        let component = components.get("Bloom")?;
        if !component
            .get("active")
            .and_then(Value::as_bool)
            .unwrap_or(true)
        {
            return None;
        }
        let parameters = component.get("parameters")?.as_object()?;
        let intensity = number(parameters, "intensity").unwrap_or(0.0);
        if intensity <= 0.0 {
            return None;
        }
        let threshold = gamma_to_linear(number(parameters, "threshold").unwrap_or(0.9));
        let tint = color(parameters, "tint").unwrap_or([1.0, 1.0, 1.0, 1.0]);
        let tint = [
            gamma_to_linear(tint[0]),
            gamma_to_linear(tint[1]),
            gamma_to_linear(tint[2]),
        ];
        let luma = tint[0] * 0.2126729 + tint[1] * 0.7151522 + tint[2] * 0.0721750;
        let tint = if luma > 0.0 {
            [tint[0] / luma, tint[1] / luma, tint[2] / luma]
        } else {
            [1.0, 1.0, 1.0]
        };
        Some(Self {
            threshold,
            knee: threshold * 0.5,
            clamp: number(parameters, "clamp").unwrap_or(65472.0),
            intensity,
            tint,
            iterations: number(parameters, "maxIterations")
                .unwrap_or(6.)
                .clamp(1., 16.) as u32,
            scatter: 0.05 + 0.9 * number(parameters, "scatter").unwrap_or(0.7),
        })
    }
}

fn number(parameters: &serde_json::Map<String, Value>, name: &str) -> Option<f32> {
    let value = parameters.get(name)?;
    if !value
        .get("override")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return None;
    }
    value.get("value")?.as_f64().map(|value| value as f32)
}

fn color(parameters: &serde_json::Map<String, Value>, name: &str) -> Option<[f32; 4]> {
    let value = parameters.get(name)?;
    if !value
        .get("override")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return None;
    }
    let values = value.get("value")?.as_array()?;
    if values.len() < 4 {
        return None;
    }
    Some([
        values[0].as_f64()? as f32,
        values[1].as_f64()? as f32,
        values[2].as_f64()? as f32,
        values[3].as_f64()? as f32,
    ])
}

fn gamma_to_linear(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else if value < 1.0 {
        ((value + 0.055) / 1.055).powf(2.4)
    } else {
        value.powf(2.2)
    }
}
