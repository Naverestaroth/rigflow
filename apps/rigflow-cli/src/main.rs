use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use rigflow_core::IngestConfig;
use rigflow_ingest::{ingest_psd, IngestOptions};
use std::fs;
use std::path::PathBuf;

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
                let side = layer
                    .side
                    .map(|s| format!(" ({s})"))
                    .unwrap_or_default();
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
    }

    Ok(())
}
