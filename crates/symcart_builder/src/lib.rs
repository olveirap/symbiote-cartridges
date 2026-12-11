use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub use symbiote_core::CartridgeValidator;
use symbiote_core::{
    AssetLockEntry, AssetManifestLock, CartridgeContractError, CartridgeError,
    CompiledCartridgeBinding, DeclaredAssetKind, ManifestationCartridge, CARTRIDGE_ABI_VERSION,
    MAX_CARTRIDGE_UNCOMPRESSED_BYTES,
};

mod archive;
pub mod builder;
pub mod procedural;

pub use builder::{BuildReport, CartridgeBuilder};
pub use procedural::{ProceduralAtlasGenerator, RgbaSpriteBuffer};

use crate::archive::{normalize_archive_path, read_symcart_zip_raw};
use crate::builder::{collect_directory_files, synthesize_asset_bytes};
use crate::procedural::{decode_png_rgba8, sha256_hex, validate_atlas_png_bytes};

/// Options controlling unpacked directory loading (`CartridgeLoader::load_from_dir_with_options`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct CartridgeLoadOptions {
    /// When `true` in dev mode, missing PNG/shader assets are synthesized in memory via `ProceduralAtlasGenerator`.
    /// Existing PNGs with invalid cell dimensions still fail strictly with `InvalidAtlasDimensions`.
    pub allow_procedural_fallback: bool,
}

/// Verified in-memory Virtual File System bundle mounted from a `.symcart` archive or unpacked source directory.
#[derive(Clone, Debug)]
pub struct LoadedCartridgeBundle {
    pub cartridge: ManifestationCartridge,
    pub binding: CompiledCartridgeBinding,
    pub asset_lock: AssetManifestLock,
    pub vfs_files: BTreeMap<String, Vec<u8>>,
    pub decoded_atlases: BTreeMap<String, RgbaSpriteBuffer>,
}

impl LoadedCartridgeBundle {
    /// Looks up raw asset bytes inside the mounted cartridge VFS.
    pub fn get_asset(&self, archive_path: &str) -> Option<&[u8]> {
        self.vfs_files.get(archive_path).map(|v| v.as_slice())
    }

    /// Looks up a decoded RGBA8 sprite sheet or equipment overlay buffer inside the mounted cartridge.
    pub fn get_atlas_rgba(&self, atlas_path: &str) -> Option<&RgbaSpriteBuffer> {
        self.decoded_atlases.get(atlas_path)
    }

    /// Returns total uncompressed asset payload bytes recorded in `assets.lock.json`.
    pub fn total_uncompressed_bytes(&self) -> u64 {
        self.asset_lock.total_uncompressed_bytes
    }
}

/// Declarative `ManifestationCartridge` ABI v3.1.0 loader, VFS verifier, and referential integrity validator.
pub struct CartridgeLoader;

impl CartridgeLoader {
    /// Loads and validates a `ManifestationCartridge` from a `.symcart` archive, unpacked source directory, or YAML file.
    pub fn load_and_validate(bundle_path: &Path) -> Result<ManifestationCartridge, CartridgeError> {
        if bundle_path.extension().and_then(|e| e.to_str()) == Some("symcart") {
            return Self::load_from_symcart(bundle_path).map(|b| b.cartridge);
        }
        if bundle_path.is_dir() {
            let manifest_candidate = bundle_path.join("manifest.yaml");
            if manifest_candidate.exists() {
                return Self::load_from_dir_with_options(
                    bundle_path,
                    CartridgeLoadOptions {
                        allow_procedural_fallback: true,
                    },
                )
                .map(|b| b.cartridge);
            }
            let yaml_path = bundle_path.join("cartridge.yaml");
            let raw_yaml =
                fs::read_to_string(&yaml_path).map_err(|e| CartridgeError::IoError(e.to_string()))?;
            return Self::from_yaml_str(&raw_yaml);
        }

        let raw_yaml =
            fs::read_to_string(bundle_path).map_err(|e| CartridgeError::IoError(e.to_string()))?;
        Self::from_yaml_str(&raw_yaml)
    }

    /// Parses and validates a `ManifestationCartridge` from a YAML string, executing the full
    /// ABI v3.x boot handshake and referential integrity check.
    pub fn from_yaml_str(raw_yaml: &str) -> Result<ManifestationCartridge, CartridgeError> {
        let cartridge: ManifestationCartridge = serde_yaml::from_str(raw_yaml)
            .map_err(|e| CartridgeError::YamlParseError(e.to_string()))?;

        Self::validate_referential_integrity(&cartridge)?;
        Ok(cartridge)
    }

