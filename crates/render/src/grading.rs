//! URP 14 LDR color grading: a 32^3 LUT built from the exported volume
//! parameters, then sampled in the post pass.

use serde_json::Value;

const LUT_SIZE: usize = 32;
const LUMA: [f64; 3] = [0.2126729, 0.7151522, 0.0721750];
const LIN_2_LMS: [[f64; 3]; 3] = [
    [3.90405e-1, 5.49941e-1, 8.92632e-3],
    [7.08416e-2, 9.63172e-1, 1.35775e-3],
    [2.31082e-2, 1.28021e-1, 9.36245e-1],
];
const LMS_2_LIN: [[f64; 3]; 3] = [
    [2.85847e0, -1.62879e0, -2.48910e-2],
    [-2.10182e-1, 1.15820e0, 3.24281e-4],
    [-4.18120e-2, -1.18169e-1, 1.06867e0],
];
const LOGC_A: f64 = 5.555556;
const LOGC_B: f64 = 0.047996;
const LOGC_C: f64 = 0.244161;
const LOGC_D: f64 = 0.386036;
const ACESCC_MIDGRAY: f64 = 0.4135884;

pub struct Grading {
    pub size: u32,
    pub pixels: Vec<u8>,
    pub exposure: f32,
}

#[derive(Clone)]
struct Settings {
    post_exposure: f64,
    contrast: f64,
    color_filter: [f64; 3],
    hue_shift: f64,
    saturation: f64,
    temperature: f64,
    tint: f64,
    shadows: [f64; 4],
    midtones: [f64; 4],
    highlights: [f64; 4],
    shadows_start: f64,
    shadows_end: f64,
    highlights_start: f64,
    highlights_end: f64,
    lift: [f64; 4],
    gamma: [f64; 4],
    gain: [f64; 4],
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            post_exposure: 0.0,
            contrast: 0.0,
            color_filter: [1.0; 3],
            hue_shift: 0.0,
            saturation: 0.0,
            temperature: 0.0,
            tint: 0.0,
            shadows: [1.0, 1.0, 1.0, 0.0],
            midtones: [1.0, 1.0, 1.0, 0.0],
            highlights: [1.0, 1.0, 1.0, 0.0],
            shadows_start: 0.0,
            shadows_end: 0.3,
            highlights_start: 0.55,
            highlights_end: 1.0,
            lift: [1.0, 1.0, 1.0, 0.0],
            gamma: [1.0, 1.0, 1.0, 0.0],
            gain: [1.0, 1.0, 1.0, 0.0],
        }
    }
}

impl Grading {
    pub fn from_post_processing(post: Option<&Value>) -> Option<Self> {
        let components = post?.get("components")?.as_object()?;
        if components.is_empty() {
            return None;
        }
        let mut settings = Settings::default();
        apply_color_adjustments(&mut settings, components.get("ColorAdjustments"));
        apply_white_balance(&mut settings, components.get("WhiteBalance"));
        apply_shadows_midtones_highlights(
            &mut settings,
            components.get("ShadowsMidtonesHighlights"),
        );
        apply_lift_gamma_gain(&mut settings, components.get("LiftGammaGain"));

        let mut pixels = Vec::with_capacity(LUT_SIZE * LUT_SIZE * LUT_SIZE * 4);
        for b in 0..LUT_SIZE {
            for g in 0..LUT_SIZE {
                for r in 0..LUT_SIZE {
                    let input = [
                        r as f64 / (LUT_SIZE - 1) as f64,
                        g as f64 / (LUT_SIZE - 1) as f64,
                        b as f64 / (LUT_SIZE - 1) as f64,
                    ];
                    let color = grade_linear(input, &settings);
                    pixels.extend_from_slice(&[
                        (color[0] * 255.0).round().clamp(0.0, 255.0) as u8,
                        (color[1] * 255.0).round().clamp(0.0, 255.0) as u8,
                        (color[2] * 255.0).round().clamp(0.0, 255.0) as u8,
                        255,
                    ]);
                }
            }
        }
        Some(Self {
            size: LUT_SIZE as u32,
            pixels,
            exposure: 2.0f64.powf(settings.post_exposure) as f32,
        })
    }
}

fn apply_color_adjustments(settings: &mut Settings, component: Option<&Value>) {
    let Some(params) = active_parameters(component) else {
        return;
    };
    settings.post_exposure = number(params, "postExposure").unwrap_or(0.0);
    settings.contrast = number(params, "contrast").unwrap_or(0.0);
    settings.hue_shift = number(params, "hueShift").unwrap_or(0.0);
    settings.saturation = number(params, "saturation").unwrap_or(0.0);
    if let Some(color) = color(params, "colorFilter") {
        settings.color_filter = [color[0], color[1], color[2]];
    }
}

fn apply_white_balance(settings: &mut Settings, component: Option<&Value>) {
    let Some(params) = active_parameters(component) else {
        return;
    };
    settings.temperature = number(params, "temperature").unwrap_or(0.0);
    settings.tint = number(params, "tint").unwrap_or(0.0);
}

