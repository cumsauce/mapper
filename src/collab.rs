//! Durable field-granular collaboration backed by Automerge.
use crate::{Command, Editor, Project};
use automerge::{ActorId, AutoCommit, ChangeHash, ROOT, ReadDoc, transaction::Transactable};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    str::FromStr,
};
use uuid::Uuid;

pub type Result<T> = std::result::Result<T, String>;
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FieldEdit {
    pub path: String,
    #[serde(with = "optional_json")]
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
        Ok(Self { doc })
    }
    pub fn load(bytes: &[u8]) -> Result<Self> {
        let mut result = Self {
            doc: AutoCommit::load(bytes).map_err(|e| e.to_string())?,
        };
        result.project()?;
        Ok(result)
    }
    pub fn save(&mut self) -> Vec<u8> {
        self.doc.save()
    }
    pub fn heads(&mut self) -> Vec<String> {
        self.doc
            .get_heads()
            .iter()
            .map(ToString::to_string)
            .collect()
    }
    pub fn project(&mut self) -> Result<Project> {
        let heads = self.doc.get_heads();
        self.project_at(&heads)
    }
    pub fn project_at_heads(&mut self, heads: &[String]) -> Result<Project> {
        let heads = parse_heads(heads)?;
        self.check_heads(&heads)?;
        self.project_at(&heads)
    }
    /// The fields as stored at `heads`: each leaf by path, a long list of
    /// numbers as its numbered chunks (or, in older files, whole).
    fn raw_fields(&self, heads: &[ChangeHash]) -> Result<BTreeMap<String, Value>> {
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
        Ok(raw)
    }
    fn project_at(&self, heads: &[ChangeHash]) -> Result<Project> {
        let root = assemble(self.raw_fields(heads)?)?;
        let mut project = decode_project(root)?;
        let mut hashes = heads.iter().map(ToString::to_string).collect::<Vec<_>>();
        hashes.sort();
        project.revision = fingerprint(hashes.join("").as_bytes());
        Ok(project)
    }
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
        self.project_at_heads(&base)?;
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
        self.project_at(&heads)?;
        let now = self.doc.get_heads();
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
        let mut candidate = current_fields.clone();
        for edit in &tx.edits {
            if let Some(value) = &edit.value {
                candidate.insert(edit.path.clone(), value.clone());
            } else {
                candidate.remove(&edit.path);
            }
        }
        let projection = assemble(candidate)?;
        decode_project(projection)?;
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
        for edit in &tx.edits {
            let k = format!("f:{}", edit.path);
            if let Some(v) = &edit.value {
                next.put(
                    ROOT,
                    k,
                    serde_json::to_string(v).map_err(|e| e.to_string())?,
                )
                .map_err(|e| e.to_string())?;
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
        self.doc = next;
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
            if !inactive.contains(&r.transaction.id) {
                if let Some(id) = r.undo_of {
                    inactive.insert(id);
                }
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
        let now = self.doc.get_heads();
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
        self.doc = next;
        Ok(())
    }
    fn check_heads(&mut self, heads: &[ChangeHash]) -> Result<()> {
        if !self.doc.get_missing_deps(heads).is_empty() {
            return Err("unknown base heads".into());
        }
        Ok(())
    }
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
mod optional_json {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use serde_json::Value;
    #[derive(Serialize, Deserialize)]
    enum Encoded {
        Absent,
        Present(Value),
    }
    pub fn serialize<S: Serializer>(
        value: &Option<Value>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match value {
            Some(value) => Encoded::Present(value.clone()),
            None => Encoded::Absent,
        }
        .serialize(serializer)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Value>, D::Error> {
        Ok(match Encoded::deserialize(deserializer)? {
            Encoded::Absent => None,
            Encoded::Present(value) => Some(value),
        })
    }
}
fn parse_heads(heads: &[String]) -> Result<Vec<ChangeHash>> {
    heads
        .iter()
        .map(|s| ChangeHash::from_str(s).map_err(|e| e.to_string()))
        .collect()
}
fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    })
}
fn decode_project(mut value: Value) -> Result<Project> {
    let root = value.as_object_mut().ok_or("invalid project")?;
    root.insert("revision".into(), Value::from(0));
    if let Some(entities) = root.get_mut("entities").and_then(Value::as_object_mut) {
        for entity in entities.values_mut() {
            let object = entity.as_object_mut().ok_or("invalid entity")?;
            object.insert("revision".into(), Value::from(0));
        }
    }
    let mut project: Project = serde_json::from_value(value).map_err(|e| e.to_string())?;
    for entity in project.entities.values_mut() {
        let bytes = serde_json::to_vec(&*entity).map_err(|e| e.to_string())?;
        entity.revision = fingerprint(&bytes);
    }
    project.validate().map_err(|e| e.to_string())?;
    Ok(project)
}
fn fields(project: &Project) -> Result<BTreeMap<String, Value>> {
    let mut value = serde_json::to_value(project).map_err(|e| e.to_string())?;
    if let Some(root) = value.as_object_mut() {
        root.remove("revision");
        if let Some(entities) = root.get_mut("entities").and_then(Value::as_object_mut) {
            for entity in entities.values_mut() {
                if let Some(entity) = entity.as_object_mut() {
                    entity.remove("revision");
                }
            }
        }
    }
    let mut flat = BTreeMap::new();
    flatten("", &value, &mut flat);
    let mut out = BTreeMap::new();
    for (path, value) in flat {
        match &value {
            Value::Array(list) if list.len() > CHUNK && list.iter().all(Value::is_number) => {
                for (i, part) in list.chunks(CHUNK).enumerate() {
                    out.insert(
                        format!("{path}~c{i}"),
                        Value::Array(part.iter().map(short).collect()),
                    );
                }
            }
            _ => {
                out.insert(path, value);
            }
        }
    }
    Ok(out)
}

