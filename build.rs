//! Embeds everything under `builtin/` (the plugins that ship inside Mapper)
//! so dropping a file there is all it takes to add one.
use std::{fs, path::Path};

fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
    let Ok(read) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = read.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            // A plugin's tests run from the source tree and do not ship.
            let tests = path.file_name().is_some_and(|n| n == "tests")
                && path.parent().and_then(Path::parent) == Some(root);
            if !tests {
                walk(root, &path, out);
            }
        } else if matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("luau" | "json" | "svg")
        ) {
            let name = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            out.push((name, path.to_string_lossy().into_owned()));
        }
    }
}

fn main() {
    let manifest = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let root = Path::new(&manifest).join("builtin");
    let mut files = Vec::new();
    walk(&root, &root, &mut files);
    let mut text = String::from("pub const FILES: &[(&str, &str)] = &[\n");
    for (name, path) in files {
        text += &format!("    ({name:?}, include_str!({path:?})),\n");
    }
    text += "];\n";
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("builtin_files.rs");
    fs::write(out, text).unwrap();
    println!("cargo:rerun-if-changed=builtin");
}
