//! What people read before they download the program follows its version.

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn read(file: &str) -> Option<String> {
    std::fs::read_to_string(format!("{}/../../{file}", env!("CARGO_MANIFEST_DIR"))).ok()
}

/// `scripts/release.sh` writes them together.
#[test]
fn the_download_buttons_and_the_changelog_come_with_a_version() {
    let readme = read("README.md").unwrap();
    let links = readme.split("/releases/download/").skip(1).map(|link| link.split('"').next().unwrap());
    let links: Vec<_> = links.collect();
    let Some(changelog) = read("CHANGELOG.md") else {
        assert!(links.is_empty(), "nothing is out yet");
        return;
    };
    let title = format!("## {VERSION}");
    assert!(changelog.lines().any(|line| line.split(" (").next() == Some(&title)), "{title}");
    // The README stays on the last finished version.
    if !VERSION.contains('-') {
        let file = |system: &str| format!("v{VERSION}/SteinsGatePatcher.{VERSION}.{system}");
        assert_eq!(links, [file("Win.x86_64.exe"), file("Linux.x86_64")]);
    }
}
