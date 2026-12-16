//! A folder of work Mapper's loaders would otherwise redo at every start, by a hash of what it was
//! made from: tangents of exported meshes, and terrain textures' mip chains. Off until a program
//! names the folder with [`set_cache_dir`]; a missing or unreadable entry is made again.
use std::{
    hash::Hasher,
    path::PathBuf,
    sync::OnceLock,
};

static DIR: OnceLock<PathBuf> = OnceLock::new();

/// Keeps made work under `dir` from now on. Only the first call counts.
pub fn set_cache_dir(dir: PathBuf) {
    let _ = DIR.set(dir);
}

/// A key for `parts`, each with its length so different splits never collide.
pub fn key(parts: &[&[u8]]) -> String {
    let mut a = std::hash::DefaultHasher::new();
    let mut b = std::hash::DefaultHasher::new();
    b.write_u64(0x9e37_79b9_7f4a_7c15);
    for part in parts {
        for h in [&mut a, &mut b] {
            h.write_usize(part.len());
            h.write(part);
        }
    }
    format!("{:016x}{:016x}", a.finish(), b.finish())
}

/// An entry of `kind`, if one is kept and is `len` bytes (any length when `None`).
pub(crate) fn get(kind: &str, key: &str, len: Option<usize>) -> Option<Vec<u8>> {
    let bytes = std::fs::read(DIR.get()?.join(kind).join(key)).ok()?;
    len.is_none_or(|n| n == bytes.len()).then_some(bytes)
}

/// Keeps an entry; a failure only means it is made again next time.
pub(crate) fn put(kind: &str, key: &str, bytes: &[u8]) {
    let Some(dir) = DIR.get() else { return };
    let dir = dir.join(kind);
    let temp = dir.join(format!(".{key}.{}", std::process::id()));
    if std::fs::create_dir_all(&dir).is_ok() && std::fs::write(&temp, bytes).is_ok() {
        let _ = std::fs::rename(&temp, dir.join(key));
    }
    let _ = std::fs::remove_file(temp);
}
