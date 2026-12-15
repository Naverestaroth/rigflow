mod editor;
mod raster;

use anyhow::{Context, Result};
use clap::Parser;
use editor::EditorOverrides;
use image::RgbaImage;
use raster::render_rig_preview;
use rigflow_core::RigIR;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "rigflow-studio",
    version,
    about = "Rigflow preview & correction studio"
)]
struct StudioArgs {
    /// Path to rig.json produced by `rigflow rig`
    rig: PathBuf,

    /// Output preview PNG path
    #[arg(short, long, default_value = "preview.png")]
    output: PathBuf,

    /// Optional JSON file with parameter slider values `{"Head:: Yaw-Pitch": [0.5, 0.0]}`
    #[arg(long)]
    params: Option<PathBuf>,

    /// Optional JSON file with EditorOverrides (amplitude scaling / node toggles)
    #[arg(long)]
    overrides: Option<PathBuf>,

    /// Overlay mesh wireframe
    #[arg(long)]
    wireframe: bool,

    /// Overlay node pivot crosshairs
    #[arg(long)]
    pivots: bool,
}

fn main() -> Result<()> {
    let args = StudioArgs::parse();
    let raw_rig = fs::read_to_string(&args.rig)
        .with_context(|| format!("failed to read {}", args.rig.display()))?;
    let mut rig: RigIR = serde_json::from_str(&raw_rig)?;

    if let Some(ov_path) = &args.overrides {
        let raw_ov = fs::read_to_string(ov_path)?;
        let overrides: EditorOverrides = serde_json::from_str(&raw_ov)?;
        overrides.apply_to_rig(&mut rig);
    }

    let param_values: HashMap<String, [f32; 2]> = if let Some(p_path) = &args.params {
        serde_json::from_str(&fs::read_to_string(p_path)?)?
    } else {
        HashMap::new()
    };

    let mut textures: Vec<RgbaImage> = Vec::with_capacity(rig.textures.len());
    for tex_path in &rig.textures {
        let img = image::open(tex_path)
            .with_context(|| format!("failed to load texture {tex_path}"))?
            .to_rgba8();
        textures.push(img);
    }

    let preview = render_rig_preview(&rig, &param_values, &textures, args.wireframe, args.pivots);
    preview.save(&args.output)?;
    println!(
        "Rendered preview ({}x{}) with {} parameter(s) -> {}",
        preview.width(),
        preview.height(),
        rig.params.len(),
        args.output.display()
    );
    Ok(())
}
