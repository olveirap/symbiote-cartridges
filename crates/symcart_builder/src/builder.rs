use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use symcart_abi::{
    AssetManifestLock, BehavioralPolarity, CartridgeError, DeclaredAssetKind,
    ManifestationCartridge, PostureAxis, MAX_CARTRIDGE_UNCOMPRESSED_BYTES,
};

use crate::archive::{
    normalize_archive_path, relative_archive_path, write_deterministic_symcart_zip,
};
use crate::procedural::{encode_png_rgba8, ProceduralAtlasGenerator};
use crate::{build_in_memory_lock, verify_bundle_assets, CartridgeLoader};

/// Summary returned by [`CartridgeBuilder::scaffold_missing_assets`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildReport {
    pub cartridge_id: String,
    pub created_files: Vec<String>,
    pub existing_files: Vec<String>,
    pub total_assets: usize,
}

/// Deterministic Cartridge Compiler, Scaffolder & `.symcart` Asset Packager (`mod-05`).
pub struct CartridgeBuilder;

impl CartridgeBuilder {
    /// Reads `<src_dir>/manifest.yaml`, inspects all declared atlases, equipment overlays,
    /// icons, backdrops, and shaders, and generates deterministic placeholder PNGs/WGSL stubs
    /// for any missing files so cartridges can be compiled and visually debugged immediately.
    pub fn scaffold_missing_assets(src_dir: &Path) -> Result<BuildReport, CartridgeError> {
        let manifest_path = src_dir.join("manifest.yaml");
        let raw_yaml = fs::read_to_string(&manifest_path)
            .map_err(|e| CartridgeError::IoError(e.to_string()))?;
        let cartridge = CartridgeLoader::from_yaml_str(&raw_yaml)?;

        let declared = cartridge.declared_assets();
        let mut created_files = Vec::new();
        let mut existing_files = Vec::new();

        for asset_ref in &declared {
            let norm_path = normalize_archive_path(&asset_ref.path)?;
            let target_path = src_dir.join(&norm_path);
            if target_path.exists() {
                existing_files.push(norm_path);
                continue;
            }
            if let Some(parent) = target_path.parent() {
                fs::create_dir_all(parent).map_err(|e| CartridgeError::IoError(e.to_string()))?;
            }

            let bytes = synthesize_asset_bytes(
                &cartridge,
                asset_ref.kind,
                &norm_path,
                asset_ref.species_id.as_deref(),
            )?;
            fs::write(&target_path, bytes).map_err(|e| CartridgeError::IoError(e.to_string()))?;
            created_files.push(norm_path);
        }

        Ok(BuildReport {
            cartridge_id: cartridge.cartridge_id().to_string(),
            total_assets: declared.len(),
            created_files,
            existing_files,
        })
    }

