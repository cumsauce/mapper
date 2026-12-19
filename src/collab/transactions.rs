//! Field edits from commands or a whole project, applied as recorded
//! operations that their author can undo and redo.
use super::codec::{assemble, decode_unchecked, fields, parse_heads};
use super::{CollabDocument, FieldEdit, Record, Result, Transaction, revised};
use crate::{Command, Editor, Project};
use automerge::{ActorId, ROOT, ReadDoc, transaction::Transactable};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use uuid::Uuid;

impl CollabDocument {
    pub fn commands(
        &mut self,
        actor: Uuid,
        id: Uuid,
        base: Vec<String>,
        commands: Vec<Command>,
    ) -> Result<Transaction> {
        let before = self.project_at_heads(&base)?;
        let mut editor = Editor::new(before.clone()).map_err(|e| e.to_string())?;
        editor.apply(commands).map_err(|e| e.to_string())?;
        let mut after = editor.project;
        after.revision = before.revision;
        for (id, entity) in &mut after.entities {
            if let Some(old) = before.entities.get(id) {
                entity.revision = old.revision;
            } else {
                entity.revision = 0;
            }
        }
        let a = self.raw_fields(&parse_heads(&base)?)?;
        let b = fields(&after)?;
        let keys: BTreeSet<_> = a.keys().chain(b.keys()).cloned().collect();
        let edits = keys
            .into_iter()
            .filter(|key| a.get(key) != b.get(key))
            .map(|path| FieldEdit {
                value: b.get(&path).cloned(),
                path,
            })
            .collect();
        Ok(Transaction {
            id,
            actor,
            base,
            edits,
        })
    }
    pub fn replace_project(
        &mut self,
        actor: Uuid,
        id: Uuid,
        base: Vec<String>,
        after: Project,
    ) -> Result<Transaction> {
        after.validate().map_err(|e| e.to_string())?;
        // The base need not pass: a migration replaces data that no longer does.
        let heads = parse_heads(&base)?;
        self.check_heads(&heads)?;
        self.read(&heads)?;
        let a = self.raw_fields(&heads)?;
        let b = fields(&after)?;
        let keys: BTreeSet<_> = a.keys().chain(b.keys()).cloned().collect();
        let edits = keys
            .into_iter()
            .filter(|key| a.get(key) != b.get(key))
            .map(|path| FieldEdit {
                value: b.get(&path).cloned(),
                path,
            })
            .collect();
        Ok(Transaction {
            id,
            actor,
            base,
            edits,
        })
    }
    pub fn apply(&mut self, tx: Transaction) -> Result<bool> {
        self.apply_record(tx, None)
    }
    fn apply_record(&mut self, tx: Transaction, undo_of: Option<Uuid>) -> Result<bool> {
        let key = format!("o:{}", tx.id);
        if let Some((value, _)) = self.doc.get(ROOT, &key).map_err(|e| e.to_string())? {
            let existing: Record = serde_json::from_str(value.to_str().ok_or("invalid operation")?)
                .map_err(|e| e.to_string())?;
            if existing.transaction.actor != tx.actor
                || existing.transaction.edits != tx.edits
                || existing.transaction.base != tx.base
            {
                return Err("operation ID reused with different content".into());
            }
            return Ok(false);
        }
        // Nothing changes, so there is nothing to undo either.
        if tx.edits.is_empty() {
            return Ok(false);
        }
        let heads = parse_heads(&tx.base)?;
        self.check_heads(&heads)?;
        // Only the result must pass; see `replace_project`.
        self.read(&heads)?;
        let now = self.heads.clone();
        let current_fields = self.raw_fields(&now)?;
        let mut keys = BTreeSet::new();
        for edit in &tx.edits {
            if !edit.path.starts_with('/') || !keys.insert(&edit.path) {
                return Err("invalid or duplicate field path".into());
            }
            let key = format!("f:{}", edit.path);
            let base = self
                .doc
                .get_all_at(ROOT, &key, &heads)
                .map_err(|e| e.to_string())?;
            let now = self.doc.get_all(ROOT, &key).map_err(|e| e.to_string())?;
            let base_ids = base.iter().map(|(_, id)| id).collect::<Vec<_>>();
            let now_ids = now.iter().map(|(_, id)| id).collect::<Vec<_>>();
            if base_ids != now_ids {
                return Err(format!("field conflict: {}", edit.path));
            }
        }
        // Each value goes in as text, so the candidate holds what that text
        // reads back as: the fields the document will have once this lands.
        let mut texts = Vec::new();
        let mut candidate = (*current_fields).clone();
        for edit in &tx.edits {
            if let Some(value) = &edit.value {
                let text = serde_json::to_string(value).map_err(|e| e.to_string())?;
                let read = serde_json::from_str(&text).map_err(|e| e.to_string())?;
                candidate.insert(edit.path.clone(), read);
                texts.push(Some(text));
            } else {
                candidate.remove(&edit.path);
                texts.push(None);
            }
        }
        let result = decode_unchecked(assemble(&candidate)?)?;
        result.validate().map_err(|e| e.to_string())?;
        let before = tx
            .edits
            .iter()
            .map(|e| FieldEdit {
                path: e.path.clone(),
                value: current_fields.get(&e.path).cloned(),
            })
            .collect();
        let order = self.doc.keys(ROOT).filter(|k| k.starts_with("o:")).count() as u64;
        let record = Record {
            transaction: tx.clone(),
            before,
            undo_of,
            order,
        };
        let mut next = self.doc.clone();
        next.set_actor(ActorId::from(tx.actor.as_bytes().to_vec()));
        for (edit, text) in tx.edits.iter().zip(texts) {
            let k = format!("f:{}", edit.path);
            if let Some(text) = text {
                next.put(ROOT, k, text).map_err(|e| e.to_string())?;
            } else {
                next.delete(ROOT, k).map_err(|e| e.to_string())?;
            }
        }
        next.put(
            ROOT,
            key,
            serde_json::to_string(&record).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        next.commit();
        self.put(next);
        // The fields were read at the heads this grew from and only these
        // edits went in, so the candidate is the read at the new heads.
        let heads = self.heads.clone();
        self.kept.keep(&heads, Arc::new(candidate));
        self.kept
            .keep_project(&heads, Arc::new(revised(result, &heads)), true);
        Ok(true)
    }
    pub fn undo(&mut self, actor: Uuid, id: Uuid) -> Result<bool> {
        self.history(actor, id, false)
    }
    pub fn redo(&mut self, actor: Uuid, id: Uuid) -> Result<bool> {
        self.history(actor, id, true)
    }
    fn history(&mut self, actor: Uuid, id: Uuid, redo: bool) -> Result<bool> {
        if self
            .doc
            .get(ROOT, format!("o:{id}"))
            .map_err(|e| e.to_string())?
            .is_some()
        {
            return Ok(false);
        }

        let mut records = Vec::new();
        for k in self.doc.keys(ROOT).filter(|k| k.starts_with("o:")) {
            if let Some((v, _)) = self.doc.get(ROOT, &k).map_err(|e| e.to_string())? {
                records.push(
                    serde_json::from_str::<Record>(v.to_str().ok_or("invalid operation")?)
                        .map_err(|e| e.to_string())?,
                );
            }
        }
        records.sort_by_key(|r| (r.order, r.transaction.id));
        // An undo or redo is itself a record; reverting it revives its target.
        let mut inactive = BTreeSet::new();
        for r in records.iter().rev() {
            if !inactive.contains(&r.transaction.id)
                && let Some(id) = r.undo_of
            {
                inactive.insert(id);
            }
        }
        let depths: BTreeMap<Uuid, usize> =
            records.iter().fold(BTreeMap::new(), |mut depths, r| {
                let depth = r
                    .undo_of
                    .and_then(|id| depths.get(&id).copied())
                    .map_or(0, |d| d + 1);
                depths.insert(r.transaction.id, depth);
                depths
            });
        let dropped: BTreeSet<String> = self
            .metadata("x:")?
            .into_iter()
            .map(|(key, _)| key)
            .collect();
        // A new edit ends the redo stack, as in any editor.
        let last_edit = records
            .iter()
            .filter(|r| {
                r.transaction.actor == actor
                    && r.undo_of.is_none()
                    && !r.transaction.edits.is_empty()
            })
            .map(|r| r.order)
            .max();
        let record = records.into_iter().rev().find(|r| {
            r.transaction.actor == actor
                && !r.transaction.edits.is_empty()
                && !inactive.contains(&r.transaction.id)
                && !dropped.contains(&format!("x:{}", r.transaction.id))
                && (depths[&r.transaction.id] % 2 == 1) == redo
                && (!redo || last_edit.is_none_or(|last| r.order > last))
        });
        let Some(record) = record else {
            return Ok(false);
        };
        let now = self.heads.clone();
        let current = self.raw_fields(&now)?;
        let changed = record
            .transaction
            .edits
            .iter()
            .find(|e| current.get(&e.path) != e.value.as_ref())
            .map(|e| format!("{} was changed since", e.path.trim_start_matches('/')));
        let result = match changed {
            Some(reason) => Err(reason),
            None => {
                let tx = Transaction {
                    id,
                    actor,
                    base: self.heads(),
                    edits: record.before,
                };
                self.apply_record(tx, Some(record.transaction.id))
            }
        };
        result.or_else(|reason| {
            // It can no longer be reverted without overwriting later work.
            // Drop it, so the next press reaches the change before it.
            self.put_metadata(&format!("x:{}", record.transaction.id), Some(""), actor)?;
            let what = if redo { "redo" } else { "undo" };
            Err(format!("Skipped one {what}: {reason}"))
        })
    }
}
