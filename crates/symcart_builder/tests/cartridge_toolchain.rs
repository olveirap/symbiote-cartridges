use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use symcart_abi::CartridgeError;
use symcart_builder::{CartridgeBuilder, CartridgeLoader};

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("repo root")
}

fn temp_dir(label: &str) -> std::path::PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("symcart_{label}_{}_{nonce}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn real_cartridges_validate_and_match_deterministic_build() {
    let root = repo_root();
    let src_root = root.join("cartridges_src");
    let mut ids: Vec<String> = fs::read_dir(&src_root)
        .expect("read cartridges_src")
        .filter_map(Result::ok)
        .filter(|e| e.path().join("manifest.yaml").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    ids.sort();
    assert!(!ids.is_empty(), "expected at least one public cartridge");
    for id in ids {
        let src_dir = src_root.join(&id);
        let out_file = root.join("cartridges").join(format!("{id}.symcart"));
        let bundle = CartridgeLoader::load_from_symcart(&out_file)
            .unwrap_or_else(|e| panic!("failed to load {id}.symcart: {e:?}"));
        assert_eq!(bundle.cartridge.header.contract_version, "3.1.0");
        assert!(bundle.asset_lock.entries.len() > 10);

        let dir_bundle = CartridgeLoader::load_from_dir(&src_dir)
            .unwrap_or_else(|e| panic!("failed to load dir {id}: {e:?}"));
        assert_eq!(dir_bundle.asset_lock.entries, bundle.asset_lock.entries);
    }
}

#[test]
fn rebuild_into_temp_archive_is_bit_for_bit_deterministic() {
    let root = repo_root();
    let work = temp_dir("determ");
    let src_copy = work.join("fantasy_tactics_guild_v3");
    let orig_symcart = root.join("cartridges/fantasy_tactics_guild_v3.symcart");

    CartridgeBuilder::unpack_symcart(&orig_symcart, &src_copy).expect("unpack");
    let built_a = work.join("a.symcart");
    let built_b = work.join("b.symcart");
    CartridgeBuilder::compile_symcart(&src_copy, &built_a).expect("build a");
    CartridgeBuilder::compile_symcart(&src_copy, &built_b).expect("build b");

    let bytes_a = fs::read(&built_a).unwrap();
    let bytes_b = fs::read(&built_b).unwrap();
    assert_eq!(bytes_a, bytes_b, ".symcart build must be deterministic");

    CartridgeBuilder::check_symcart_determinism(&src_copy, &built_a)
        .expect("check determinism passes on fresh build");

    let _ = fs::remove_dir_all(&work);
}

#[test]
fn purity_rejects_disallowed_model_weights_and_stray_files() {
    let root = repo_root();
    let work = temp_dir("purity");
    let src_copy = work.join("bad_cart");
    CartridgeBuilder::unpack_symcart(
        &root.join("cartridges/fantasy_tactics_guild_v3.symcart"),
        &src_copy,
    )
    .expect("unpack");

    fs::write(src_copy.join("weights.onnx"), b"fake-model-weights").unwrap();
    let err = CartridgeBuilder::compile_symcart(&src_copy, &work.join("out.symcart"))
        .expect_err("must reject .onnx weights inside cartridge");
    assert!(
        matches!(err, CartridgeError::InvalidArchive(ref msg) if msg.contains("weights.onnx")),
        "unexpected error: {err:?}"
    );

    fs::remove_file(src_copy.join("weights.onnx")).unwrap();
    fs::write(src_copy.join("notes.txt"), b"stray file").unwrap();
    let err2 = CartridgeBuilder::compile_symcart(&src_copy, &work.join("out.symcart"))
        .expect_err("must reject stray .txt file");
    assert!(matches!(err2, CartridgeError::InvalidArchive(_)));

    let _ = fs::remove_dir_all(&work);
}

#[test]
fn check_detects_tampered_archive_bytes() {
    let root = repo_root();
    let work = temp_dir("tamper");
    let src_copy = work.join("cart");
    let out = work.join("cart.symcart");
    CartridgeBuilder::unpack_symcart(
        &root.join("cartridges/fantasy_tactics_guild_v3.symcart"),
        &src_copy,
    )
    .expect("unpack");
    CartridgeBuilder::compile_symcart(&src_copy, &out).expect("build");

    let mut bytes = fs::read(&out).unwrap();
    let idx = bytes.len() / 2;
    bytes[idx] ^= 0xFF;
    fs::write(&out, &bytes).unwrap();

    let err = CartridgeBuilder::check_symcart_determinism(&src_copy, &out)
        .expect_err("tampered archive must fail determinism check");
    assert!(matches!(err, CartridgeError::InvalidArchive(_)));

    let err_load = CartridgeLoader::load_from_symcart(&out)
        .expect_err("tampered archive must fail strict load");
    assert!(matches!(
        err_load,
        CartridgeError::InvalidArchive(_)
            | CartridgeError::AssetHashMismatch { .. }
            | CartridgeError::InvalidAssetLock(_)
    ));

    let _ = fs::remove_dir_all(&work);
}