fn apply_shadows_midtones_highlights(settings: &mut Settings, component: Option<&Value>) {
    let Some(params) = active_parameters(component) else {
        return;
    };
    if let Some(value) = color(params, "shadows") {
        settings.shadows = value;
    }
    if let Some(value) = color(params, "midtones") {
        settings.midtones = value;
    }
    if let Some(value) = color(params, "highlights") {
        settings.highlights = value;
    }
    settings.shadows_start = number(params, "shadowsStart").unwrap_or(0.0);
    settings.shadows_end = number(params, "shadowsEnd").unwrap_or(0.3);
    settings.highlights_start = number(params, "highlightsStart").unwrap_or(0.55);
    settings.highlights_end = number(params, "highlightsEnd").unwrap_or(1.0);
}

fn apply_lift_gamma_gain(settings: &mut Settings, component: Option<&Value>) {
    let Some(params) = active_parameters(component) else {
        return;
    };
    if let Some(value) = color(params, "lift") {
        settings.lift = value;
    }
    if let Some(value) = color(params, "gamma") {
        settings.gamma = value;
    }
    if let Some(value) = color(params, "gain") {
        settings.gain = value;
    }
}

fn active_parameters(component: Option<&Value>) -> Option<&serde_json::Map<String, Value>> {
    let component = component?;
    if !component
        .get("active")
        .and_then(Value::as_bool)
        .unwrap_or(true)
    {
        return None;
    }
    component.get("parameters")?.as_object()
}

fn parameter<'a>(params: &'a serde_json::Map<String, Value>, name: &str) -> Option<&'a Value> {
    let parameter = params.get(name)?;
    if !parameter
        .get("override")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return None;
    }
    parameter.get("value").filter(|value| !value.is_null())
}

fn number(params: &serde_json::Map<String, Value>, name: &str) -> Option<f64> {
    parameter(params, name)?.as_f64()
}

fn color(params: &serde_json::Map<String, Value>, name: &str) -> Option<[f64; 4]> {
    let values = parameter(params, name)?.as_array()?;
    if values.len() < 4 {
        return None;
    }
    Some([
        values[0].as_f64()?,
        values[1].as_f64()?,
        values[2].as_f64()?,
        values[3].as_f64()?,
    ])
}

fn gamma_to_linear(value: f64) -> f64 {
    if value <= 0.04045 {
        value / 12.92
    } else if value < 1.0 {
        ((value + 0.055) / 1.055).powf(2.4)
    } else {
        value.powf(2.2)
    }
}

fn color_balance(temperature: f64, tint: f64) -> [f64; 3] {
    let t1 = temperature / 65.0;
    let t2 = tint / 65.0;
    let x = 0.31271 - t1 * if t1 < 0.0 { 0.1 } else { 0.05 };
    let y = 2.87 * x - 3.0 * x * x - 0.27509507 + t2 * 0.05;
    let big_x = x / y;
    let big_z = (1.0 - x - y) / y;
    let lms = [
        0.7328 * big_x + 0.4296 - 0.1624 * big_z,
        -0.7036 * big_x + 1.6975 + 0.0061 * big_z,
        0.0030 * big_x + 0.0136 + 0.9834 * big_z,
    ];
    [0.949237 / lms[0], 1.03542 / lms[1], 1.08728 / lms[2]]
}

fn smh(value: [f64; 4]) -> [f64; 3] {
    let weight = value[3] * if value[3] < 0.0 { 1.0 } else { 4.0 };
    [
        (gamma_to_linear(value[0]) + weight).max(0.0),
        (gamma_to_linear(value[1]) + weight).max(0.0),
        (gamma_to_linear(value[2]) + weight).max(0.0),
    ]
}

fn dot_luma(color: [f64; 3]) -> f64 {
    color[0] * LUMA[0] + color[1] * LUMA[1] + color[2] * LUMA[2]
}

fn lift_gamma_gain(
    lift: [f64; 4],
    gamma: [f64; 4],
    gain: [f64; 4],
) -> ([f64; 3], [f64; 3], [f64; 3]) {
    let mut lift_color = [
        gamma_to_linear(lift[0]) * 0.15,
        gamma_to_linear(lift[1]) * 0.15,
        gamma_to_linear(lift[2]) * 0.15,
    ];
    let luma = dot_luma(lift_color);
    for value in &mut lift_color {
        *value = *value - luma + lift[3];
    }
    let mut gamma_color = [
        gamma_to_linear(gamma[0]) * 0.8,
        gamma_to_linear(gamma[1]) * 0.8,
        gamma_to_linear(gamma[2]) * 0.8,
    ];
    let luma = dot_luma(gamma_color);
    for value in &mut gamma_color {
        *value = 1.0 / (*value - luma + gamma[3] + 1.0).max(1e-3);
    }
    let mut gain_color = [
        gamma_to_linear(gain[0]) * 0.8,
        gamma_to_linear(gain[1]) * 0.8,
        gamma_to_linear(gain[2]) * 0.8,
    ];
    let luma = dot_luma(gain_color);
    for value in &mut gain_color {
        *value = *value - luma + gain[3] + 1.0;
    }
    (lift_color, gamma_color, gain_color)
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = if b != a {
        ((x - a) / (b - a)).clamp(0.0, 1.0)
    } else if x >= a {
        1.0
    } else {
        0.0
    };
    t * t * (3.0 - 2.0 * t)
}

