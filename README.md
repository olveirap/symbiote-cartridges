# `symbiote-cartridges` — Cartridge ABI v3.1.0, Authoring & `.symcart` Inventory

Pure declarative ABI v3.1.0 contract crate, scaffolding toolchain, validation suite, and deterministic `.symcart` archive packaging for Digital Symbiote manifestation cartridges.

## Repository Workflow: Public Builder, Community & Private Cartridges

This repository is organized to support both **shared public/community cartridges** and **private local cartridges**:

- **Public builder & ABI (`crates/symcart_abi/`, `crates/symcart_builder/`):** Theme-agnostic, `#![no_std]` (`alloc`) ABI v3.1.0 contract crate plus `symcart_tool` CLI (`init-assets`, `validate`, `build`, `unpack`).
- **Shareable public cartridges (`cartridges_src/<id>/` → `cartridges/<id>.symcart`):** Original or permissively licensed cartridges tracked in Git and validated deterministically in CI (for example, `fantasy_tactics_guild_v3`).
- **Private local cartridges (`local_cartridges/src/<id>/` → `local_cartridges/dist/<id>.symcart`):** Gitignored workspace on your machine for iterating on personal or third-party-inspired themes without committing proprietary names, assets, or bundles.

## Repository Layout
- `crates/symcart_abi/` — Pure `#![no_std]` (`alloc`) ABI v3.1.0 contract types (`ManifestationCartridge`, `AtlasDescriptor`, `AssetManifestLock`, `CartridgeValidator`) and read-only evaluation traits (`CartridgeEvalState`, `SpiritBuffView`). Zero ML weights or semantic-provider dependencies.
- `crates/symcart_builder/` — `CartridgeBuilder`, `CartridgeLoader`, `ProceduralAtlasGenerator`, `symcart_tool` CLI, and purity/determinism integration tests.
- `cartridges_src/` — Unpacked public declarative cartridge source trees (`manifest.yaml`, `assets.lock.json`, `*.png`, `*.wgsl`).
- `cartridges/` — Compiled, SHA-256 locked public `.symcart` bundles verified deterministically in CI.
- `local_cartridges/` *(gitignored)* — Private local cartridge sources (`src/<id>/`) and compiled outputs (`dist/<id>.symcart`).
- `scripts/` — `build_cartridges.sh` (Unix), `build_cartridges.ps1` (Windows), and `build_cartridges.py` (cross-platform) batch compilers.

## Quick Start

### Public / Shareable Cartridges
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

### Private Local Cartridges (`local_cartridges/`)
Place your custom cartridge source folder at `local_cartridges/src/<my_cartridge>/manifest.yaml`, then run:

```sh
# Unix (skips cleanly if local_cartridges/src/ does not exist)
./scripts/build_cartridges.sh --scaffold-missing --local
./scripts/build_cartridges.sh --local --check
```

```powershell
# Windows PowerShell
./scripts/build_cartridges.ps1 -ScaffoldMissing -Local
./scripts/build_cartridges.ps1 -Local -Check
```

Compiled private bundles land in `local_cartridges/dist/<my_cartridge>.symcart` and stay untracked by Git.

### `symcart_tool` CLI
```sh
cargo run -p symcart_builder --bin symcart_tool -- init-assets cartridges_src/fantasy_tactics_guild_v3
cargo run -p symcart_builder --bin symcart_tool -- validate cartridges_src/fantasy_tactics_guild_v3
cargo run -p symcart_builder --bin symcart_tool -- build cartridges_src/fantasy_tactics_guild_v3 -o cartridges/fantasy_tactics_guild_v3.symcart
cargo run -p symcart_builder --bin symcart_tool -- build cartridges_src/fantasy_tactics_guild_v3 -o cartridges/fantasy_tactics_guild_v3.symcart --check
cargo run -p symcart_builder --bin symcart_tool -- validate cartridges/fantasy_tactics_guild_v3.symcart
```