/// Lists of more than this many numbers (a terrain's heights, a mesh's
/// indices) are stored in chunks of this many, each its own field, so an edit
/// to a few of them writes, and keeps in history, only the chunks it touches.
/// A chunk's path is the list's own with `~c` and its number: no key can
/// contain `~c`, since `~` is always escaped.
const CHUNK: usize = 512;

/// A number as its shortest text if it is one `f32` makes (the game's heights
/// and positions are), so it is not stored as `0.3499999940395355`.
fn short(number: &Value) -> Value {
    let Some(x) = number
        .as_f64()
        .filter(|_| !number.is_i64() && !number.is_u64())
    else {
        return number.clone();
    };
    let single = x as f32;
    if f64::from(single) == x && single.is_finite() {
        if let Some(n) = format!("{single}")
            .parse::<f64>()
            .ok()
            .and_then(serde_json::Number::from_f64)
        {
            return Value::Number(n);
        }
    }
    number.clone()
}

/// A chunk's list path and number, from its field path.
fn split_chunk(path: &str) -> Option<(&str, usize)> {
    let (list, n) = path.rsplit_once("~c")?;
    Some((list, n.parse().ok()?))
}

/// The project's JSON from its fields: chunks joined back into their lists.
fn assemble(raw: BTreeMap<String, Value>) -> Result<Value> {
    let mut plain = BTreeMap::new();
    let mut chunks: BTreeMap<String, BTreeMap<usize, Vec<Value>>> = BTreeMap::new();
    for (path, value) in raw {
        if let Some((list, n)) = split_chunk(&path) {
            let part = value
                .as_array()
                .cloned()
                .ok_or_else(|| format!("chunk {path} is not a list"))?;
            chunks.entry(list.to_owned()).or_default().insert(n, part);
        } else {
            plain.insert(path, value);
        }
    }
    for (list, parts) in chunks {
        if plain.contains_key(&list) {
            return Err(format!("conflicting field {list}"));
        }
        if parts.keys().copied().ne(0..parts.len()) {
            return Err(format!("{list} is missing a chunk"));
        }
        plain.insert(list, Value::Array(parts.into_values().flatten().collect()));
    }
    let mut order = plain.into_iter().collect::<Vec<_>>();
    order.sort_by_key(|(p, _)| (p.matches('/').count(), p.clone()));
    let mut root = Value::Object(Map::new());
    for (path, value) in order {
        put_json(&mut root, &path, value)?;
    }
    Ok(root)
}
fn flatten(path: &str, value: &Value, out: &mut BTreeMap<String, Value>) {
    if let Value::Object(map) = value {
        if !path.is_empty() {
            out.insert(path.into(), Value::Object(Map::new()));
        }
        for (k, v) in map {
            let k = k.replace('~', "~0").replace('/', "~1");
            flatten(&format!("{path}/{k}"), v, out);
        }
    } else {
        out.insert(path.into(), value.clone());
    }
}
fn put_json(root: &mut Value, path: &str, value: Value) -> Result<()> {
    let mut parts = path
        .strip_prefix('/')
        .ok_or("invalid field path")?
        .split('/')
        .map(|s| s.replace("~1", "/").replace("~0", "~"))
        .peekable();
    let mut cursor = root;
    while let Some(key) = parts.next() {
        let object = cursor
            .as_object_mut()
            .ok_or("field parent is not an object")?;
        if parts.peek().is_none() {
            object.insert(key, value);
            return Ok(());
        }
        cursor = object
            .entry(key)
            .or_insert_with(|| Value::Object(Map::new()));
    }
    Err("empty field path".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Entity, EntityKind};
    fn initial() -> Project {
        let mut p = Project::new("test");
        let e = Entity::new(
            "one",
            "one",
            EntityKind::Marker {
                category: "spawn".into(),
            },
        );
        p.entities.insert(e.id.clone(), e);
        p
    }
    #[test]
    fn disjoint_merge_and_roundtrip() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let mut first = CollabDocument::new(&initial(), a).unwrap();
        let mut second = CollabDocument::load(&first.save()).unwrap();
        let base = first.heads();
        let mut one = first.project().unwrap().entities["one"].clone();
        one.name = "new".into();
        let tx = first
            .commands(
                a,
                Uuid::new_v4(),
                base.clone(),
                vec![Command::Put { entity: one }],
            )
            .unwrap();
        first.apply(tx.clone()).unwrap();
        assert!(!first.apply(tx).unwrap());
        let mut two = second.project().unwrap().entities["one"].clone();
        two.hidden = true;
        let tx = second
            .commands(b, Uuid::new_v4(), base, vec![Command::Put { entity: two }])
            .unwrap();
        second.apply(tx).unwrap();
        first.merge(&second.save()).unwrap();
        let p = first.project().unwrap();
        assert_eq!(p.entities["one"].name, "new");
        assert!(p.entities["one"].hidden);
        let mut reopened = CollabDocument::load(&first.save()).unwrap();
        assert_eq!(reopened.project().unwrap(), p);
    }
    #[test]
    fn conflicts_and_authored_undo() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let mut d = CollabDocument::new(&initial(), a).unwrap();
        let base = d.heads();
        let mut e = d.project().unwrap().entities["one"].clone();
        e.name = "a".into();
        let a_tx = d
            .commands(
                a,
                Uuid::new_v4(),
                base.clone(),
                vec![Command::Put { entity: e.clone() }],
            )
            .unwrap();
        e.name = "b".into();
        let stale = d
            .commands(b, Uuid::new_v4(), base, vec![Command::Put { entity: e }])
            .unwrap();
        d.apply(a_tx).unwrap();
        assert!(d.apply(stale).unwrap_err().contains("conflict"));
        assert!(d.undo(a, Uuid::new_v4()).unwrap());
        assert_eq!(d.project().unwrap().entities["one"].name, "one");
    }
    #[test]
    fn incremental_replica_and_revision_changes() {
        let actor = Uuid::new_v4();
        let mut owner = CollabDocument::new(&initial(), actor).unwrap();
        let mut guest = CollabDocument::load(&owner.save()).unwrap();
        let before = guest.project().unwrap();
        let heads = guest.heads();
        let mut entity = owner.project().unwrap().entities["one"].clone();
        entity.hidden = true;
        let tx = owner
            .commands(
                actor,
                Uuid::new_v4(),
                heads.clone(),
                vec![Command::Put { entity }],
            )
            .unwrap();
        owner.apply(tx).unwrap();
        let delta = owner.save_after(&heads).unwrap();
        guest.load_incremental(&delta).unwrap();
        let after = guest.project().unwrap();
        assert_ne!(before.revision, after.revision);
        assert_ne!(
            before.entities["one"].revision,
            after.entities["one"].revision
        );
        assert_eq!(after, owner.project().unwrap());
    }

    /// A terrain of `n` x `n` samples, rising to the east.
    fn with_terrain(n: usize) -> Project {
        let mut p = initial();
        let heights: Vec<f32> = (0..n * n)
            .map(|i| (i % n) as f32 * 0.3 + (i / n) as f32 * 0.07)
            .collect();
        let kind = EntityKind::from_value(serde_json::json!({
            "type": "terrain", "width": n, "depth": n, "spacing": 4.0, "heights": heights,
        }))
        .unwrap();
        let e = Entity::new("land", "land", kind);
        p.entities.insert(e.id.clone(), e);
        p
    }

    fn raise(d: &mut CollabDocument, actor: Uuid, row: usize, by: f32) -> Transaction {
        let base = d.heads();
        let mut land = d.project().unwrap().entities["land"].clone();
        let EntityKind::Terrain { heights, width, .. } = &mut land.kind else {
            unreachable!()
        };
        for i in 0..8 {
            heights[row * *width as usize + i] += by;
        }
        let tx = d
            .commands(
                actor,
                Uuid::new_v4(),
                base,
                vec![Command::Put { entity: land }],
            )
            .unwrap();
        d.apply(tx.clone()).unwrap();
        tx
    }

    #[test]
    fn a_terrain_edit_writes_and_keeps_only_the_chunks_it_touches() {
        let actor = Uuid::new_v4();
        let mut d = CollabDocument::new(&with_terrain(141), actor).unwrap();
        let first = d.save().len();
        assert!(first > 20_000, "{first}");
        let mut grown = Vec::new();
        for n in 0..10 {
            let before = d.save().len();
            let tx = raise(&mut d, actor, 20 + n, 0.5);
            // Eight neighbouring samples sit in one or two chunks.
            assert!(tx.edits.len() <= 2, "{} edits", tx.edits.len());
            grown.push(d.save().len().saturating_sub(before));
        }
        // A whole-array copy would grow the file by its own size each time.
        assert!(grown.iter().all(|g| *g < first / 4), "{first}: {grown:?}");
        let mut reopened = CollabDocument::load(&d.save()).unwrap();
        assert_eq!(reopened.project().unwrap(), d.project().unwrap());
    }

    #[test]
    fn a_whole_list_from_an_older_file_is_read_and_then_chunked() {
        let actor = Uuid::new_v4();
        let project = with_terrain(40);
        let mut current = CollabDocument::new(&project, actor).unwrap();
        // The old layout: the list as one field.
        let mut old = AutoCommit::new();
        for (path, value) in fields(&project).unwrap() {
            if split_chunk(&path).is_none() {
                old.put(
                    ROOT,
                    format!("f:{path}"),
                    serde_json::to_string(&value).unwrap(),
                )
                .unwrap();
            }
        }
        let list = serde_json::to_value(match &project.entities["land"].kind {
            EntityKind::Terrain { heights, .. } => heights.clone(),
            _ => unreachable!(),
        })
        .unwrap();
        old.put(
            ROOT,
            "f:/entities/land/kind/heights",
            serde_json::to_string(&list).unwrap(),
        )
        .unwrap();
        old.commit();
        let mut legacy = CollabDocument { doc: old };
        assert_eq!(
            legacy.project().unwrap().entities,
            current.project().unwrap().entities
        );
        let tx = raise(&mut legacy, actor, 3, 1.0);
        // The old field goes, and the chunks come in.
        assert!(
            tx.edits.iter().any(|e| e.value.is_none()),
            "{:?}",
            tx.edits.len()
        );
        let mut reopened = CollabDocument::load(&legacy.save()).unwrap();
        assert_eq!(reopened.project().unwrap(), legacy.project().unwrap());
        raise(&mut legacy, actor, 4, 1.0);
    }

    #[test]
    fn squashing_keeps_the_map_and_recent_undo_but_drops_the_history() {
        let actor = Uuid::new_v4();
        let mut d = CollabDocument::new(&with_terrain(141), actor).unwrap();
        for n in 0..40 {
            raise(&mut d, actor, n, 0.5);
        }
        let project = d.project().unwrap();
        let long = d.save().len();
        let mut squashed = d.squashed(Uuid::new_v4(), 5).unwrap();
        assert_eq!(squashed.project().unwrap().entities, project.entities);
        let short = squashed.save().len();
        assert!(short * 4 < long * 3, "{short} of {long}");
        // The last edits can still be undone, and the older ones are gone.
        let user = squashed.metadata("o:").unwrap().len();
        assert_eq!(user, 5);
        let me = Uuid::new_v4();
        let mut back = CollabDocument::load(&squashed.save()).unwrap();
        for _ in 0..5 {
            // Edits by another actor are not this one's to undo, so use the
            // actor that made them.
            let _ = me;
            assert!(back.undo(actor, Uuid::new_v4()).unwrap());
        }
        assert!(!back.undo(actor, Uuid::new_v4()).unwrap());
    }
}
