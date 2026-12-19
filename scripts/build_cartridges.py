#!/usr/bin/env python3
"""Cross-platform builder for compiling cartridges_src/<id>/ into cartridges/<id>.symcart."""

from __future__ import annotations

import argparse
import subprocess
import sys
from pathlib import Path


def run_symcart_tool(repo_root: Path, tool_args: list[str], locked: bool) -> None:
    cmd = [
        "cargo",
        "run",
        "--quiet",
        "--manifest-path",
        str(repo_root / "Cargo.toml"),
        "-p",
        "symcart_builder",
        "--bin",
        "symcart_tool",
    ]
    if locked:
        cmd.append("--locked")
    cmd.append("--")
    cmd.extend(tool_args)
    subprocess.run(cmd, cwd=repo_root, check=True)


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Validate, optionally scaffold placeholder assets, and compile .symcart bundles."
    )
    parser.add_argument(
        "--scaffold-missing",
        action="store_true",
        help="Generate missing placeholder PNG sprite sheets, icons, backdrops, and WGSL stubs first.",
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="Verify deterministic rebuilds without mutating assets.lock.json or output bundles.",
    )
    parser.add_argument(
        "--local",
        action="store_true",
        help="Build private untracked cartridges from local_cartridges/src/ into local_cartridges/dist/.",
    )
    parser.add_argument(
        "--no-locked",
        action="store_true",
        help="Omit --locked when invoking cargo.",
    )
    args = parser.parse_args()
    locked = not args.no_locked

    repo_root = Path(__file__).resolve().parent.parent
    if args.local:
        src_root = repo_root / "local_cartridges" / "src"
        out_root = repo_root / "local_cartridges" / "dist"
        if not src_root.is_dir():
            print(f"No local private cartridges found at '{src_root}'; skipping.")
            return 0
    else:
        src_root = repo_root / "cartridges_src"
        out_root = repo_root / "cartridges"
    out_root.mkdir(parents=True, exist_ok=True)

    if not src_root.is_dir():
        print(f"error: source directory '{src_root}' does not exist", file=sys.stderr)
        return 1

    cartridge_dirs = sorted(
        d for d in src_root.iterdir() if d.is_dir() and (d / "manifest.yaml").is_file()
    )
    if not cartridge_dirs:
        print(f"error: no cartridge manifests found under '{src_root}'", file=sys.stderr)
        return 1

    build_cmd = [
        "cargo",
        "build",
        "--manifest-path",
        str(repo_root / "Cargo.toml"),
        "-p",
        "symcart_builder",
        "--bin",
        "symcart_tool",
    ]
    if locked:
        build_cmd.append("--locked")
    subprocess.run(build_cmd, cwd=repo_root, check=True)

    for src_dir in cartridge_dirs:
        cartridge_id = src_dir.name
        out_symcart = out_root / f"{cartridge_id}.symcart"
        print(f"=== Processing cartridge: {cartridge_id} ===")

        if args.scaffold_missing:
            run_symcart_tool(repo_root, ["init-assets", str(src_dir)], locked=locked)

        if args.check:
            run_symcart_tool(repo_root, ["validate", str(src_dir)], locked=locked)
            run_symcart_tool(
                repo_root,
                ["build", str(src_dir), "-o", str(out_symcart), "--check"],
                locked=locked,
            )
        else:
            run_symcart_tool(
                repo_root, ["validate", str(src_dir / "manifest.yaml")], locked=locked
            )
            run_symcart_tool(
                repo_root, ["build", str(src_dir), "-o", str(out_symcart)], locked=locked
            )
            run_symcart_tool(repo_root, ["validate", str(src_dir)], locked=locked)
        run_symcart_tool(repo_root, ["validate", str(out_symcart)], locked=locked)

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
