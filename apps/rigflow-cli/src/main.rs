use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use rigflow_core::{IngestConfig, LayerBundle};
use rigflow_export::{build_static_rig, export_rig_to_inx};
use rigflow_ingest::{ingest_psd, IngestOptions};
use rigflow_mesh::{mesh_bundle, LayerMesh, MeshOptions};
use rigflow_qa::remediate_rig;
use rigflow_rig::{auto_rig, RigConfig};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Parser, Debug)]
#[command(
    name = "rigflow",
    version,
    about = "Automatic 2D VTuber rigging pipeline (Inochi2D)"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Parse a layered PSD into a normalized LayerBundle (bundle.json + layers/*.png)
    Ingest {
        /// Path to input .psd file
        input: PathBuf,

        /// Output directory for the LayerBundle
        #[arg(short, long, default_value = "bundle")]
        output: PathBuf,

        /// Optional JSON config file with layer tag/side overrides
        #[arg(short, long)]
        config: Option<PathBuf>,

        /// Skip generating debug contact_sheet.png
        #[arg(long)]
        no_contact_sheet: bool,

        /// Include hidden PSD layers
        #[arg(long)]
        include_hidden: bool,
    },
    /// Generate adaptive 2D triangle meshes from an ingested LayerBundle
    Mesh {
        /// Path to LayerBundle directory (containing bundle.json)
        bundle: PathBuf,

        /// Output directory for meshes.json, meshes/, and wireframes/
        #[arg(short, long, default_value = "mesh_out")]
        output: PathBuf,

        /// Minimum alpha value [0..=255] considered inside a layer
        #[arg(long, default_value_t = 8)]
        alpha_threshold: u8,

        /// Skip generating debug wireframe overlay PNGs
        #[arg(long)]
        no_wireframe: bool,
    },
    /// Export a static Inochi2D (.inx) puppet from a LayerBundle
    Export {
        /// Path to LayerBundle directory
        bundle: PathBuf,

        /// Output .inx puppet file
        #[arg(short, long, default_value = "puppet.inx")]
        output: PathBuf,

        /// Optional pre-generated mesh directory (runs meshing if omitted)
        #[arg(long)]
        meshes: Option<PathBuf>,

        /// Optional directory to also write unpacked payload.json + textures/
        #[arg(long)]
        dump_dir: Option<PathBuf>,
    },
    /// Generate an animated rule-based RigIR (rig.json) from a LayerBundle
    Rig {
        /// Path to LayerBundle directory
        bundle: PathBuf,

        /// Output directory for rig.json and meshes
        #[arg(short, long, default_value = "rig_out")]
        output: PathBuf,
    },
    /// Full PSD -> .inx pipeline (ingest -> mesh -> rig -> QA -> export)
    Build {
        /// Path to input .psd file
        input: PathBuf,

        /// Output .inx puppet file
        #[arg(short, long, default_value = "puppet.inx")]
        output: PathBuf,

        /// Working directory for intermediate bundle/meshes/rig
        #[arg(long, default_value = ".rigflow_build")]
        work_dir: PathBuf,

        /// Optional JSON config file with layer tag/side overrides
        #[arg(short, long)]
        config: Option<PathBuf>,
    },
    /// End-to-end single PNG -> .inx pipeline (ml-worker See-through -> build)
    Bake {
        /// Path to input character .png file
        input: PathBuf,

        /// Output .inx puppet file
        #[arg(short, long, default_value = "puppet.inx")]
        output: PathBuf,

        /// ML worker backend: hf (HuggingFace Space) or local (CUDA)
        #[arg(long, default_value = "hf")]
        backend: String,

        /// Working directory for intermediate PSD and bundle artifacts
        #[arg(long, default_value = ".rigflow_bake")]
        work_dir: PathBuf,
    },
}

fn load_bundle_and_meshes(
    bundle_dir: &Path,
    mesh_dir: &Path,
) -> Result<(LayerBundle, Vec<LayerMesh>)> {
    let raw_bundle = fs::read_to_string(bundle_dir.join("bundle.json"))
        .with_context(|| format!("failed to read {}", bundle_dir.join("bundle.json").display()))?;
    let bundle: LayerBundle = serde_json::from_str(&raw_bundle)?;

    let mesh_manifest = if mesh_dir.join("meshes.json").exists() {
        let raw = fs::read_to_string(mesh_dir.join("meshes.json"))?;
        serde_json::from_str(&raw)?
    } else {
        mesh_bundle(bundle_dir, mesh_dir, &MeshOptions::default())?
    };

    let mut meshes = Vec::with_capacity(mesh_manifest.layers.len());
    for entry in &mesh_manifest.layers {
        let raw_mesh = fs::read_to_string(mesh_dir.join(&entry.mesh_file))?;
        let m: LayerMesh = serde_json::from_str(&raw_mesh)?;
        meshes.push(m);
    }
    Ok((bundle, meshes))
}

fn run_build(input: &Path, output: &Path, work_dir: &Path, config: Option<&Path>) -> Result<()> {
    let ingest_config = if let Some(cfg_path) = config {
        let raw = fs::read_to_string(cfg_path)
            .with_context(|| format!("failed to read config {}", cfg_path.display()))?;
        serde_json::from_str::<IngestConfig>(&raw)?
    } else {
        IngestConfig::default()
    };

    let bundle_dir = work_dir.join("bundle");
    let mesh_dir = work_dir.join("meshes");
    let ingest_opts = IngestOptions {
        config: ingest_config,
        write_contact_sheet: true,
        include_hidden: false,
    };

    let bundle = ingest_psd(input, &bundle_dir, &ingest_opts)?;
    let _manifest = mesh_bundle(&bundle_dir, &mesh_dir, &MeshOptions::default())?;
    let (_, meshes) = load_bundle_and_meshes(&bundle_dir, &mesh_dir)?;

    let mut rig = auto_rig(&bundle, &meshes, Some(&bundle_dir), &RigConfig::default())?;
    let qa = remediate_rig(&mut rig, 4);
    fs::write(
        work_dir.join("rig.json"),
        serde_json::to_string_pretty(&rig)?,
    )?;

    export_rig_to_inx(&rig, output, Some(&work_dir.join("dump")))?;
    println!(
        "Built {} ({} parts, {} params, QA passed={}) -> {}",
        rig.meta.name,
        rig.part_count(),
        rig.params.len(),
        qa.passed,
        output.display()
    );
    Ok(())
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Ingest {
            input,
            output,
            config,
            no_contact_sheet,
            include_hidden,
        } => {
            let ingest_config = if let Some(cfg_path) = config {
                let raw = fs::read_to_string(&cfg_path)
                    .with_context(|| format!("failed to read config {}", cfg_path.display()))?;
                serde_json::from_str::<IngestConfig>(&raw)
                    .with_context(|| format!("failed to parse config {}", cfg_path.display()))?
            } else {
                IngestConfig::default()
            };

            let options = IngestOptions {
                config: ingest_config,
                write_contact_sheet: !no_contact_sheet,
                include_hidden,
            };

            let bundle = ingest_psd(&input, &output, &options)
                .with_context(|| format!("failed to ingest {}", input.display()))?;

            println!(
                "Ingested {} ({}, {}x{}) -> {}",
                bundle.source.file,
                bundle.source.kind,
                bundle.source.size[0],
                bundle.source.size[1],
                output.display()
            );
            if let Some(hb) = bundle.head_box {
                println!("Estimated head_box: {:?}", hb);
            }
            println!("Extracted {} layer(s):", bundle.layers.len());
            for layer in &bundle.layers {
                let side = layer.side.map(|s| format!(" ({s})")).unwrap_or_default();
                println!(
                    "  #{:02} {:<20} tag={:<12}{} bbox={:?} area={} -> {}",
                    layer.draw_order,
                    layer.id,
                    layer.tag.as_str(),
                    side,
                    layer.bbox,
                    layer.visible_area,
                    layer.file
                );
            }
            if options.write_contact_sheet {
                println!(
                    "Contact sheet written to {}",
                    output.join("contact_sheet.png").display()
                );
            }
        }
        Commands::Mesh {
            bundle,
            output,
            alpha_threshold,
            no_wireframe,
        } => {
            let options = MeshOptions {
                alpha_threshold,
                write_wireframe: !no_wireframe,
                ..MeshOptions::default()
            };
            let manifest = mesh_bundle(&bundle, &output, &options)
                .with_context(|| format!("failed to mesh bundle {}", bundle.display()))?;

            println!(
                "Meshed {} layer(s) from {} -> {}",
                manifest.layers.len(),
                bundle.display(),
                output.display()
            );
            for entry in &manifest.layers {
                let q = &entry.quality;
                println!(
                    "  {:<20} tag={:<12} verts={:<4} tris={:<4} min_ang={:>5.1}° budget={}",
                    entry.layer_id,
                    entry.tag.as_str(),
                    q.vertex_count,
                    q.triangle_count,
                    q.min_angle_deg,
                    if q.within_budget { "ok" } else { "over" }
                );
            }
        }
        Commands::Export {
            bundle,
            output,
            meshes,
            dump_dir,
        } => {
            let mesh_dir = meshes.unwrap_or_else(|| bundle.join("meshes_tmp"));
            let (bundle_data, mesh_vec) = load_bundle_and_meshes(&bundle, &mesh_dir)?;
            let rig = build_static_rig(&bundle_data, &mesh_vec, Some(&bundle))?;
            export_rig_to_inx(&rig, &output, dump_dir.as_deref())?;
            println!(
                "Exported static puppet ({} parts) -> {}",
                rig.part_count(),
                output.display()
            );
        }
        Commands::Rig { bundle, output } => {
            fs::create_dir_all(&output)?;
            let mesh_dir = output.join("meshes");
            let (bundle_data, mesh_vec) = load_bundle_and_meshes(&bundle, &mesh_dir)?;
            let mut rig = auto_rig(&bundle_data, &mesh_vec, Some(&bundle), &RigConfig::default())?;
            let qa = remediate_rig(&mut rig, 4);
            let rig_path = output.join("rig.json");
            fs::write(&rig_path, serde_json::to_string_pretty(&rig)?)?;
            println!(
                "Rigged {} ({} params, QA passed={}) -> {}",
                rig.meta.name,
                rig.params.len(),
                qa.passed,
                rig_path.display()
            );
        }
        Commands::Build {
            input,
            output,
            work_dir,
            config,
        } => {
            run_build(&input, &output, &work_dir, config.as_deref())?;
        }
        Commands::Bake {
            input,
            output,
            backend,
            work_dir,
        } => {
            fs::create_dir_all(&work_dir)?;
            let psd_out = work_dir.join("decomposed.psd");
            let status = Command::new("uv")
                .args(["run", "--project", "ml-worker", "rigflow-ml", "decompose"])
                .arg(&input)
                .arg("-o")
                .arg(&psd_out)
                .args(["--backend", &backend])
                .status()
                .context("failed to invoke `uv run rigflow-ml decompose`")?;
            anyhow::ensure!(status.success(), "ml-worker decompose failed");
            run_build(&psd_out, &output, &work_dir, None)?;
        }
    }

    Ok(())
}