    /// Runs full ABI v3.1.0 validation, verifies PNG cell dimensions and frame bounds,
    /// computes SHA-256 digests (`assets.lock.json`), and packages `<src_dir>` deterministically
    /// into `<out_file>.symcart`.
    pub fn compile_symcart(
        src_dir: &Path,
        out_file: &Path,
    ) -> Result<AssetManifestLock, CartridgeError> {
        let (lock, lock_bytes, zip_bytes) = Self::prepare_symcart_bytes(src_dir)?;
        fs::write(src_dir.join("assets.lock.json"), &lock_bytes)
            .map_err(|e| CartridgeError::IoError(e.to_string()))?;

        if let Some(parent) = out_file.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| CartridgeError::IoError(e.to_string()))?;
            }
        }
        fs::write(out_file, zip_bytes).map_err(|e| CartridgeError::IoError(e.to_string()))?;

        Ok(lock)
    }

    /// Validates declarative asset purity (allowlisting only `manifest.yaml`, `assets.lock.json`,
    /// `*.png`, and `*.wgsl`) and checks that compiled lock and `.symcart` bytes match `src_dir`
    /// and `out_file` deterministically without mutating disk.
    pub fn check_symcart_determinism(
        src_dir: &Path,
        out_file: &Path,
    ) -> Result<AssetManifestLock, CartridgeError> {
        let (lock, lock_bytes, zip_bytes) = Self::prepare_symcart_bytes(src_dir)?;
        let existing_lock = fs::read(src_dir.join("assets.lock.json"))
            .map_err(|e| CartridgeError::IoError(e.to_string()))?;
        if existing_lock != lock_bytes {
            return Err(CartridgeError::InvalidAssetLock(
                "assets.lock.json is out of date with source assets; rebuild cartridge".to_string(),
            ));
        }
        let existing_zip =
            fs::read(out_file).map_err(|e| CartridgeError::IoError(e.to_string()))?;
        if existing_zip != zip_bytes {
            return Err(CartridgeError::InvalidArchive(format!(
                "Compiled archive '{}' does not match deterministic build output",
                out_file.display()
            )));
        }
        Ok(lock)
    }

    fn prepare_symcart_bytes(
        src_dir: &Path,
    ) -> Result<(AssetManifestLock, Vec<u8>, Vec<u8>), CartridgeError> {
        let manifest_path = src_dir.join("manifest.yaml");
        let manifest_bytes =
            fs::read(&manifest_path).map_err(|e| CartridgeError::IoError(e.to_string()))?;
        let raw_yaml = std::str::from_utf8(&manifest_bytes).map_err(|e| {
            CartridgeError::YamlParseError(format!("manifest.yaml is not valid UTF-8: {e}"))
        })?;
        let cartridge = CartridgeLoader::from_yaml_str(raw_yaml)?;

        let mut source_files = collect_directory_files(src_dir)?;
        enforce_cartridge_purity(&source_files)?;
        source_files.remove("assets.lock.json");
        if !source_files.contains_key("manifest.yaml") {
            source_files.insert("manifest.yaml".to_string(), manifest_bytes);
        }

        let (decoded_atlases, extra_png_dims) =
            verify_bundle_assets(&cartridge, &source_files, None)?;
        let lock =
            build_in_memory_lock(&cartridge, &source_files, &decoded_atlases, &extra_png_dims)?;

        let mut lock_json = serde_json::to_string_pretty(&lock)
            .map_err(|e| CartridgeError::InvalidAssetLock(e.to_string()))?;
        lock_json.push('\n');
        let lock_bytes = lock_json.into_bytes();

        let archive_total = lock
            .total_uncompressed_bytes
            .saturating_add(lock_bytes.len() as u64);
        if archive_total > MAX_CARTRIDGE_UNCOMPRESSED_BYTES {
            return Err(CartridgeError::ArchiveSizeExceeded {
                total_bytes: archive_total,
                max_bytes: MAX_CARTRIDGE_UNCOMPRESSED_BYTES,
            });
        }

        let mut archive_entries = source_files;
        archive_entries.insert("assets.lock.json".to_string(), lock_bytes.clone());
        let zip_bytes = write_deterministic_symcart_zip(&archive_entries)?;
        Ok((lock, lock_bytes, zip_bytes))
    }

    /// Extracts a compiled `.symcart` bundle back into an editable source directory after verifying
    /// every SHA-256 hash, manifest invariant, and PNG atlas dimension constraint.
    pub fn unpack_symcart(archive_path: &Path, dest_dir: &Path) -> Result<(), CartridgeError> {
        let loaded = CartridgeLoader::load_from_symcart(archive_path)?;
        fs::create_dir_all(dest_dir).map_err(|e| CartridgeError::IoError(e.to_string()))?;

        for (rel_path, bytes) in &loaded.vfs_files {
            let norm = normalize_archive_path(rel_path)?;
            let out_path = dest_dir.join(&norm);
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| CartridgeError::IoError(e.to_string()))?;
            }
            fs::write(&out_path, bytes).map_err(|e| CartridgeError::IoError(e.to_string()))?;
        }
        Ok(())
    }
}

pub(crate) fn is_allowed_cartridge_entry(rel_path: &str) -> bool {
    let lower = rel_path.to_ascii_lowercase();
    lower == "manifest.yaml"
        || lower == "assets.lock.json"
        || lower.ends_with(".png")
        || lower.ends_with(".wgsl")
}

