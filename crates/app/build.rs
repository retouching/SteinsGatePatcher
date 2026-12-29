//! Puts the launcher in the program, and gives the Windows one its icon and its details.

use std::path::PathBuf;
use std::{env, fs};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    add_the_launcher();
    println!("cargo:rerun-if-changed=assets/icon/icon.ico");
    println!("cargo:rerun-if-changed=assets/windows.manifest");
    if env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("assets/icon/icon.ico").set_manifest_file("assets/windows.manifest");
    // What the properties of the file say, for someone who wonders where it comes from.
    let details = [
        ("ProductName", "SteinsGatePatcher"),
        ("FileDescription", "SteinsGatePatcher"),
        ("InternalName", "SteinsGatePatcher"),
        ("OriginalFilename", "SteinsGatePatcher.exe"),
        ("CompanyName", "retouching"),
        ("LegalCopyright", concat!("Copyright 2026 retouching, ", env!("CARGO_PKG_REPOSITORY"))),
        ("Comments", env!("CARGO_PKG_DESCRIPTION")),
    ];
    for (name, value) in details {
        resource.set(name, value);
    }
    let american_english = 0x0409;
    resource.set_language(american_english);
    resource.compile().expect("windres or rc.exe is needed for Windows");
}

/// `SGP_LAUNCHER` is the path of `Launcher.exe`. A release cannot do without it.
fn add_the_launcher() {
    println!("cargo:rerun-if-env-changed=SGP_LAUNCHER");
    let launcher = env::var_os("SGP_LAUNCHER").filter(|path| !path.is_empty()).map(|path| {
        // From the folder of the workspace, where cargo is called.
        let path = PathBuf::from("../..").join(path).canonicalize().expect("SGP_LAUNCHER has no file");
        println!("cargo:rerun-if-changed={}", path.display());
        assert!(fs::read(&path).unwrap().starts_with(b"MZ"), "SGP_LAUNCHER is not a Windows program");
        path
    });
    let value = launcher.map_or_else(|| "None".to_owned(), |path| format!("Some(include_bytes!({path:?}))"));
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("launcher.rs");
    fs::write(output, value).unwrap();
}
