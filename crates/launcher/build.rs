//! Gives the Windows program its icon and its details.

fn main() {
    const ICON: &str = "../app/assets/icon/icon.ico";
    const MANIFEST: &str = "../app/assets/windows.manifest";
    for file in ["build.rs", ICON, MANIFEST] {
        println!("cargo:rerun-if-changed={file}");
    }
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(ICON).set_manifest_file(MANIFEST);
    // What the properties of the file say, for someone who wonders where it comes from.
    let details = [
        ("ProductName", "SteinsGatePatcher"),
        ("FileDescription", "SteinsGatePatcher launcher"),
        ("InternalName", "Launcher"),
        ("OriginalFilename", "Launcher.exe"),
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
