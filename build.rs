//! Embeds every icon in data/icons into the binary, so the app is a single .exe.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

fn main() {
    println!("cargo:rerun-if-changed=data");
    println!("cargo:rerun-if-changed=assets/midway-helper.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_windows_icon();
    }

    let icons_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap())
        .join("data")
        .join("icons");
    let mut entries: Vec<_> = fs::read_dir(&icons_dir)
        .expect("data/icons is missing: run tools/extract_data.py first")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .collect();
    entries.sort();

    let mut code = String::from("pub static ICONS: &[(&str, &[u8])] = &[\n");
    for path in entries {
        let stem = path.file_stem().unwrap().to_string_lossy();
        code.push_str(&format!(
            "    ({stem:?}, include_bytes!({:?})),\n",
            path.display().to_string()
        ));
    }
    code.push_str("];\n");

    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("icons.rs");
    fs::write(out, code).unwrap();
}

fn embed_windows_icon() {
    let mut resource = winresource::WindowsResource::new();
    // Full version information, as ordinary Windows programs carry: antivirus heuristics
    // count its absence against unsigned executables. MinGW links a standard manifest
    // (run as the user, Windows 7-11) on its own.
    resource
        .set_icon("assets/midway-helper.ico")
        .set("ProductName", "Midway Helper")
        .set("FileDescription", "Midway Helper: recipe viewer for the Midway of Madness event in Dota 2")
        .set("InternalName", "midway-helper")
        .set("OriginalFilename", "midway-helper.exe")
        .set("LegalCopyright", "Midway Helper contributors. GPL-3.0-or-later.")
        .set("Comments", "https://github.com/htmyname/midway-helper");
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        // The project's MinGW configuration can name a linker outside PATH.
        if let Some(linker) = env::var_os("RUSTC_LINKER")
            && let Some(bin) = Path::new(&linker).parent()
            && bin.join("windres.exe").is_file()
            && bin.join("ar.exe").is_file()
        {
            resource
                .set_toolkit_path(&bin.to_string_lossy())
                .set_windres_path(&bin.join("windres.exe").to_string_lossy())
                .set_ar_path(&bin.join("ar.exe").to_string_lossy());
        }
    }
    resource
        .compile()
        .expect("failed to embed the Windows app icon");
}
