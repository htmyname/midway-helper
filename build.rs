//! Embeds every icon in data/icons into the binary, so the app is a single .exe.

use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=data");

    let icons_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("data").join("icons");
    let mut entries: Vec<_> = fs::read_dir(&icons_dir)
        .expect("data/icons is missing: run tools/extract_data.py first")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .collect();
    entries.sort();

    let mut code = String::from("pub static ICONS: &[(&str, &[u8])] = &[\n");
    for path in entries {
        let stem = path.file_stem().unwrap().to_string_lossy();
        code.push_str(&format!("    ({stem:?}, include_bytes!({:?})),\n", path.display().to_string()));
    }
    code.push_str("];\n");

    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("icons.rs");
    fs::write(out, code).unwrap();
}
