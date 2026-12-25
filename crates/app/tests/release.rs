//! What people read before they download the program follows its version.

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn read(file: &str) -> String {
    std::fs::read_to_string(format!("{}/../../{file}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

#[test]
fn the_readme_links_to_this_version() {
    // It stays on the last finished version.
    if VERSION.contains('-') {
        return;
    }
    let readme = read("README.md");
    let links: Vec<_> =
        readme.split("/releases/download/").skip(1).map(|link| link.split('"').next().unwrap()).collect();
    let file = |system: &str| format!("v{VERSION}/SteinsGatePatcher.{VERSION}.{system}");
    assert_eq!(links, [file("Win.x86_64.exe"), file("Linux.x86_64")], "scripts/release.sh writes them");
}

#[test]
fn the_changelog_speaks_of_this_version() {
    let title = format!("## {VERSION}");
    assert!(read("CHANGELOG.md").lines().any(|line| line.split(" (").next() == Some(&title)), "{title}");
}
