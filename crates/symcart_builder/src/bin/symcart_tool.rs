use std::path::{Path, PathBuf};
use std::process::ExitCode;

use symcart_builder::{CartridgeBuilder, CartridgeLoader};

fn print_usage() {
    eprintln!(
        "symcart_tool — Digital Symbiote Cartridge Compiler & Validator (ABI v3.1.0)\n\
         \n\
         USAGE:\n\
           symcart_tool init-assets <src_dir>\n\
           symcart_tool validate <src_dir_or_symcart>\n\
           symcart_tool build <src_dir> [-o <out.symcart>] [--check]\n\
           symcart_tool unpack <in.symcart> -o <dest_dir>\n"
    );
}

fn parse_output_arg(args: &[String], flag_start_idx: usize) -> Result<Option<PathBuf>, String> {
    let mut i = flag_start_idx;
    let mut out = None;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--output" => {
                let Some(val) = args.get(i + 1) else {
                    return Err(format!("Missing value after '{}'", args[i]));
                };
                out = Some(PathBuf::from(val));
                i += 2;
            }
            other => return Err(format!("Unexpected argument '{other}'")),
        }
    }
    Ok(out)
}

fn run(args: &[String]) -> Result<(), String> {
    let Some(cmd) = args.get(1).map(String::as_str) else {
        print_usage();
        return Err("Missing subcommand".to_string());
    };

    if cmd == "-h" || cmd == "--help" || cmd == "help" {
        print_usage();
        return Ok(());
    }

    match cmd {
        "init-assets" => {
            let src_dir = args
                .get(2)
                .map(PathBuf::from)
                .ok_or_else(|| "Missing <src_dir> for init-assets".to_string())?;
            if args.len() > 3 {
                return Err(format!("Unexpected argument '{}'", args[3]));
            }
            let report = CartridgeBuilder::scaffold_missing_assets(&src_dir)
                .map_err(|e| format!("init-assets failed: {e:?}"))?;
            println!(
                "Scaffolded '{}': created {} asset(s), kept {} existing ({} total declared).",
                report.cartridge_id,
                report.created_files.len(),
                report.existing_files.len(),
                report.total_assets
            );
            Ok(())
        }
        "validate" => {
            let target = args
                .get(2)
                .map(PathBuf::from)
                .ok_or_else(|| "Missing <src_dir_or_symcart> for validate".to_string())?;
            if args.len() > 3 {
                return Err(format!("Unexpected argument '{}'", args[3]));
            }
            if target.is_dir() {
                let bundle = CartridgeLoader::load_from_dir(&target)
                    .map_err(|e| format!("Directory validation failed: {e:?}"))?;
                println!(
                    "Validated directory '{}': {} species, {} assets ({} bytes uncompressed).",
                    bundle.cartridge.cartridge_id(),
                    bundle.cartridge.species_registry.len(),
                    bundle.asset_lock.entries.len(),
                    bundle.total_uncompressed_bytes()
                );
            } else if target.extension().and_then(|e| e.to_str()) == Some("symcart") {
                let bundle = CartridgeLoader::load_from_symcart(&target)
                    .map_err(|e| format!("Archive validation failed: {e:?}"))?;
                println!(
                    "Validated archive '{}': {} species, {} verified assets ({} bytes uncompressed).",
                    bundle.cartridge.cartridge_id(),
                    bundle.cartridge.species_registry.len(),
                    bundle.asset_lock.entries.len(),
                    bundle.total_uncompressed_bytes()
                );
            } else {
                let cartridge = CartridgeLoader::load_and_validate(&target)
                    .map_err(|e| format!("Manifest validation failed: {e:?}"))?;
                println!(
                    "Validated manifest '{}': ABI {}, {} species.",
                    cartridge.cartridge_id(),
                    cartridge.header.contract_version,
                    cartridge.species_registry.len()
                );
            }
            Ok(())
        }
        "build" => {
            let src_dir = args
                .get(2)
                .map(PathBuf::from)
                .ok_or_else(|| "Missing <src_dir> for build".to_string())?;
            let mut check_only = false;
            let mut parsed_out = None;
            let mut i = 3;
            while i < args.len() {
                match args[i].as_str() {
                    "--check" => {
                        check_only = true;
                        i += 1;
                    }
                    "-o" | "--output" => {
                        let Some(val) = args.get(i + 1) else {
                            return Err(format!("Missing value after '{}'", args[i]));
                        };
                        parsed_out = Some(PathBuf::from(val));
                        i += 2;
                    }
                    other => return Err(format!("Unexpected argument '{other}'")),
                }
            }
            let out_file = match parsed_out {
                Some(path) => path,
                None => {
                    let stem = src_dir
                        .file_name()
                        .and_then(|s| s.to_str())
                        .ok_or_else(|| {
                            "Cannot infer output filename; pass -o <out.symcart>".to_string()
                        })?;
                    Path::new("cartridges").join(format!("{stem}.symcart"))
                }
            };
            if check_only {
                let lock = CartridgeBuilder::check_symcart_determinism(&src_dir, &out_file)
                    .map_err(|e| format!("build --check failed: {e:?}"))?;
                println!(
                    "Determinism OK '{}' ({} locked entries, {} bytes uncompressed, ABI {}).",
                    out_file.display(),
                    lock.entries.len(),
                    lock.total_uncompressed_bytes,
                    lock.contract_version
                );
            } else {
                let lock = CartridgeBuilder::compile_symcart(&src_dir, &out_file)
                    .map_err(|e| format!("build failed: {e:?}"))?;
                println!(
                    "Built '{}' ({} locked entries, {} bytes uncompressed, ABI {}).",
                    out_file.display(),
                    lock.entries.len(),
                    lock.total_uncompressed_bytes,
                    lock.contract_version
                );
            }
            Ok(())
        }
        "unpack" => {
            let in_archive = args
                .get(2)
                .map(PathBuf::from)
                .ok_or_else(|| "Missing <in.symcart> for unpack".to_string())?;
            let dest_dir = parse_output_arg(args, 3)?
                .ok_or_else(|| "Missing -o <dest_dir> for unpack".to_string())?;
            CartridgeBuilder::unpack_symcart(&in_archive, &dest_dir)
                .map_err(|e| format!("unpack failed: {e:?}"))?;
            println!(
                "Unpacked '{}' -> '{}'.",
                in_archive.display(),
                dest_dir.display()
            );
            Ok(())
        }
        other => {
            print_usage();
            Err(format!("Unknown subcommand '{other}'"))
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}