    /// Mounts a compiled self-contained `.symcart` archive into memory and verifies checksums,
    /// SHA-256 digests, ABI v3.1.0 referential integrity, and PNG cell dimensions.
    pub fn load_from_symcart(archive_path: &Path) -> Result<LoadedCartridgeBundle, CartridgeError> {
        let meta = fs::metadata(archive_path).map_err(|e| CartridgeError::IoError(e.to_string()))?;
        if meta.len() > MAX_CARTRIDGE_UNCOMPRESSED_BYTES.saturating_add(1_048_576) {
            return Err(CartridgeError::ArchiveSizeExceeded {
                total_bytes: meta.len(),
                max_bytes: MAX_CARTRIDGE_UNCOMPRESSED_BYTES,
            });
        }
        let archive_bytes =
            fs::read(archive_path).map_err(|e| CartridgeError::IoError(e.to_string()))?;
        let (raw_entries, total_archive_bytes) = read_symcart_zip_raw(&archive_bytes)?;

        if total_archive_bytes > MAX_CARTRIDGE_UNCOMPRESSED_BYTES {
            return Err(CartridgeError::ArchiveSizeExceeded {
                total_bytes: total_archive_bytes,
                max_bytes: MAX_CARTRIDGE_UNCOMPRESSED_BYTES,
            });
        }

        let lock_entry = raw_entries.get("assets.lock.json").ok_or_else(|| {
            CartridgeError::InvalidAssetLock("Missing assets.lock.json in .symcart archive".into())
        })?;
        if crc32fast::hash(&lock_entry.data) != lock_entry.expected_crc32 {
            return Err(CartridgeError::InvalidAssetLock(
                "CRC-32 mismatch on assets.lock.json".into(),
            ));
        }
        let asset_lock: AssetManifestLock =
            serde_json::from_slice(&lock_entry.data).map_err(|e| {
                CartridgeError::InvalidAssetLock(format!("Failed parsing assets.lock.json: {e}"))
            })?;
        if !asset_lock
            .contract_version
            .trim()
            .trim_start_matches('^')
            .starts_with("3.")
        {
            return Err(CartridgeError::InvalidAssetLock(format!(
                "Unsupported lockfile contract_version '{}'",
                asset_lock.contract_version
            )));
        }
        if asset_lock.total_uncompressed_bytes > MAX_CARTRIDGE_UNCOMPRESSED_BYTES {
            return Err(CartridgeError::ArchiveSizeExceeded {
                total_bytes: asset_lock.total_uncompressed_bytes,
                max_bytes: MAX_CARTRIDGE_UNCOMPRESSED_BYTES,
            });
        }

        for (locked_path, locked_meta) in &asset_lock.entries {
            let norm = normalize_archive_path(locked_path)?;
            let Some(extracted) = raw_entries.get(&norm) else {
                return Err(CartridgeError::MissingAssetPath(norm));
            };
            let actual_sha = sha256_hex(&extracted.data);
            if actual_sha != locked_meta.sha256_hex
                || (extracted.data.len() as u64) != locked_meta.byte_len
            {
                return Err(CartridgeError::AssetHashMismatch {
                    path: norm,
                    expected_sha256: locked_meta.sha256_hex.clone(),
                    actual_sha256: actual_sha,
                });
            }
        }

        for (archive_path, extracted) in &raw_entries {
            if archive_path == "assets.lock.json" {
                continue;
            }
            if !asset_lock.entries.contains_key(archive_path) {
                return Err(CartridgeError::InvalidAssetLock(format!(
                    "Unverified file '{archive_path}' missing from assets.lock.json"
                )));
            }
            if crc32fast::hash(&extracted.data) != extracted.expected_crc32 {
                return Err(CartridgeError::InvalidArchive(format!(
                    "CRC-32 mismatch for '{archive_path}'"
                )));
            }
        }

        let manifest_entry = raw_entries.get("manifest.yaml").ok_or_else(|| {
            CartridgeError::InvalidArchive("Missing manifest.yaml in .symcart archive".into())
        })?;
        let raw_yaml = std::str::from_utf8(&manifest_entry.data).map_err(|e| {
            CartridgeError::YamlParseError(format!("manifest.yaml is not valid UTF-8: {e}"))
        })?;
        let cartridge: ManifestationCartridge = serde_yaml::from_str(raw_yaml)
            .map_err(|e| CartridgeError::YamlParseError(e.to_string()))?;
        let binding = Self::validate_referential_integrity(&cartridge)?;

        let mut vfs_files = BTreeMap::new();
        for (path, entry) in raw_entries {
            vfs_files.insert(path, entry.data);
        }

        let (decoded_atlases, _) =
            verify_bundle_assets(&cartridge, &vfs_files, Some(&asset_lock))?;

        Ok(LoadedCartridgeBundle {
            cartridge,
            binding,
            asset_lock,
            vfs_files,
            decoded_atlases,
        })
    }

