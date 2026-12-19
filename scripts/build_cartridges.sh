#!/usr/bin/env sh
set -eu

REPO_ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
SRC_ROOT="$REPO_ROOT/cartridges_src"
OUT_ROOT="$REPO_ROOT/cartridges"
SCAFFOLD_MISSING=0
CHECK_ONLY=0
USE_LOCAL=0

for arg in "$@"; do
  case "$arg" in
    --scaffold-missing)
      SCAFFOLD_MISSING=1
      ;;
    --check)
      CHECK_ONLY=1
      ;;
    --local)
      USE_LOCAL=1
      ;;
    -h|--help)
      echo "Usage: $0 [--scaffold-missing] [--check] [--local]"
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      exit 1
      ;;
  esac
done

if [ "$USE_LOCAL" -eq 1 ]; then
  SRC_ROOT="$REPO_ROOT/local_cartridges/src"
  OUT_ROOT="$REPO_ROOT/local_cartridges/dist"
  if [ ! -d "$SRC_ROOT" ]; then
    echo "No local private cartridges found at '$SRC_ROOT'; skipping."
    exit 0
  fi
fi

mkdir -p "$OUT_ROOT"

cargo build --manifest-path "$REPO_ROOT/Cargo.toml" -p symcart_builder --bin symcart_tool --locked

FOUND=0
for src_dir in "$SRC_ROOT"/*; do
  [ -d "$src_dir" ] || continue
  [ -f "$src_dir/manifest.yaml" ] || continue
  FOUND=1

  cartridge_id="$(basename "$src_dir")"
  out_symcart="$OUT_ROOT/${cartridge_id}.symcart"

  echo "=== Processing cartridge: $cartridge_id ==="
  if [ "$SCAFFOLD_MISSING" -eq 1 ]; then
    cargo run --quiet --manifest-path "$REPO_ROOT/Cargo.toml" -p symcart_builder --bin symcart_tool --locked -- \
      init-assets "$src_dir"
  fi

  if [ "$CHECK_ONLY" -eq 1 ]; then
    cargo run --quiet --manifest-path "$REPO_ROOT/Cargo.toml" -p symcart_builder --bin symcart_tool --locked -- \
      validate "$src_dir"
    cargo run --quiet --manifest-path "$REPO_ROOT/Cargo.toml" -p symcart_builder --bin symcart_tool --locked -- \
      build "$src_dir" -o "$out_symcart" --check
  else
    cargo run --quiet --manifest-path "$REPO_ROOT/Cargo.toml" -p symcart_builder --bin symcart_tool --locked -- \
      validate "$src_dir/manifest.yaml"
    cargo run --quiet --manifest-path "$REPO_ROOT/Cargo.toml" -p symcart_builder --bin symcart_tool --locked -- \
      build "$src_dir" -o "$out_symcart"
    cargo run --quiet --manifest-path "$REPO_ROOT/Cargo.toml" -p symcart_builder --bin symcart_tool --locked -- \
      validate "$src_dir"
  fi

  cargo run --quiet --manifest-path "$REPO_ROOT/Cargo.toml" -p symcart_builder --bin symcart_tool --locked -- \
    validate "$out_symcart"
done

if [ "$FOUND" -eq 0 ]; then
  echo "error: no cartridge manifests found under '$SRC_ROOT'" >&2
  exit 1
fi
