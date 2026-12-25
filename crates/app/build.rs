//! Gives the Windows program its icon and its details.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon/icon.ico");
    println!("cargo:rerun-if-changed=assets/windows.manifest");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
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
