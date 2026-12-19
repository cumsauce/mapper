//! The last read of a document, kept by the heads it was read at.
//!
//! What a document holds at given heads never changes, so a read at the same
//! heads is the same read: one edit asks for the fields and the project at
//! its base several times over, and each used to walk every field again.
use crate::Project;
use automerge::ChangeHash;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

pub(super) type Fields = Arc<BTreeMap<String, Value>>;

#[derive(Clone)]
struct Read {
    heads: Vec<ChangeHash>,
    fields: Fields,
    /// The project those fields decode to, once someone asked for it, and
    /// whether it was found to pass.
    project: Option<(Arc<Project>, bool)>,
}

#[derive(Default)]
pub(super) struct Kept(Mutex<Option<Read>>);

fn sorted(heads: &[ChangeHash]) -> Vec<ChangeHash> {
    let mut heads = heads.to_vec();
    heads.sort();
    heads
}

impl Kept {
    fn read<T>(&self, heads: &[ChangeHash], get: impl FnOnce(&mut Read) -> T) -> Option<T> {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let read = kept.as_mut().filter(|r| r.heads == sorted(heads))?;
        Some(get(read))
    }
    pub(super) fn fields(&self, heads: &[ChangeHash]) -> Option<Fields> {
        self.read(heads, |r| r.fields.clone())
    }
    /// The project at `heads` and whether it is known to pass.
    pub(super) fn project(&self, heads: &[ChangeHash]) -> Option<(Arc<Project>, bool)> {
        self.read(heads, |r| r.project.clone())?
    }
    /// Keeps `fields` as the read at `heads`, in place of any other.
    pub(super) fn keep(&self, heads: &[ChangeHash], fields: Fields) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(Read {
            heads: sorted(heads),
            fields,
            project: None,
        });
    }
    /// Adds the project to the read at `heads`, if that is the one kept.
    pub(super) fn keep_project(&self, heads: &[ChangeHash], project: Arc<Project>, passes: bool) {
        self.read(heads, |r| r.project = Some((project, passes)));
    }
}
impl Clone for Kept {
    fn clone(&self) -> Self {
        Self(Mutex::new(
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
        ))
    }
}
impl std::fmt::Debug for Kept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Kept")
    }
}
