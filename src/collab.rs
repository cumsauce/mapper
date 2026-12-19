//! Durable field-granular collaboration backed by Automerge.
//!
//! The document and its types live here; `transactions` turns commands into
//! field edits and applies, undoes and redoes them, `sync` moves changes
//! between replicas, and `codec` maps a project to and from its fields.
mod codec;
mod kept;
mod sync;
#[cfg(test)]
mod tests;
mod transactions;

use crate::Project;
use automerge::{ActorId, AutoCommit, ChangeHash, ROOT, ReadDoc, transaction::Transactable};
use codec::{assemble, decode_unchecked, fields, fingerprint, parse_heads};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;
use uuid::Uuid;

pub type Result<T> = std::result::Result<T, String>;
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FieldEdit {
    pub path: String,
    #[serde(with = "codec::optional_json")]
    pub value: Option<Value>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transaction {
    pub id: Uuid,
    pub actor: Uuid,
    pub base: Vec<String>,
    pub edits: Vec<FieldEdit>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Record {
    transaction: Transaction,
    before: Vec<FieldEdit>,
    undo_of: Option<Uuid>,
    order: u64,
}
#[derive(Debug, Clone)]
pub struct CollabDocument {
    doc: AutoCommit,
    /// The heads of `doc`, which only [`Self::of`] and [`Self::put`] set.
    heads: Vec<ChangeHash>,
    kept: kept::Kept,
}
impl CollabDocument {
    pub fn new(project: &Project, actor: Uuid) -> Result<Self> {
        project.validate().map_err(|e| e.to_string())?;
        let mut doc = AutoCommit::new();
        doc.set_actor(ActorId::from(actor.as_bytes().to_vec()));
        for (path, value) in fields(project)? {
            doc.put(
                ROOT,
                format!("f:{path}"),
                serde_json::to_string(&value).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        }
        doc.commit();
        Ok(Self::of(doc))
    }
    fn of(mut doc: AutoCommit) -> Self {
        Self {
            heads: doc.get_heads(),
            doc,
            kept: kept::Kept::default(),
        }
    }
    /// Replaces the document with one that grew from it.
    fn put(&mut self, mut doc: AutoCommit) {
        self.heads = doc.get_heads();
        self.doc = doc;
    }
    pub fn load(bytes: &[u8]) -> Result<Self> {
        let mut result = Self::of(AutoCommit::load(bytes).map_err(|e| e.to_string())?);
        result.project()?;
        Ok(result)
    }
    /// [`Self::load`] without checking the map, for opening one whose
    /// plugin data has yet to be migrated; see [`Self::project_unchecked`].
    pub fn load_unchecked(bytes: &[u8]) -> Result<Self> {
        let mut result = Self::of(AutoCommit::load(bytes).map_err(|e| e.to_string())?);
        result.project_unchecked()?;
        Ok(result)
    }
    /// The project now, read but not checked.
    pub fn project_unchecked(&mut self) -> Result<Project> {
        let heads = self.heads.clone();
        Ok((*self.read(&heads)?.0).clone())
    }
    pub fn save(&mut self) -> Vec<u8> {
        self.doc.save()
    }
    pub fn heads(&self) -> Vec<String> {
        self.heads.iter().map(ToString::to_string).collect()
    }
    pub fn project(&mut self) -> Result<Project> {
        let heads = self.heads.clone();
        self.project_at(&heads)
    }
    pub fn project_at_heads(&mut self, heads: &[String]) -> Result<Project> {
        let heads = parse_heads(heads)?;
        self.check_heads(&heads)?;
        self.project_at(&heads)
    }
    /// The fields as stored at `heads`: each leaf by path, a long list of
    /// numbers as its numbered chunks (or, in older files, whole).
    fn raw_fields(&self, heads: &[ChangeHash]) -> Result<kept::Fields> {
        if let Some(fields) = self.kept.fields(heads) {
            return Ok(fields);
        }
        let mut raw = BTreeMap::new();
        let paths = self
            .doc
            .keys_at(ROOT, heads)
            .filter_map(|k| k.strip_prefix("f:").map(str::to_owned))
            .collect::<Vec<_>>();
        for path in paths {
            let all = self
                .doc
                .get_all_at(ROOT, format!("f:{path}"), heads)
                .map_err(|e| e.to_string())?;
            if all.len() > 1 {
                return Err(format!("conflicting field {path}"));
            }
            if let Some((v, _)) = all.first() {
                let data = v.to_str().ok_or("invalid collaboration field")?;
                raw.insert(path, serde_json::from_str(data).map_err(|e| e.to_string())?);
            }
        }
        let raw = Arc::new(raw);
        self.kept.keep(heads, raw.clone());
        Ok(raw)
    }
    fn project_at(&self, heads: &[ChangeHash]) -> Result<Project> {
        let (project, passes) = self.read(heads)?;
        if !passes {
            project.validate().map_err(|e| e.to_string())?;
            self.kept.keep_project(heads, project.clone(), true);
        }
        Ok((*project).clone())
    }
    /// The project at `heads`, read but not checked, and whether it is
    /// already known to pass.
    fn read(&self, heads: &[ChangeHash]) -> Result<(Arc<Project>, bool)> {
        if let Some(read) = self.kept.project(heads) {
            return Ok(read);
        }
        let fields = self.raw_fields(heads)?;
        let project = Arc::new(revised(decode_unchecked(assemble(&fields)?)?, heads));
        self.kept.keep_project(heads, project.clone(), false);
        Ok((project, false))
    }
    pub fn metadata(&self, prefix: &str) -> Result<Vec<(String, String)>> {
        let mut values = Vec::new();
        for key in self.doc.keys(ROOT).filter(|k| k.starts_with(prefix)) {
            if let Some((value, _)) = self.doc.get(ROOT, &key).map_err(|e| e.to_string())? {
                values.push((key, value.to_str().ok_or("invalid metadata")?.to_owned()));
            }
        }
        Ok(values)
    }
    pub fn put_metadata(&mut self, key: &str, value: Option<&str>, actor: Uuid) -> Result<()> {
        let mut next = self.doc.clone();
        next.set_actor(ActorId::from(actor.as_bytes().to_vec()));
        if let Some(value) = value {
            next.put(ROOT, key, value).map_err(|e| e.to_string())?;
        } else {
            next.delete(ROOT, key).map_err(|e| e.to_string())?;
        }
        next.commit();
        self.put(next);
        Ok(())
    }
    fn check_heads(&mut self, heads: &[ChangeHash]) -> Result<()> {
        if !self.doc.get_missing_deps(heads).is_empty() {
            return Err("unknown base heads".into());
        }
        Ok(())
    }
}
/// `project` as it reads at `heads`: its revision names them.
fn revised(mut project: Project, heads: &[ChangeHash]) -> Project {
    let mut hashes = heads.iter().map(ToString::to_string).collect::<Vec<_>>();
    hashes.sort();
    project.revision = fingerprint(hashes.join("").as_bytes());
    project
}
