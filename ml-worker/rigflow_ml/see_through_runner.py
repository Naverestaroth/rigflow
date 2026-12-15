from __future__ import annotations

import shutil
import subprocess
from pathlib import Path
from typing import Optional


def run_hf_space(
    image_path: Path,
    out_psd: Path,
    space_id: str = "24yearsold/see-through-demo",
) -> Path:
    """Runs See-through via Hugging Face Space (gradio_client)."""
    from gradio_client import Client, handle_file

    client = Client(space_id)
    result = client.predict(
        image=handle_file(str(image_path)),
        api_name="/predict",
    )
    psd_result = Path(result[0] if isinstance(result, (list, tuple)) else result)
    out_psd.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(psd_result, out_psd)
    return out_psd


def run_local_cuda(
    image_path: Path,
    out_psd: Path,
    see_through_repo: Path,
    extra_args: Optional[list[str]] = None,
) -> Path:
    """Runs See-through `inference_psd.py` on a local or cloud NVIDIA/CUDA GPU."""
    script = see_through_repo / "inference" / "scripts" / "inference_psd.py"
    if not script.exists():
        raise FileNotFoundError(f"See-through script not found: {script}")

    out_psd.parent.mkdir(parents=True, exist_ok=True)
    cmd = [
        "python",
        str(script),
        "--input",
        str(image_path),
        "--output",
        str(out_psd),
    ]
    if extra_args:
        cmd.extend(extra_args)
    subprocess.run(cmd, check=True)
    return out_psd
