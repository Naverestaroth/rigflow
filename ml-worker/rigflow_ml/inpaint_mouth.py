from __future__ import annotations

from pathlib import Path
from PIL import Image, ImageDraw


def generate_mouth_cavity(width: int, height: int, out_path: Path) -> Path:
    """Generates a fallback dark mouth cavity + tongue hint PNG when LaMa is unavailable."""
    img = Image.new("RGBA", (max(width, 8), max(height, 8)), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)

    w, h = img.size
    # Dark interior ellipse
    draw.ellipse([w * 0.1, h * 0.1, w * 0.9, h * 0.9], fill=(55, 22, 30, 255))
    # Subtle tongue highlight at bottom
    draw.ellipse([w * 0.25, h * 0.55, w * 0.75, h * 0.88], fill=(185, 95, 105, 255))

    out_path.parent.mkdir(parents=True, exist_ok=True)
    img.save(out_path)
    return out_path
