from __future__ import annotations

import argparse
from pathlib import Path

from rigflow_ml.preprocess import prepare_square_and_head_crop
from rigflow_ml.see_through_runner import run_hf_space, run_local_cuda


def main() -> None:
    parser = argparse.ArgumentParser(prog="rigflow-ml", description="Rigflow Python ML worker")
    sub = parser.add_subparsers(dest="command", required=True)

    dec = sub.add_parser("decompose", help="Decompose a single PNG into a layered PSD via See-through")
    dec.add_argument("input", type=Path, help="Input character PNG")
    dec.add_argument("-o", "--output", type=Path, required=True, help="Output .psd path")
    dec.add_argument("--backend", choices=["hf", "local"], default="hf")
    dec.add_argument("--see-through-repo", type=Path, default=Path("refs/see-through"))
    dec.add_argument("--work-dir", type=Path, default=Path(".rigflow_ml_work"))

    args = parser.parse_args()
    if args.command == "decompose":
        full_png, _head_png = prepare_square_and_head_crop(args.input, args.work_dir)
        if args.backend == "hf":
            run_hf_space(full_png, args.output)
        else:
            run_local_cuda(full_png, args.output, args.see_through_repo)
        print(f"Decomposed PSD written to {args.output}")


if __name__ == "__main__":
    main()
