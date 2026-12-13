# Rigflow

Automatic 2D VTuber rigging pipeline (**1 anime illustration → Inochi2D `.inx` rig**), built in **Rust** for cross-platform performance (Windows, macOS, Linux).

See [PLAN.md](PLAN.md) for the full end-to-end architecture and roadmap.

## Current Status (Phase 1 — Ingest)

- Layered PSD parsing (`psd` crate)
- Semantic tag mapping: 23 See-through V3 tags + artist PSD heuristics (EN/ID) + JSON config overrides
- Automatic left/right splitting for paired facial parts (`eyewhite`, `irides`, `eyelash`, `eyebrow`)
- Tight bounding box cropping, `visible_area`, bottom-to-top `draw_order`, and `head_box` estimation
- `bundle.json`, cropped `layers/*.png`, and debug `contact_sheet.png` output

## Quick Start

### Option 1: Download Prebuilt Binary (Windows / macOS / Linux)
Download the latest `rigflow.exe` (Windows) or macOS/Linux binary from the **Actions** tab (build artifacts) or **Releases** page on GitHub.

### Option 2: Build from Source

Requires [Rust](https://rustup.rs/) (stable). Works natively on **Windows (MSVC/GNU)**, **macOS**, and **Linux**.

#### Windows (PowerShell)
```powershell
git clone https://github.com/Naverestaroth/rigflow.git
cd rigflow
cargo build --release
.\target\release\rigflow.exe ingest path\to\char.psd -o bundle
```

#### macOS / Linux
```bash
git clone https://github.com/Naverestaroth/rigflow.git
cd rigflow
cargo build --release
./target/release/rigflow ingest path/to/char.psd -o bundle
```

## CLI Usage

```bash
rigflow ingest <INPUT.psd> -o <OUTPUT_DIR> [--config overrides.json] [--no-contact-sheet] [--include-hidden]
```

### Optional Override Config (`overrides.json`)
```json
{
  "alpha_threshold": 8,
  "min_component_area": 16,
  "overrides": {
    "Layer 1": { "tag": "mouth", "side": null, "skip": false },
    "watermark": { "tag": "unknown", "skip": true }
  }
}
```

## License

Dual-licensed under MIT or Apache-2.0.
