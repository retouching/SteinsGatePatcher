//! The program gives the license of each library that is in it, and of the code that comes from others.

use std::fs;
use std::path::Path;
use std::process::Command;

#[test]
fn every_library_is_in_the_list() {
    look_for_the_libraries_of(".");
    // The program has the Windows launcher.
    if cfg!(windows) {
        look_for_the_libraries_of("../launcher");
    }
}

fn look_for_the_libraries_of(program: &str) {
    // Cargo says where it is to the tests that it runs.
    let Some(cargo) = std::env::var_os("CARGO") else { return };
    let tree = "tree --offline --locked --edges normal,no-proc-macro --prefix none --format {p}";
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join(program);
    let tree = Command::new(cargo).args(tree.split(' ')).current_dir(folder).output().unwrap();
    assert!(tree.status.success(), "{}", String::from_utf8_lossy(&tree.stderr));
    let list = include_str!("../assets/licenses.txt");
    let listed: Vec<_> = list.lines().flat_map(|line| line.split(", ")).collect();
    let lines = String::from_utf8(tree.stdout).unwrap();
    // Those of the program itself are in a folder: `sgp-engine v0.1.0 (/home/…)`.
    let libraries = lines.lines().filter(|line| !line.contains(['/', '\\']));
    let libraries: Vec<_> = libraries.map(|line| line.trim_end_matches(" (*)").replacen(" v", " ", 1)).collect();
    assert!(libraries.len() > 100, "{lines}");
    let missing: Vec<_> = libraries.iter().filter(|library| !listed.contains(&library.as_str())).collect();
    assert!(missing.is_empty(), "run scripts/licenses.py: {missing:?}");
}

#[test]
fn the_code_of_others_is_in_the_list() {
    let list = include_str!("../assets/licenses.txt");
    let mut folders = vec![Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_owned()];
    let mut files = 0;
    while let Some(folder) = folders.pop() {
        for path in fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                let code = fs::read_to_string(&path).unwrap();
                // Only the files that others wrote say whose they are.
                for notice in code.lines().filter_map(|line| line.strip_prefix("// Copyright ")) {
                    assert!(list.contains(&format!("\n    Copyright {notice}\n")), "run scripts/licenses.py: {path:?}");
                    files += 1;
                }
            }
        }
    }
    assert!(files > 0);
}
