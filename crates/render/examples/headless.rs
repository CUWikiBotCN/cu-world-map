use std::path::PathBuf;
use std::time::Instant;

use cu_world_map_core::{Export, GroupRegistry};
use cu_world_map_render::{ViewCamera, build_scene, headless::HeadlessRenderer};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = PathBuf::from(
        args.next()
            .ok_or("usage: headless <export.zip|dir> <out.png>")?,
    );
    let output = PathBuf::from(
        args.next()
            .ok_or("usage: headless <export.zip|dir> <out.png>")?,
    );
    let mut width = None;
    let mut height = None;
    let mut center = None;
    let mut ppu = 8.0f32;
    let mut fullbright = false;
    let mut lighting = true;
    let mut post = true;

    while let Some(argument) = args.next() {
        match argument.to_str() {
            Some("--width") => width = Some(parse_u32(args.next())?),
            Some("--height") => height = Some(parse_u32(args.next())?),
            Some("--center") => {
                let x = parse_f32(args.next())?;
                let y = parse_f32(args.next())?;
                center = Some([x, y]);
            }
            Some("--ppu") => ppu = parse_f32(args.next())?,
            Some("--fullbright") => fullbright = true,
            Some("--no-lighting") => lighting = false,
            Some("--no-post") => post = false,
            Some(other) => return Err(format!("unknown argument {other}").into()),
            None => return Err("arguments must be UTF-8".into()),
        }
    }

    let started = Instant::now();
    let export = if input.is_dir() {
        Export::open_directory(&input)?
    } else {
        Export::open_zip(&std::fs::read(&input)?)?
    };
    let opened = started.elapsed();
    let scene = build_scene(&export, &GroupRegistry::embedded())?;
    let built = started.elapsed();
    let width = width.unwrap_or(scene.width * 8);
    let height = height.unwrap_or(scene.height * 8);
    let camera = ViewCamera::new(
        center.unwrap_or([0.0, 0.0]),
        ppu,
        [width as f32, height as f32],
    );
    let mut renderer = HeadlessRenderer::new(&scene)?;
    renderer.set_lighting(lighting);
    renderer.set_fullbright(fullbright);
    renderer.set_post_enabled(post);
    let started_render = Instant::now();
    let pixels = renderer.render(width, height, &camera)?;
    let rendered = started_render.elapsed();
    let image = image::RgbaImage::from_raw(width, height, pixels).ok_or("bad readback size")?;
    image.save(&output)?;
    println!("{output:?}: {width} x {height}");
    println!("open {opened:?}, scene {built:?}, render {rendered:?}");
    println!("{:?}", scene.stats);
    Ok(())
}

fn parse_u32(value: Option<std::ffi::OsString>) -> Result<u32, Box<dyn std::error::Error>> {
    Ok(value
        .ok_or("missing value")?
        .to_str()
        .ok_or("value is not UTF-8")?
        .parse()?)
}

fn parse_f32(value: Option<std::ffi::OsString>) -> Result<f32, Box<dyn std::error::Error>> {
    Ok(value
        .ok_or("missing value")?
        .to_str()
        .ok_or("value is not UTF-8")?
        .parse()?)
}