pub(crate) fn enforce_cartridge_purity(
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<(), CartridgeError> {
    for path in files.keys() {
        if !is_allowed_cartridge_entry(path) {
            return Err(CartridgeError::InvalidArchive(format!(
                "Disallowed non-declarative file '{path}' in cartridge bundle"
            )));
        }
    }
    Ok(())
}

pub(crate) fn collect_directory_files(
    root: &Path,
) -> Result<BTreeMap<String, Vec<u8>>, CartridgeError> {
    if !root.is_dir() {
        return Err(CartridgeError::IoError(format!(
            "Source directory '{}' does not exist",
            root.display()
        )));
    }
    let mut files = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    let mut running_bytes: u64 = 0;

    while let Some(dir) = stack.pop() {
        let mut entries: Vec<_> = fs::read_dir(&dir)
            .map_err(|e| CartridgeError::IoError(e.to_string()))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| CartridgeError::IoError(e.to_string()))?;
        entries.sort_by_key(|e| e.file_name());

        for entry in entries {
            let path = entry.path();
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if name_str.starts_with('.') || name_str == "Thumbs.db" {
                continue;
            }
            let file_type = entry
                .file_type()
                .map_err(|e| CartridgeError::IoError(e.to_string()))?;
            if file_type.is_dir() {
                stack.push(path);
            } else if file_type.is_file() {
                let norm = relative_archive_path(root, &path)?;
                let meta = entry
                    .metadata()
                    .map_err(|e| CartridgeError::IoError(e.to_string()))?;
                running_bytes = running_bytes.saturating_add(meta.len());
                if running_bytes > MAX_CARTRIDGE_UNCOMPRESSED_BYTES {
                    return Err(CartridgeError::ArchiveSizeExceeded {
                        total_bytes: running_bytes,
                        max_bytes: MAX_CARTRIDGE_UNCOMPRESSED_BYTES,
                    });
                }
                let data = fs::read(&path).map_err(|e| CartridgeError::IoError(e.to_string()))?;
                if !is_allowed_cartridge_entry(&norm) {
                    return Err(CartridgeError::InvalidArchive(format!(
                        "Disallowed non-declarative file '{norm}' in cartridge source (only manifest.yaml, assets.lock.json, *.png, *.wgsl permitted)"
                    )));
                }
                files.insert(norm, data);
            }
        }
    }

    Ok(files)
}

pub(crate) fn synthesize_asset_bytes(
    cartridge: &ManifestationCartridge,
    kind: DeclaredAssetKind,
    norm_path: &str,
    species_id: Option<&str>,
) -> Result<Vec<u8>, CartridgeError> {
    match kind {
        DeclaredAssetKind::EntityAtlas => {
            let sp_id = species_id.ok_or_else(|| {
                CartridgeError::InvalidArchive(format!(
                    "Missing species_id for entity atlas '{norm_path}'"
                ))
            })?;
            let species = cartridge.species_registry.get(sp_id).ok_or_else(|| {
                CartridgeError::InvalidArchive(format!(
                    "Unknown species '{sp_id}' for entity atlas '{norm_path}'"
                ))
            })?;
            let domain_rgba = resolve_species_tint(cartridge, species);
            let buf = ProceduralAtlasGenerator::generate_species_atlas(sp_id, species, domain_rgba);
            encode_png_rgba8(buf.width, buf.height, &buf.rgba)
        }
        DeclaredAssetKind::EquipmentOverlay => {
            let (width, height, cell_size, tier_idx) =
                resolve_overlay_geometry(cartridge, norm_path, species_id);
            let buf = ProceduralAtlasGenerator::generate_overlay_atlas(
                tier_idx, width, height, cell_size,
            );
            encode_png_rgba8(buf.width, buf.height, &buf.rgba)
        }
        DeclaredAssetKind::Icon => {
            let rgba = resolve_icon_tint(cartridge, norm_path);
            let buf = ProceduralAtlasGenerator::generate_icon_png(norm_path, rgba, 24);
            encode_png_rgba8(buf.width, buf.height, &buf.rgba)
        }
        DeclaredAssetKind::Backdrop => {
            let buf = ProceduralAtlasGenerator::generate_backdrop_png(norm_path);
            encode_png_rgba8(buf.width, buf.height, &buf.rgba)
        }
        DeclaredAssetKind::Shader => {
            Ok(ProceduralAtlasGenerator::generate_wgsl_stub(norm_path).into_bytes())
        }
    }
}

