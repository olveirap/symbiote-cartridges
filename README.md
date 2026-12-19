# `symbiote-cartridges` — Cartridge ABI v3.1.0, Authoring & `.symcart` Inventory

Pure declarative ABI v3.1.0 contract crate, scaffolding toolchain, validation suite, and deterministic `.symcart` archive packaging for Digital Symbiote manifestation cartridges.

## Repository Layout
- `crates/symcart_abi/` — Pure `#![no_std]` (`alloc`) ABI v3.1.0 contract types (`ManifestationCartridge`, `AtlasDescriptor`, `AssetManifestLock`, `CartridgeValidator`) and read-only evaluation traits (`CartridgeEvalState`, `SpiritBuffView`). Zero ML weights or semantic-provider dependencies.
- `crates/symcart_builder/` — `CartridgeBuilder`, `CartridgeLoader`, `ProceduralAtlasGenerator`, `symcart_tool` CLI, and purity/determinism integration tests.
- `cartridges_src/` — Unpacked declarative cartridge source trees (`manifest.yaml`, `assets.lock.json`, `*.png`, `*.wgsl`).
- `cartridges/` — Compiled, SHA-256 locked `.symcart` bundles verified deterministically in CI.
- `scripts/` — `build_cartridges.sh` (Unix), `build_cartridges.ps1` (Windows), and `build_cartridges.py` (cross-platform) batch compilers.

## Quick Start

```sh
# Unix: validate source, rebuild .symcart bundles, and verify archives
./scripts/build_cartridges.sh

# Verify determinism without mutating assets.lock.json
./scripts/build_cartridges.sh --check
```

```powershell
# Windows PowerShell
./scripts/build_cartridges.ps1
./scripts/build_cartridges.ps1 -Check
```

### `symcart_tool` CLI
```sh
cargo run -p symcart_builder --bin symcart_tool -- init-assets cartridges_src/digimon_vpet_ref_v3
cargo run -p symcart_builder --bin symcart_tool -- validate cartridges_src/digimon_vpet_ref_v3
cargo run -p symcart_builder --bin symcart_tool -- build cartridges_src/digimon_vpet_ref_v3 -o cartridges/digimon_vpet_ref_v3.symcart
cargo run -p symcart_builder --bin symcart_tool -- build cartridges_src/digimon_vpet_ref_v3 -o cartridges/digimon_vpet_ref_v3.symcart --check
cargo run -p symcart_builder --bin symcart_tool -- validate cartridges/digimon_vpet_ref_v3.symcart
```