    /// Loads an unpacked source directory (`<source_dir>/manifest.yaml` + assets) strictly.
    pub fn load_from_dir(source_dir: &Path) -> Result<LoadedCartridgeBundle, CartridgeError> {
        Self::load_from_dir_with_options(source_dir, CartridgeLoadOptions::default())
    }

    /// Loads an unpacked source directory with explicit dev options (`allow_procedural_fallback`).
    pub fn load_from_dir_with_options(
        source_dir: &Path,
        options: CartridgeLoadOptions,
    ) -> Result<LoadedCartridgeBundle, CartridgeError> {
        let manifest_path = source_dir.join("manifest.yaml");
        let raw_yaml =
            fs::read_to_string(&manifest_path).map_err(|e| CartridgeError::IoError(e.to_string()))?;
        let cartridge: ManifestationCartridge = serde_yaml::from_str(&raw_yaml)
            .map_err(|e| CartridgeError::YamlParseError(e.to_string()))?;
        let binding = Self::validate_referential_integrity(&cartridge)?;

        let mut vfs_files = collect_directory_files(source_dir)?;
        let existing_lock: Option<AssetManifestLock> = if !options.allow_procedural_fallback {
            if let Some(lock_bytes) = vfs_files.get("assets.lock.json") {
                let parsed: AssetManifestLock = serde_json::from_slice(lock_bytes).map_err(|e| {
                    CartridgeError::InvalidAssetLock(format!("Failed parsing assets.lock.json: {e}"))
                })?;
                if parsed.total_uncompressed_bytes > MAX_CARTRIDGE_UNCOMPRESSED_BYTES {
                    return Err(CartridgeError::ArchiveSizeExceeded {
                        total_bytes: parsed.total_uncompressed_bytes,
                        max_bytes: MAX_CARTRIDGE_UNCOMPRESSED_BYTES,
                    });
                }
                for (locked_path, locked_meta) in &parsed.entries {
                    let norm = normalize_archive_path(locked_path)?;
                    let Some(bytes) = vfs_files.get(&norm) else {
                        return Err(CartridgeError::MissingAssetPath(norm));
                    };
                    let actual_sha = sha256_hex(bytes);
                    if actual_sha != locked_meta.sha256_hex
                        || (bytes.len() as u64) != locked_meta.byte_len
                    {
                        return Err(CartridgeError::AssetHashMismatch {
                            path: norm,
                            expected_sha256: locked_meta.sha256_hex.clone(),
                            actual_sha256: actual_sha,
                        });
                    }
                }
                Some(parsed)
            } else {
                None
            }
        } else {
            None
        };

        if options.allow_procedural_fallback {
            for asset_ref in cartridge.declared_assets() {
                let norm = normalize_archive_path(&asset_ref.path)?;
                if let std::collections::btree_map::Entry::Vacant(slot) = vfs_files.entry(norm) {
                    let bytes = synthesize_asset_bytes(
                        &cartridge,
                        asset_ref.kind,
                        slot.key(),
                        asset_ref.species_id.as_deref(),
                    )?;
                    slot.insert(bytes);
                }
            }
        }

        let (decoded_atlases, extra_png_dims) =
            verify_bundle_assets(&cartridge, &vfs_files, existing_lock.as_ref())?;

        let asset_lock = if let Some(lock) = existing_lock {
            lock
        } else {
            build_in_memory_lock(&cartridge, &vfs_files, &decoded_atlases, &extra_png_dims)?
        };

        if asset_lock.total_uncompressed_bytes > MAX_CARTRIDGE_UNCOMPRESSED_BYTES {
            return Err(CartridgeError::ArchiveSizeExceeded {
                total_bytes: asset_lock.total_uncompressed_bytes,
                max_bytes: MAX_CARTRIDGE_UNCOMPRESSED_BYTES,
            });
        }

        Ok(LoadedCartridgeBundle {
            cartridge,
            binding,
            asset_lock,
            vfs_files,
            decoded_atlases,
        })
    }

    pub fn register(
        cartridge: &ManifestationCartridge,
    ) -> Result<CompiledCartridgeBinding, CartridgeContractError> {
        CartridgeValidator::register(cartridge)
    }

    pub fn validate_referential_integrity(
        cartridge: &ManifestationCartridge,
    ) -> Result<CompiledCartridgeBinding, CartridgeContractError> {
        CartridgeValidator::validate_referential_integrity(cartridge)
    }
}

pub(crate) type DecodedAtlasMap = BTreeMap<String, RgbaSpriteBuffer>;
pub(crate) type PngDimensionMap = BTreeMap<String, (u16, u16)>;

