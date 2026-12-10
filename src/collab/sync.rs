//! Moving changes between replicas: deltas, merges and squashing history.
use super::codec::{fields, parse_heads};
use super::{CollabDocument, Record, Result};
use automerge::{ActorId, AutoCommit, ROOT, ReadDoc, transaction::Transactable};
use std::collections::BTreeSet;
use uuid::Uuid;

impl CollabDocument {
    pub fn save_after(&mut self, heads: &[String]) -> Result<Vec<u8>> {
        let heads = parse_heads(heads)?;
        self.check_heads(&heads)?;
        Ok(self.doc.save_after(&heads))
    }
    pub fn load_incremental(&mut self, bytes: &[u8]) -> Result<()> {
        let mut candidate = self.doc.clone();
        candidate
            .load_incremental(bytes)
            .map_err(|e| e.to_string())?;
        let mut next = Self { doc: candidate };
        next.project()?;
        self.doc = next.doc;
        Ok(())
    }
    /// This map with its history folded into a single change: the fields as
    /// they stand and the newest `keep` operations (so undo and a retried
    /// request still work). Everything older is dropped, and with it every
    /// head anyone could still hold, so whoever else has the map open must
    /// reopen it. A map that was opened from an older file is rewritten in the
    /// current format too.
    pub fn squashed(&mut self, actor: Uuid, keep: usize) -> Result<Self> {
        let project = self.project()?;
        let mut records = Vec::new();
        for key in self.doc.keys(ROOT).filter(|k| k.starts_with("o:")) {
            if let Some((v, _)) = self.doc.get(ROOT, &key).map_err(|e| e.to_string())? {
                let record: Record = serde_json::from_str(v.to_str().ok_or("invalid operation")?)
                    .map_err(|e| e.to_string())?;
                records.push((key, record));
            }
        }
        records.sort_by_key(|(_, r)| (r.order, r.transaction.id));
        let records = records.split_off(records.len().saturating_sub(keep));
        let kept: BTreeSet<Uuid> = records.iter().map(|(_, r)| r.transaction.id).collect();
        let mut doc = AutoCommit::new();
        doc.set_actor(ActorId::from(actor.as_bytes().to_vec()));
        for (path, value) in fields(&project)? {
            doc.put(
                ROOT,
                format!("f:{path}"),
                serde_json::to_string(&value).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        }
        for (n, (key, mut record)) in records.into_iter().enumerate() {
            // Numbered afresh, and no longer pointing at what was dropped.
            record.order = n as u64;
            record.undo_of = record.undo_of.filter(|id| kept.contains(id));
            doc.put(
                ROOT,
                key,
                serde_json::to_string(&record).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        }
        for key in self
            .doc
            .keys(ROOT)
            .filter(|k| !k.starts_with("f:") && !k.starts_with("o:"))
        {
            if let Some((value, _)) = self.doc.get(ROOT, &key).map_err(|e| e.to_string())? {
                let text = value.to_str().ok_or("invalid metadata")?.to_owned();
                doc.put(ROOT, key, text).map_err(|e| e.to_string())?;
            }
        }
        doc.commit();
        Ok(Self { doc })
    }
    pub fn merge(&mut self, bytes: &[u8]) -> Result<()> {
        let mut other = AutoCommit::load(bytes).map_err(|e| e.to_string())?;
        let mut candidate = self.doc.clone();
        candidate.merge(&mut other).map_err(|e| e.to_string())?;
        let mut test = Self { doc: candidate };
        test.project()?;
        self.doc = test.doc;
        Ok(())
    }
}