fn rgb_to_hsv(color: [f64; 3]) -> [f64; 3] {
    let (r, g, b) = (color[0], color[1], color[2]);
    let (p0, p1, p2, p3) = if g >= b {
        (g, b, 0.0, -1.0 / 3.0)
    } else {
        (b, g, -1.0, 2.0 / 3.0)
    };
    let (q0, q1, q2, q3) = if r >= p0 {
        (r, p1, p2, p0)
    } else {
        (p0, p1, p3, r)
    };
    let d = q0 - q1.min(q3);
    let e = 1.0e-4;
    [(q2 + (q3 - q1) / (6.0 * d + e)).abs(), d / (q0 + e), q0]
}

fn hsv_to_rgb(color: [f64; 3]) -> [f64; 3] {
    let k = [1.0, 2.0 / 3.0, 1.0 / 3.0];
    let mut out = [0.0; 3];
    for channel in 0..3 {
        let h = color[0] + k[channel];
        let p = ((h - h.floor()) * 6.0 - 3.0).abs();
        out[channel] = color[2] * (1.0 + ((p - 1.0).clamp(0.0, 1.0) - 1.0) * color[1]);
    }
    out
}

fn grade_linear(input: [f64; 3], settings: &Settings) -> [f64; 3] {
    let balance = color_balance(settings.temperature, settings.tint);
    let mut lms = [
        LIN_2_LMS[0][0] * input[0] + LIN_2_LMS[0][1] * input[1] + LIN_2_LMS[0][2] * input[2],
        LIN_2_LMS[1][0] * input[0] + LIN_2_LMS[1][1] * input[1] + LIN_2_LMS[1][2] * input[2],
        LIN_2_LMS[2][0] * input[0] + LIN_2_LMS[2][1] * input[1] + LIN_2_LMS[2][2] * input[2],
    ];
    for (value, scale) in lms.iter_mut().zip(balance) {
        *value *= scale;
    }
    let mut color = [
        LMS_2_LIN[0][0] * lms[0] + LMS_2_LIN[0][1] * lms[1] + LMS_2_LIN[0][2] * lms[2],
        LMS_2_LIN[1][0] * lms[0] + LMS_2_LIN[1][1] * lms[1] + LMS_2_LIN[1][2] * lms[2],
        LMS_2_LIN[2][0] * lms[0] + LMS_2_LIN[2][1] * lms[1] + LMS_2_LIN[2][2] * lms[2],
    ];
    for value in &mut color {
        let log = LOGC_C * (LOGC_A * *value + LOGC_B).max(0.0).log10() + LOGC_D;
        let log = (log - ACESCC_MIDGRAY) * (settings.contrast / 100.0 + 1.0) + ACESCC_MIDGRAY;
        *value = (10.0f64.powf((log - LOGC_D) / LOGC_C) - LOGC_B) / LOGC_A;
    }
    for (value, filter) in color.iter_mut().zip(settings.color_filter) {
        *value = (*value * gamma_to_linear(filter)).max(0.0);
    }
    let luma = dot_luma(color);
    let shadow = 1.0 - smoothstep(settings.shadows_start, settings.shadows_end, luma);
    let highlight = smoothstep(settings.highlights_start, settings.highlights_end, luma);
    let middle = 1.0 - shadow - highlight;
    let shadow_color = smh(settings.shadows);
    let middle_color = smh(settings.midtones);
    let highlight_color = smh(settings.highlights);
    for channel in 0..3 {
        color[channel] = color[channel] * shadow_color[channel] * shadow
            + color[channel] * middle_color[channel] * middle
            + color[channel] * highlight_color[channel] * highlight;
    }
    let (lift, gamma, gain) = lift_gamma_gain(settings.lift, settings.gamma, settings.gain);
    for channel in 0..3 {
        let value = color[channel] * gain[channel] + lift[channel];
        color[channel] = value.signum() * value.abs().powf(gamma[channel]);
    }
    let mut hsv = rgb_to_hsv(color);
    let hue = hsv[0] + settings.hue_shift / 360.0;
    hsv[0] = if hue < 0.0 {
        hue + 1.0
    } else if hue > 1.0 {
        hue - 1.0
    } else {
        hue
    };
    color = hsv_to_rgb(hsv);
    let luma = dot_luma(color);
    for value in &mut color {
        *value = luma + (settings.saturation / 100.0 + 1.0) * (*value - luma);
        *value = value.clamp(0.0, 1.0);
    }
    color
}
