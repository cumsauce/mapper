//! A project as flat fields and back: paths, number chunks, revisions.
use super::Result;
use crate::Project;
use automerge::ChangeHash;
use serde_json::{Map, Value};
use std::{collections::BTreeMap, str::FromStr};

pub(super) mod optional_json {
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
pub(super) fn parse_heads(heads: &[String]) -> Result<Vec<ChangeHash>> {
    heads
        .iter()
        .map(|s| ChangeHash::from_str(s).map_err(|e| e.to_string()))
        .collect()
}
pub(super) fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    })
}
pub(super) fn decode_project(value: Value) -> Result<Project> {
    let project = decode_unchecked(value)?;
    project.validate().map_err(|e| e.to_string())?;
    Ok(project)
}
/// The project its fields hold, read but not checked: a map saved with an
/// older plugin schema may not pass until it is migrated.
pub(super) fn decode_unchecked(mut value: Value) -> Result<Project> {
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
    Ok(project)
}
pub(super) fn fields(project: &Project) -> Result<BTreeMap<String, Value>> {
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
    if f64::from(single) == x
        && single.is_finite()
        && let Some(n) = format!("{single}")
            .parse::<f64>()
            .ok()
            .and_then(serde_json::Number::from_f64)
    {
        return Value::Number(n);
    }
    number.clone()
}

/// A chunk's list path and number, from its field path.
pub(super) fn split_chunk(path: &str) -> Option<(&str, usize)> {
    let (list, n) = path.rsplit_once("~c")?;
    Some((list, n.parse().ok()?))
}

/// The project's JSON from its fields: chunks joined back into their lists.
pub(super) fn assemble(raw: BTreeMap<String, Value>) -> Result<Value> {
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
