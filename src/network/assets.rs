//! Project assets over the wire: listing, uploads, glb checks and fingerprints.

use super::*;

pub(super) fn relative_glb(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("glb"))
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

pub(super) fn project_assets(
    workspace: &mapper::workspace::Workspace,
) -> Result<BTreeMap<PathBuf, PathBuf>, String> {
    let Ok(project_dir) = workspace.root() else {
        return Ok(BTreeMap::new());
    };
    let root = fs::canonicalize(project_dir).map_err(display)?;
    Ok(workspace
        .editor
        .project
        .entities
        .values()
        .filter_map(|entity| {
            let EntityKind::LinkedProp { asset, .. } = &entity.kind else {
                return None;
            };
            if !relative_glb(asset) {
                return None;
            }
            let actual = fs::canonicalize(root.join(asset)).ok()?;
            (actual.starts_with(&root) && actual.is_file()).then(|| (asset.clone(), actual))
        })
        .collect())
}

pub(super) fn store_upload(
    project: &Path,
    actor: &str,
    digest: &str,
    total: u64,
    offset: u64,
    bytes: &[u8],
) -> Result<Response, String> {
    use std::io::Write;
    if digest.len() != 64
        || !digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || !(12..=ASSET_LIMIT).contains(&total)
        || bytes.is_empty()
        || bytes.len() > ASSET_CHUNK
        || offset
            .checked_add(bytes.len() as u64)
            .is_none_or(|end| end > total)
    {
        return Err("Invalid GLB upload chunk".into());
    }
    let root = fs::canonicalize(project).map_err(display)?;
    let dir = root.join("assets").join("shared");
    fs::create_dir_all(&dir).map_err(display)?;
    let dir = fs::canonicalize(dir).map_err(display)?;
    if !dir.starts_with(&root) {
        return Err("Shared asset folder escaped the project".into());
    }
    let relative = PathBuf::from(format!("assets/shared/{digest}.glb"));
    let complete = dir.join(format!("{digest}.glb"));
    if let Ok(meta) = fs::symlink_metadata(&complete) {
        if !meta.is_file() || meta.file_type().is_symlink() {
            return Err("Invalid shared asset destination".into());
        }
        if fingerprint(&complete)? != (total, digest.to_owned()) {
            return Err("Existing shared asset does not match its content name".into());
        }
        return Ok(Response::Upload {
            received: total,
            path: Some(relative),
        });
    }
    let part = dir.join(format!(".{actor}-{digest}.part"));
    if let Ok(meta) = fs::symlink_metadata(&part) {
        if !meta.is_file() || meta.file_type().is_symlink() {
            return Err("Invalid upload destination".into());
        }
    }
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&part)
        .map_err(display)?;
    let received = file.metadata().map_err(display)?.len();
    if received < offset || received > total {
        return Err("Unexpected upload offset".into());
    }
    if received == offset {
        file.write_all(bytes).map_err(display)?;
    }
    let received = file.metadata().map_err(display)?.len();
    if received < total {
        return Ok(Response::Upload {
            received,
            path: None,
        });
    }
    file.sync_all().map_err(display)?;
    drop(file);
    let result = (|| {
        validate_glb(&part, total)?;
        if fingerprint(&part)? != (total, digest.to_owned()) {
            return Err("Uploaded GLB does not match its advertised hash".into());
        }
        fs::rename(&part, &complete).map_err(display)?;
        Ok(Response::Upload {
            received: total,
            path: Some(relative),
        })
    })();
    if result.is_err() {
        let _ = fs::remove_file(part);
    }
    result
}

pub(super) fn validate_glb(path: &Path, size: u64) -> Result<(), String> {
    use std::io::Read;
    let mut header = [0u8; 12];
    fs::File::open(path)
        .map_err(display)?
        .read_exact(&mut header)
        .map_err(display)?;
    if header[..4] != *b"glTF"
        || header[4..8] != 2_u32.to_le_bytes()
        || u32::from_le_bytes([header[8], header[9], header[10], header[11]]) as u64 != size
    {
        return Err("Expected a complete glTF 2.0 binary model".into());
    }
    Ok(())
}

pub(super) fn fingerprint(path: &Path) -> Result<(u64, String), String> {
    let file = fs::File::open(path).map_err(display)?;
    let size = file.metadata().map_err(display)?.len();
    if size > ASSET_LIMIT {
        return Err("Asset exceeds Mapper synchronization limit".into());
    }
    use std::io::Read;
    let mut digest = Sha256::new();
    let mut input = file.take(ASSET_LIMIT + 1);
    let mut buffer = [0; 65536];
    let mut bytes = 0;
    loop {
        let count = input.read(&mut buffer).map_err(display)?;
        if count == 0 {
            break;
        }
        bytes += count as u64;
        digest.update(&buffer[..count]);
    }
    if bytes != size {
        return Err("Asset size changed during indexing".into());
    }
    Ok((bytes, hex_digest(digest)))
}

pub(super) fn hex_digest(digest: Sha256) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(64);
    for byte in digest.finalize() {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub(super) fn display(error: impl std::fmt::Display) -> String {
    error.to_string()
}
