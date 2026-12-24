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
    resource.set("ProductName", "SteinsGatePatcher").set("FileDescription", "SteinsGatePatcher");
    resource.compile().expect("windres or rc.exe is needed for Windows");
}
