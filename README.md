# `symbiote-cartridges` — Cartridge Authoring & `.symcart` Inventory

Authoring, scaffolding, ABI v3.1.0 validation, and deterministic `.symcart` archive packaging for Digital Symbiote manifestation cartridges.

## Repository Layout
- `crates/symcart_builder/` — `CartridgeBuilder`, `CartridgeLoader`, `ProceduralAtlasGenerator`, and the `symcart_tool` CLI.
- `cartridges_src/` — Unpacked cartridge source trees (`manifest.yaml`, `icons/`, `atlases/`, `shaders/`).
- `cartridges/` — Compiled, SHA-256 locked `.symcart` bundles ready for distribution.
- `scripts/` — `build_cartridges.sh` and `build_cartridges.py` batch compilers.

## Quick Start

```sh
# Scaffold missing placeholder assets and compile all cartridges_src/* -> cartridges/*.symcart
./scripts/build_cartridges.sh --scaffold-missing

# Or cross-platform via Python:
python3 scripts/build_cartridges.py --scaffold-missing
```

### `symcart_tool` CLI
```sh
cargo run -p symcart_builder --bin symcart_tool -- init-assets cartridges_src/digimon_vpet_ref_v3
cargo run -p symcart_builder --bin symcart_tool -- validate cartridges_src/digimon_vpet_ref_v3/manifest.yaml
cargo run -p symcart_builder --bin symcart_tool -- build cartridges_src/digimon_vpet_ref_v3 -o cartridges/digimon_vpet_ref_v3.symcart
cargo run -p symcart_builder --bin symcart_tool -- validate cartridges/digimon_vpet_ref_v3.symcart
```