pub(crate) fn resolve_species_tint(
    cartridge: &ManifestationCartridge,
    species: &symcart_abi::Species,
) -> [f32; 4] {
    if let Some(ref dom) = species.primary_domain {
        if let Some(lex) = cartridge.lexicon_map.domains.get(dom) {
            return lex.tint_rgba;
        }
        if let Some(def) = cartridge
            .header
            .register_allocation
            .active_domains
            .iter()
            .find(|d| d.domain_id == *dom)
        {
            if def.tint_rgba != [0.0, 0.0, 0.0, 0.0] {
                return def.tint_rgba;
            }
        }
    }
    species.atlas_descriptor.elemental_aura_tint
}

fn resolve_overlay_geometry(
    cartridge: &ManifestationCartridge,
    norm_path: &str,
    species_id: Option<&str>,
) -> (u32, u32, (u16, u16), usize) {
    if let Some(sp_id) = species_id {
        if let Some(sp) = cartridge.species_registry.get(sp_id) {
            let (w, h) = sp.atlas_descriptor.expected_pixel_dimensions();
            let idx = sp
                .atlas_descriptor
                .compositing
                .as_ref()
                .and_then(|c| c.equipment_overlay_paths.as_ref())
                .and_then(|arr| arr.iter().position(|p| p.trim() == norm_path))
                .unwrap_or(0);
            return (w, h, sp.atlas_descriptor.cell_size_px, idx);
        }
    }
    (256, 128, (32, 32), 0)
}

fn resolve_icon_tint(cartridge: &ManifestationCartridge, norm_path: &str) -> [f32; 4] {
    for dom in &cartridge.header.register_allocation.active_domains {
        if dom.icon.as_deref() == Some(norm_path) && dom.tint_rgba != [0.0, 0.0, 0.0, 0.0] {
            return dom.tint_rgba;
        }
    }
    for (dom_id, lex) in &cartridge.lexicon_map.domains {
        if lex.icon.as_deref() == Some(norm_path) || norm_path.contains(dom_id) {
            return lex.tint_rgba;
        }
    }
    for (posture, lex) in &cartridge.lexicon_map.postures {
        if lex.icon.as_deref() == Some(norm_path) {
            return match posture {
                PostureAxis::Preservation => [0.30, 0.72, 0.96, 1.0],
                PostureAxis::Adaptation => [0.32, 0.86, 0.64, 1.0],
                PostureAxis::Override => [0.84, 0.30, 0.65, 1.0],
                PostureAxis::Unbound => [0.88, 0.88, 0.94, 1.0],
            };
        }
    }
    for (pol, lex) in &cartridge.lexicon_map.polarities {
        if lex.icon.as_deref() == Some(norm_path) {
            return match pol {
                BehavioralPolarity::ValorVsAvoidance => [0.95, 0.42, 0.18, 1.0],
                BehavioralPolarity::TemperanceVsRecklessness => [0.28, 0.64, 0.95, 1.0],
                BehavioralPolarity::DiscernmentVsThrashing => [0.58, 0.86, 0.98, 1.0],
                BehavioralPolarity::IntegrityVsRationalization => [0.46, 0.84, 0.44, 1.0],
                BehavioralPolarity::ConstancyVsVolatility => [0.64, 0.70, 0.78, 1.0],
                BehavioralPolarity::ResilienceVsDespair => [0.98, 0.88, 0.42, 1.0],
                BehavioralPolarity::SynergyVsObsession => [0.96, 0.72, 0.94, 1.0],
            };
        }
    }
    if norm_path.contains("strain") || norm_path.contains("sweat") || norm_path.contains("mistake")
    {
        return [0.94, 0.44, 0.24, 1.0];
    }
    [0.72, 0.80, 0.90, 1.0]
}