pub(crate) fn verify_bundle_assets(
    cartridge: &ManifestationCartridge,
    vfs_files: &BTreeMap<String, Vec<u8>>,
    asset_lock: Option<&AssetManifestLock>,
) -> Result<(DecodedAtlasMap, PngDimensionMap), CartridgeError> {
    let mut decoded_atlases = BTreeMap::new();
    let mut extra_png_dims = BTreeMap::new();

    for asset_ref in cartridge.declared_assets() {
        let norm = normalize_archive_path(&asset_ref.path)?;
        let Some(bytes) = vfs_files.get(&norm) else {
            return Err(CartridgeError::MissingAssetPath(norm));
        };
        match asset_ref.kind {
            DeclaredAssetKind::EntityAtlas | DeclaredAssetKind::EquipmentOverlay => {
                let sp_id = asset_ref.species_id.as_deref().ok_or_else(|| {
                    CartridgeError::InvalidArchive(format!(
                        "Missing species_id for atlas '{norm}'"
                    ))
                })?;
                let species = cartridge.species_registry.get(sp_id).ok_or_else(|| {
                    CartridgeError::InvalidArchive(format!(
                        "Unknown species '{sp_id}' for atlas '{norm}'"
                    ))
                })?;
                let decoded = validate_atlas_png_bytes(bytes, &species.atlas_descriptor, &norm)?;
                if let Some(lock) = asset_lock {
                    if let Some(Some((lw, lh))) =
                        lock.entries.get(&norm).map(|e| e.dimensions_px)
                    {
                        if (lw as u32, lh as u32) != (decoded.width, decoded.height) {
                            return Err(CartridgeError::InvalidAtlasDimensions {
                                path: norm,
                                width: decoded.width,
                                height: decoded.height,
                                cell_size_px: species.atlas_descriptor.cell_size_px,
                                reason: format!(
                                    "PNG dimensions {}x{} do not match assets.lock.json {lw}x{lh}",
                                    decoded.width, decoded.height
                                ),
                            });
                        }
                    }
                }
                decoded_atlases.insert(norm, decoded);
            }
            DeclaredAssetKind::Icon | DeclaredAssetKind::Backdrop => {
                let decoded = decode_png_rgba8(bytes, &norm)?;
                if let Some(lock) = asset_lock {
                    if let Some(Some((lw, lh))) =
                        lock.entries.get(&norm).map(|e| e.dimensions_px)
                    {
                        if (lw as u32, lh as u32) != (decoded.width, decoded.height) {
                            return Err(CartridgeError::InvalidAssetLock(format!(
                                "PNG '{norm}' dimensions {}x{} do not match lock {lw}x{lh}",
                                decoded.width, decoded.height
                            )));
                        }
                    }
                }
                if decoded.width <= u16::MAX as u32 && decoded.height <= u16::MAX as u32 {
                    extra_png_dims.insert(norm, (decoded.width as u16, decoded.height as u16));
                }
            }
            DeclaredAssetKind::Shader => {}
        }
    }

    Ok((decoded_atlases, extra_png_dims))
}

pub(crate) fn build_in_memory_lock(
    cartridge: &ManifestationCartridge,
    vfs_files: &BTreeMap<String, Vec<u8>>,
    decoded_atlases: &DecodedAtlasMap,
    extra_png_dims: &PngDimensionMap,
) -> Result<AssetManifestLock, CartridgeError> {
    let mut entries = BTreeMap::new();
    let mut total_uncompressed_bytes: u64 = 0;

    for (path, bytes) in vfs_files {
        if path == "assets.lock.json" {
            continue;
        }
        let byte_len = bytes.len() as u64;
        total_uncompressed_bytes = total_uncompressed_bytes.saturating_add(byte_len);
        let dimensions_px = if let Some(buf) = decoded_atlases.get(path) {
            Some((buf.width as u16, buf.height as u16))
        } else if let Some(&dims) = extra_png_dims.get(path) {
            Some(dims)
        } else if path.ends_with(".png") {
            let decoded = decode_png_rgba8(bytes, path)?;
            (decoded.width <= u16::MAX as u32 && decoded.height <= u16::MAX as u32)
                .then_some((decoded.width as u16, decoded.height as u16))
        } else {
            None
        };
        entries.insert(
            path.clone(),
            AssetLockEntry {
                sha256_hex: sha256_hex(bytes),
                byte_len,
                dimensions_px,
            },
        );
    }

    Ok(AssetManifestLock {
        contract_version: if cartridge.header.contract_version.trim().is_empty() {
            CARTRIDGE_ABI_VERSION.to_string()
        } else {
            cartridge.header.contract_version.clone()
        },
        total_uncompressed_bytes,
        entries,
    })
}
