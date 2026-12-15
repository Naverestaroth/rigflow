from __future__ import annotations

from pathlib import Path
from typing import Tuple
from PIL import Image


def prepare_square_and_head_crop(
    image_path: Path,
    out_dir: Path,
    target_size: int = 1280,
) -> Tuple[Path, Path]:
    """Pads an input PNG onto a white square canvas and creates an upper-body/head crop."""
    out_dir.mkdir(parents=True, exist_ok=True)
    img = Image.open(image_path).convert("RGBA")

    # Composite onto white background (See-through expects white/clean background).
    bg = Image.new("RGBA", img.size, (255, 255, 255, 255))
    bg.alpha_composite(img)
    rgb = bg.convert("RGB")

    max_dim = max(rgb.width, rgb.height)
    square = Image.new("RGB", (max_dim, max_dim), (255, 255, 255))
    paste_x = (max_dim - rgb.width) // 2
    paste_y = (max_dim - rgb.height) // 2
    square.paste(rgb, (paste_x, paste_y))

    full_resized = square.resize((target_size, target_size), Image.Resampling.LANCZOS)
    full_path = out_dir / "preprocessed_full.png"
    full_resized.save(full_path)

    # Heuristic head crop: upper-center 55% of the square.
    crop_box = (
        int(max_dim * 0.225),
        0,
        int(max_dim * 0.775),
        int(max_dim * 0.55),
    )
    head_crop = square.crop(crop_box).resize((target_size, target_size), Image.Resampling.LANCZOS)
    head_path = out_dir / "preprocessed_head.png"
    head_crop.save(head_path)

    return full_path, head_path
