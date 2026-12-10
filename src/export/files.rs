//! Paths and files export checks before it writes: assets stay inside the
//! project, outputs go where they may, and glTF files carry their own data.
use super::valid_path;
use serde_json::Value;
use std::path::{Component, Path};

pub(super) fn check_asset(root: &Path, rel: &str) -> Result<(), String> {
    if !valid_path(rel) {
        return Err(format!(
            "asset path `{rel}` must be relative to the asset root"
        ));
    }
    if !root.join(rel).is_file() {
        return Err(format!("missing asset `{}`", root.join(rel).display()));
    }
    Ok(())
}

pub(super) fn absolute_clean(path: &Path) -> Result<std::path::PathBuf, String> {
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| e.to_string())?
            .join(path)
    };
    let mut result = std::path::PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !result.pop() {
                    return Err("invalid output path".into());
                }
            }
            c => result.push(c.as_os_str()),
        }
    }
    let mut existing = result.as_path();
    let mut suffix = Vec::new();
    while !existing.exists() {
        suffix.push(
            existing
                .file_name()
                .ok_or("invalid output path")?
                .to_os_string(),
        );
        existing = existing.parent().ok_or("invalid output path")?;
    }
    let mut resolved = std::fs::canonicalize(existing).map_err(|e| e.to_string())?;
    for part in suffix.iter().rev() {
        resolved.push(part);
    }
    Ok(resolved)
}

// Never follow existing symlinks in the destination package.
pub(super) fn reject_symlinks(root: &Path, relative: &Path) -> Result<(), String> {
    let mut current = root.to_path_buf();
    for part in std::iter::once(None).chain(relative.components().map(Some)) {
        if let Some(part) = part {
            current.push(part.as_os_str());
        }
        match std::fs::symlink_metadata(&current) {
            Ok(m) if m.file_type().is_symlink() => {
                return Err(format!(
                    "destination contains symlink `{}`",
                    current.display()
                ));
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", current.display())),
        }
    }
    Ok(())
}
pub(super) fn validate_self_contained_glb(bytes: &[u8], name: &str) -> Result<(), String> {
    let invalid = || format!("linked asset `{name}` must be a valid self-contained GLB 2.0");
    if bytes.len() < 20
        || &bytes[0..4] != b"glTF"
        || u32::from_le_bytes(bytes[4..8].try_into().map_err(|_| invalid())?) != 2
        || u32::from_le_bytes(bytes[8..12].try_into().map_err(|_| invalid())?) as usize
            != bytes.len()
        || &bytes[16..20] != b"JSON"
    {
        return Err(invalid());
    }
    let length = u32::from_le_bytes(bytes[12..16].try_into().map_err(|_| invalid())?) as usize;
    let end = 20usize
        .checked_add(length)
        .filter(|end| *end <= bytes.len())
        .ok_or_else(invalid)?;
    let data: Value = serde_json::from_slice(&bytes[20..end]).map_err(|_| invalid())?;
    for section in ["buffers", "images"] {
        for item in data
            .get(section)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(uri) = item.get("uri")
                && !uri.as_str().is_some_and(|s| s.starts_with("data:"))
            {
                return Err(format!(
                    "linked GLB `{name}` has external {section} URI; embed it first"
                ));
            }
        }
    }
    Ok(())
}
