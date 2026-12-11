//! Flat-coloured glTF binaries (`.glb`) a plugin ships, read at run time:
//! `assets.mesh(path)` gives a model's triangles grouped by colour, the way
//! a generator draws them as pieces.
//!
//! The GLB container is parsed here (12-byte header, JSON chunk, BIN chunk)
//! and the scene's nodes walked with their TRS or matrix transforms; a
//! mirroring transform keeps triangles counter-clockwise seen from outside.
//! Triangles are grouped by their material's base colour in sRGB; textures
//! are not read. Faces pointing down at the model's base stand on the
//! ground and are dropped. Faces that lie in one plane, face the same way
//! and overlap would z-fight: the smaller of each pair moves 4 mm out along
//! its normal (the z-fight check counts faces within 2 mm).
use mlua::{Lua, Table};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// The `assets` natives (see [`crate::api`]).
pub(crate) const LUAU: &[crate::api::Luau] = &[crate::api::luau(
    "assets.mesh",
    "(path: string) -> AssetMesh",
    "The triangles of a glTF binary (`.glb`) a plugin ships, by path (`@std/art/x.glb`), grouped by flat colour; coplanar faces are kept 4 mm apart and faces under the base dropped.",
)];

/// Shapes `assets.mesh` gives.
pub(crate) const SHAPES: &[crate::api::Shape] = &[
    crate::api::shape(
        "AssetMesh",
        "{ min: {number}, max: {number}, parts: {AssetPart} }",
        "A model in its own frame (meters, Y up): its extent `min` to `max` ({x, y, z}) and its triangles by colour.",
    ),
    crate::api::shape(
        "AssetPart",
        "{ color: string, points: {number} }",
        "Triangles of one colour (`#rrggbb`, sRGB): `points` is a flat x, y, z list, nine numbers a triangle, counter-clockwise seen from outside.",
    ),
];

/// Triangles of one colour.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// `#rrggbb`, sRGB.
    pub color: String,
    /// Three points a triangle, counter-clockwise seen from outside.
    pub points: Vec<[f32; 3]>,
}

/// A model's triangles by colour, in its own frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    /// Extent of every face read, before base faces are dropped.
    pub min: [f32; 3],
    pub max: [f32; 3],
    /// Sorted by colour.
    pub parts: Vec<Part>,
}

/// Colour of a primitive with no material.
const NO_MATERIAL: &str = "#cccccc";
/// How far a face moves off one it would z-fight with, meters.
const STEP: f64 = 0.004;
/// Offsets within this are one plane, meters.
const PLANE: f64 = 0.0025;

type P = [f64; 3];
type Tri = [P; 3];
type M4 = [[f64; 4]; 4];

const GLTF: u32 = 0x4654_6C67;
const JSON: u32 = 0x4E4F_534A;
const BIN: u32 = 0x004E_4942;

/// Faces sharing a facing: their rounded normal, then each face's offset
/// along it, part, index and polygon.
type Facing = ([i64; 3], Vec<(f64, usize, usize, P)>);
/// Read meshes by the hash and length of their bytes.
type Meshes = HashMap<(u64, usize), Arc<Mesh>>;

fn u32_at(data: &[u8], at: usize) -> Result<u32, String> {
    data.get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| "glb: truncated".to_string())
}

fn read_glb(data: &[u8]) -> Result<(Value, &[u8]), String> {
    if u32_at(data, 0)? != GLTF {
        return Err("not a glb file".into());
    }
    let (mut offset, mut doc, mut blob) = (12usize, None, &[][..]);
    while offset + 8 <= data.len() {
        let size = u32_at(data, offset)? as usize;
        let kind = u32_at(data, offset + 4)?;
        let chunk = data
            .get(offset + 8..offset + 8 + size)
            .ok_or("glb: chunk runs past the end")?;
        if kind == JSON {
            doc = Some(serde_json::from_slice(chunk).map_err(|e| format!("glb json: {e}"))?);
        } else if kind == BIN {
            blob = chunk;
        }
        offset += 8 + size;
    }
    Ok((doc.ok_or("glb has no json chunk")?, blob))
}

fn get<'a>(v: &'a Value, key: &str) -> Result<&'a Value, String> {
    v.get(key).ok_or_else(|| format!("glb: missing `{key}`"))
}

fn index(v: &Value, key: &str) -> Result<usize, String> {
    get(v, key)?
        .as_u64()
        .map(|n| n as usize)
        .ok_or_else(|| format!("glb: `{key}` is not an index"))
}

fn item<'a>(doc: &'a Value, list: &str, i: usize) -> Result<&'a Value, String> {
    get(doc, list)?
        .get(i)
        .ok_or_else(|| format!("glb: no {list}[{i}]"))
}

fn numbers(v: Option<&Value>, default: &[f64]) -> Vec<f64> {
    match v.and_then(Value::as_array) {
        Some(a) => a.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect(),
        None => default.to_vec(),
    }
}

/// Reads an accessor as rows of `f64` (one value a row for SCALAR).
fn accessor(doc: &Value, blob: &[u8], i: usize) -> Result<Vec<Vec<f64>>, String> {
    let a = item(doc, "accessors", i)?;
    let view = item(doc, "bufferViews", index(a, "bufferView")?)?;
    let kind = index(a, "componentType")?;
    let size = match kind {
        5120 | 5121 => 1,
        5122 | 5123 => 2,
        5125 | 5126 => 4,
        _ => return Err(format!("glb: component type {kind}")),
    };
    let n = match get(a, "type")?.as_str() {
        Some("SCALAR") => 1,
        Some("VEC2") => 2,
        Some("VEC3") => 3,
        Some("VEC4") => 4,
        Some("MAT4") => 16,
        other => return Err(format!("glb: accessor type {other:?}")),
    };
    let stride = view
        .get("byteStride")
        .and_then(Value::as_u64)
        .filter(|s| *s > 0)
        .map(|s| s as usize)
        .unwrap_or(size * n);
    let start = view.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize
        + a.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let count = index(a, "count")?;
    let mut out = Vec::with_capacity(count);
    for row in 0..count {
        let at = start + row * stride;
        let bytes = blob
            .get(at..at + size * n)
            .ok_or("glb: accessor runs past the buffer")?;
        out.push(
            bytes
                .chunks_exact(size)
                .map(|b| match kind {
                    5120 => b[0] as i8 as f64,
                    5121 => b[0] as f64,
                    5122 => i16::from_le_bytes([b[0], b[1]]) as f64,
                    5123 => u16::from_le_bytes([b[0], b[1]]) as f64,
                    5125 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
                    _ => f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
                })
                .collect(),
        );
    }
    Ok(out)
}

fn multiply(a: &M4, b: &M4) -> M4 {
    let mut m = [[0.0; 4]; 4];
    for (i, row) in m.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..4).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    m
}

fn local_matrix(node: &Value) -> M4 {
    if let Some(m) = node.get("matrix").and_then(Value::as_array) {
        let m: Vec<f64> = m.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect();
        if m.len() == 16 {
            let mut out = [[0.0; 4]; 4];
            for (r, row) in out.iter_mut().enumerate() {
                for (c, v) in row.iter_mut().enumerate() {
                    *v = m[c * 4 + r];
                }
            }
            return out;
        }
    }
    let at = |v: &[f64], i: usize, or: f64| v.get(i).copied().unwrap_or(or);
    let t = numbers(node.get("translation"), &[]);
    let q = numbers(node.get("rotation"), &[]);
    let s = numbers(node.get("scale"), &[]);
    let t = [0, 1, 2].map(|i| at(&t, i, 0.0));
    let s = [0, 1, 2].map(|i| at(&s, i, 1.0));
    let (x, y, z, w) = (
        at(&q, 0, 0.0),
        at(&q, 1, 0.0),
        at(&q, 2, 0.0),
        at(&q, 3, 1.0),
    );
    let r = [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - z * w),
            2.0 * (x * z + y * w),
        ],
        [
            2.0 * (x * y + z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - x * w),
        ],
        [
            2.0 * (x * z - y * w),
            2.0 * (y * z + x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ];
    let row = |i: usize| [r[i][0] * s[0], r[i][1] * s[1], r[i][2] * s[2], t[i]];
    [row(0), row(1), row(2), [0.0, 0.0, 0.0, 1.0]]
}

fn apply(m: &M4, p: &[f64]) -> P {
    let mut out = [0.0; 3];
    for (i, v) in out.iter_mut().enumerate() {
        *v = (0..3).map(|j| m[i][j] * p[j]).sum::<f64>() + m[i][3];
    }
    out
}

fn det3(m: &M4) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

fn srgb(c: f64) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round_ties_even().clamp(0.0, 255.0) as u8
}

fn colour(doc: &Value, material: Option<usize>) -> Result<String, String> {
    let Some(material) = material else {
        return Ok(NO_MATERIAL.into());
    };
    let pbr = item(doc, "materials", material)?.get("pbrMetallicRoughness");
    let c = numbers(
        pbr.and_then(|p| p.get("baseColorFactor")),
        &[0.7, 0.7, 0.7, 1.0],
    );
    let c = |i: usize| srgb(c.get(i).copied().unwrap_or(0.0));
    Ok(format!("#{:02x}{:02x}{:02x}", c(0), c(1), c(2)))
}

/// Parts in first-seen colour order, with the extent of every face.
type Parts = Vec<(String, Vec<Tri>)>;

fn convert(doc: &Value, blob: &[u8]) -> Result<(Parts, P, P), String> {
    let mut parts: Parts = Vec::new();
    let scene = item(
        doc,
        "scenes",
        doc.get("scene").and_then(Value::as_u64).unwrap_or(0) as usize,
    )?;
    let identity: M4 = std::array::from_fn(|i| std::array::from_fn(|j| f64::from(i == j)));
    // Depth-first, as the scene lists them; a node's children follow it.
    let mut stack: Vec<(usize, M4, usize)> = Vec::new();
    let roots = numbers(scene.get("nodes"), &[]);
    for r in roots.iter().rev() {
        stack.push((*r as usize, identity, 0));
    }
    while let Some((i, parent, depth)) = stack.pop() {
        if depth > 64 {
            return Err("glb: nodes nest too deep (a cycle?)".into());
        }
        let node = item(doc, "nodes", i)?;
        let m = multiply(&parent, &local_matrix(node));
        if let Some(mesh) = node.get("mesh").and_then(Value::as_u64) {
            let flip = det3(&m) < 0.0;
            let prims = get(item(doc, "meshes", mesh as usize)?, "primitives")?
                .as_array()
                .ok_or("glb: primitives is not a list")?;
            for prim in prims {
                if prim.get("mode").and_then(Value::as_u64).unwrap_or(4) != 4 {
                    continue;
                }
                let at = index(get(prim, "attributes")?, "POSITION")?;
                let pos: Vec<P> = accessor(doc, blob, at)?
                    .iter()
                    .map(|p| {
                        if p.len() < 3 {
                            Err("glb: POSITION is not VEC3".to_string())
                        } else {
                            Ok(apply(&m, p))
                        }
                    })
                    .collect::<Result<_, _>>()?;
                let idx: Vec<usize> = match prim.get("indices").and_then(Value::as_u64) {
                    Some(a) => accessor(doc, blob, a as usize)?
                        .iter()
                        .map(|v| v[0] as usize)
                        .collect(),
                    None => (0..pos.len()).collect(),
                };
                let color = colour(
                    doc,
                    prim.get("material")
                        .and_then(Value::as_u64)
                        .map(|m| m as usize),
                )?;
                let out = match parts.iter().position(|(c, _)| *c == color) {
                    Some(k) => &mut parts[k].1,
                    None => {
                        parts.push((color, Vec::new()));
                        &mut parts.last_mut().unwrap().1
                    }
                };
                for t in idx.as_chunks::<3>().0 {
                    let (a, mut b, mut c) = (t[0], t[1], t[2]);
                    if flip {
                        std::mem::swap(&mut b, &mut c);
                    }
                    let p = |k: usize| {
                        pos.get(k)
                            .copied()
                            .ok_or_else(|| "glb: index past the positions".to_string())
                    };
                    out.push([p(a)?, p(b)?, p(c)?]);
                }
            }
        }
        let children = numbers(node.get("children"), &[]);
        for c in children.iter().rev() {
            stack.push((*c as usize, m, depth + 1));
        }
    }
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for (_, tris) in &parts {
        for p in tris.iter().flatten() {
            lo = std::array::from_fn(|k| lo[k].min(p[k]));
            hi = std::array::from_fn(|k| hi[k].max(p[k]));
        }
    }
    if lo[0] > hi[0] {
        return Err("glb has no triangles".into());
    }
    Ok((parts, lo, hi))
}

fn normal(t: &Tri) -> Option<P> {
    let [a, b, c] = t;
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = cross(&u, &v);
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    (length > 1e-12).then(|| [n[0] / length, n[1] / length, n[2] / length])
}

fn cross(u: &P, v: &P) -> P {
    [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ]
}

fn dot(a: &P, b: &P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

type Flat = [[f64; 2]; 3];

/// Whether two triangles in a plane share area (separating axes).
fn overlap_2d(p: &Flat, q: &Flat) -> bool {
    for tri in [p, q] {
        for i in 0..3 {
            let (a, b) = (tri[i], tri[(i + 1) % 3]);
            let axis = [a[1] - b[1], b[0] - a[0]];
            let along = |t: &Flat| {
                let v = t.map(|x| axis[0] * x[0] + axis[1] * x[1]);
                (v[0].min(v[1]).min(v[2]), v[0].max(v[1]).max(v[2]))
            };
            let ((pmin, pmax), (qmin, qmax)) = (along(p), along(q));
            if pmax <= qmin + 1e-6 || qmax <= pmin + 1e-6 {
                return false;
            }
        }
    }
    true
}

fn area(f: &Flat) -> f64 {
    ((f[1][0] - f[0][0]) * (f[2][1] - f[0][1]) - (f[2][0] - f[0][0]) * (f[1][1] - f[0][1])).abs()
        / 2.0
}

/// Moves the smaller of each overlapping coplanar same-facing pair `STEP`
/// out along its normal. Returns how many faces moved.
fn separate(parts: &mut Parts) -> usize {
    // (part, triangle, normal, offset), by facing.
    let mut facings: Vec<Facing> = Vec::new();
    for (pi, (_, tris)) in parts.iter().enumerate() {
        for (ti, t) in tris.iter().enumerate() {
            let Some(n) = normal(t) else { continue };
            let d = dot(&n, &t[0]);
            let key = n.map(|x| (x * 100.0).round_ties_even() as i64);
            match facings.iter_mut().find(|(k, _)| *k == key) {
                Some((_, f)) => f.push((d, pi, ti, n)),
                None => facings.push((key, vec![(d, pi, ti, n)])),
            }
        }
    }
    let mut moved = 0;
    for (_, mut found) in facings {
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Runs whose offsets step by no more than PLANE are one plane.
        let mut groups: Vec<Vec<(usize, usize, P)>> = Vec::new();
        let mut last: Option<f64> = None;
        for (d, pi, ti, n) in found {
            if last.is_none_or(|l| d - l > PLANE) {
                groups.push(Vec::new());
            }
            groups.last_mut().unwrap().push((pi, ti, n));
            last = Some(d);
        }
        for group in groups.iter().filter(|g| g.len() >= 2) {
            let n = group[0].2;
            let reference = if n[0].abs() < 0.9 {
                [1.0, 0.0, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            };
            let e1 = cross(&n, &reference);
            let e2 = cross(&n, &e1);
            let flat: Vec<Flat> = group
                .iter()
                .map(|(pi, ti, _)| parts[*pi].1[*ti].map(|p| [dot(&p, &e1), dot(&p, &e2)]))
                .collect();
            let mut lift = vec![0u32; group.len()];
            for a in 0..group.len() {
                for b in a + 1..group.len() {
                    if lift[a] == lift[b] && overlap_2d(&flat[a], &flat[b]) {
                        let small = if area(&flat[a]) < area(&flat[b]) {
                            a
                        } else {
                            b
                        };
                        lift[small] += 1;
                    }
                }
            }
            for ((pi, ti, n), up) in group.iter().zip(&lift) {
                if *up > 0 {
                    let off = STEP * f64::from(*up);
                    for p in parts[*pi].1[*ti].iter_mut() {
                        *p = std::array::from_fn(|k| p[k] + n[k] * off);
                    }
                    moved += 1;
                }
            }
        }
    }
    moved
}

/// A `.glb`'s triangles by colour: faces under the base dropped and
/// coplanar overlapping faces kept 4 mm apart.
pub fn mesh(glb: &[u8]) -> Result<Mesh, String> {
    let (doc, blob) = read_glb(glb)?;
    let (mut parts, lo, hi) = convert(&doc, blob)?;
    // Faces down at the base stand on the ground and are never seen.
    for (_, tris) in parts.iter_mut() {
        tris.retain(|t| {
            !(normal(t).is_some_and(|n| n[1] < -0.99)
                && t.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max) < lo[1] + 0.005)
        });
    }
    parts.retain(|(_, tris)| !tris.is_empty());
    separate(&mut parts);
    parts.sort_by(|a, b| a.0.cmp(&b.0));
    let f = |p: P| p.map(|x| x as f32);
    Ok(Mesh {
        min: f(lo),
        max: f(hi),
        parts: parts
            .into_iter()
            .map(|(color, tris)| Part {
                color,
                points: tris.iter().flatten().map(|p| f(*p)).collect(),
            })
            .collect(),
    })
}

/// [`mesh`], read once a process for each distinct file content.
pub fn cached(glb: &[u8]) -> Result<Arc<Mesh>, String> {
    use std::hash::{Hash, Hasher};
    static CACHE: OnceLock<Mutex<Meshes>> = OnceLock::new();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    glb.hash(&mut h);
    let key = (h.finish(), glb.len());
    let cache = CACHE.get_or_init(Default::default);
    if let Some(m) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return Ok(m.clone());
    }
    let m = Arc::new(mesh(glb)?);
    cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key, m.clone());
    Ok(m)
}

fn mesh_table(lua: &Lua, m: &Mesh) -> mlua::Result<Table> {
    let out = lua.create_table()?;
    out.set("min", lua.create_sequence_from(m.min.map(f64::from))?)?;
    out.set("max", lua.create_sequence_from(m.max.map(f64::from))?)?;
    let parts = lua.create_table_with_capacity(m.parts.len(), 0)?;
    for part in &m.parts {
        let t = lua.create_table_with_capacity(0, 2)?;
        t.set("color", part.color.as_str())?;
        t.set(
            "points",
            lua.create_sequence_from(part.points.iter().flatten().map(|v| f64::from(*v)))?,
        )?;
        parts.push(t)?;
    }
    out.set("parts", parts)?;
    Ok(out)
}

/// The function that finds a plugin file's bytes by its path.
/// Finds assets among the plugins in use on the calling thread
/// (`@plugin/path`).
pub fn from_active() -> Find {
    Arc::new(|name| crate::plugin::registry::active().asset(name))
}

pub type Find = Arc<dyn Fn(&str) -> Option<Arc<[u8]>> + Send + Sync>;

/// Sets the global `assets` table: `assets.mesh(path)`.
pub fn install(lua: &Lua, find: Find) -> mlua::Result<()> {
    let assets = lua.create_table()?;
    assets.set(
        "mesh",
        lua.create_function(move |lua, path: String| {
            let bytes = find(&path)
                .ok_or_else(|| mlua::Error::runtime(format!("assets.mesh: no file `{path}`")))?;
            let m = cached(&bytes)
                .map_err(|e| mlua::Error::runtime(format!("assets.mesh: `{path}`: {e}")))?;
            mesh_table(lua, &m)
        })?,
    )?;
    lua.globals().set("assets", assets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// One primitive: its linear colour (None: no material), positions and
    /// indices (empty: not indexed).
    type Prim = (Option<[f32; 3]>, Vec<[f32; 3]>, Vec<u16>);

    /// A GLB with one mesh of `prims` on the scene's nodes.
    fn glb(prims: &[Prim], nodes: serde_json::Value, roots: &[usize]) -> Vec<u8> {
        let mut bin = Vec::new();
        let (mut views, mut accessors, mut materials, mut primitives) =
            (vec![], vec![], vec![], vec![]);
        for (color, pos, idx) in prims {
            let at = bin.len();
            for p in pos {
                for v in p {
                    bin.extend_from_slice(&v.to_le_bytes());
                }
            }
            views.push(json!({"buffer": 0, "byteOffset": at, "byteLength": pos.len() * 12}));
            accessors.push(json!({"bufferView": views.len() - 1, "componentType": 5126, "count": pos.len(), "type": "VEC3"}));
            let mut prim = json!({"attributes": {"POSITION": accessors.len() - 1}});
            if !idx.is_empty() {
                let at = bin.len();
                for i in idx {
                    bin.extend_from_slice(&i.to_le_bytes());
                }
                while bin.len() % 4 != 0 {
                    bin.push(0);
                }
                views.push(json!({"buffer": 0, "byteOffset": at, "byteLength": idx.len() * 2}));
                accessors.push(json!({"bufferView": views.len() - 1, "componentType": 5123, "count": idx.len(), "type": "SCALAR"}));
                prim["indices"] = json!(accessors.len() - 1);
            }
            if let Some(c) = color {
                materials.push(
                    json!({"pbrMetallicRoughness": {"baseColorFactor": [c[0], c[1], c[2], 1.0]}}),
                );
                prim["material"] = json!(materials.len() - 1);
            }
            primitives.push(prim);
        }
        let doc = json!({
            "asset": {"version": "2.0"},
            "scene": 0,
            "scenes": [{"nodes": roots}],
            "nodes": nodes,
            "meshes": [{"primitives": primitives}],
            "materials": materials,
            "accessors": accessors,
            "bufferViews": views,
            "buffers": [{"byteLength": bin.len()}],
        });
        let mut text = serde_json::to_vec(&doc).unwrap();
        while text.len() % 4 != 0 {
            text.push(b' ');
        }
        let mut out = Vec::new();
        out.extend_from_slice(&GLTF.to_le_bytes());
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&((12 + 8 + text.len() + 8 + bin.len()) as u32).to_le_bytes());
        out.extend_from_slice(&(text.len() as u32).to_le_bytes());
        out.extend_from_slice(&JSON.to_le_bytes());
        out.extend_from_slice(&text);
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(&BIN.to_le_bytes());
        out.extend_from_slice(&bin);
        out
    }

    /// A square in the XZ plane at height `y`, facing up (or down).
    fn square(x0: f32, z0: f32, x1: f32, z1: f32, y: f32, up: bool) -> (Vec<[f32; 3]>, Vec<u16>) {
        let pos = vec![[x0, y, z0], [x0, y, z1], [x1, y, z1], [x1, y, z0]];
        let idx = if up {
            vec![0, 1, 2, 0, 2, 3]
        } else {
            vec![0, 2, 1, 0, 3, 2]
        };
        (pos, idx)
    }

    fn tri_normal(p: &[[f32; 3]]) -> P {
        let t = [0, 1, 2].map(|i| p[i].map(f64::from));
        normal(&t).unwrap()
    }

    #[test]
    fn groups_by_colour_drops_the_base_and_separates_coplanar_faces() {
        let (big, big_i) = square(-1.0, -1.0, 1.0, 1.0, 1.0, true);
        let (small, small_i) = square(-0.2, -0.3, 0.3, 0.2, 1.0, true);
        let (base, base_i) = square(-1.0, -1.0, 1.0, 1.0, 0.0, false);
        let data = glb(
            &[
                (Some([1.0, 0.0, 0.0]), big, big_i),
                (Some([0.0, 0.0, 1.0]), small, small_i),
                (Some([0.0, 1.0, 0.0]), base, base_i),
            ],
            json!([{"mesh": 0}]),
            &[0],
        );
        let m = mesh(&data).unwrap();
        assert_eq!(m.min, [-1.0, 0.0, -1.0]);
        assert_eq!(m.max, [1.0, 1.0, 1.0]);
        // Sorted by colour; the green base faces down at the base: dropped.
        let colours: Vec<&str> = m.parts.iter().map(|p| p.color.as_str()).collect();
        assert_eq!(colours, ["#0000ff", "#ff0000"]);
        let (blue, red) = (&m.parts[0], &m.parts[1]);
        assert_eq!(blue.points.len(), 6);
        assert_eq!(red.points.len(), 6);
        // The smaller face moves 4 mm up off the larger; the larger stays.
        assert!(
            blue.points.iter().all(|p| (p[1] - 1.004).abs() < 1e-5),
            "{:?}",
            blue.points
        );
        assert!(red.points.iter().all(|p| p[1] == 1.0));
        assert!(tri_normal(&blue.points)[1] > 0.99);
        // Cached reads give the same mesh.
        assert_eq!(*cached(&data).unwrap(), m);
        assert!(Arc::ptr_eq(
            &cached(&data).unwrap(),
            &cached(&data).unwrap()
        ));
    }

    #[test]
    fn a_mirroring_transform_keeps_triangles_facing_out() {
        // One up-facing triangle, not indexed, no material, under a parent
        // that mirrors X.
        let tri = vec![[0.0, 1.0, 0.0], [0.0, 1.0, 1.0], [1.0, 1.0, 0.0]];
        let data = glb(
            &[(None, tri, vec![])],
            json!([
                {"scale": [-1.0, 1.0, 1.0], "children": [1]},
                {"mesh": 0, "translation": [0.0, 0.5, 0.0]},
            ]),
            &[0],
        );
        let m = mesh(&data).unwrap();
        assert_eq!(m.parts.len(), 1);
        assert_eq!(m.parts[0].color, NO_MATERIAL);
        let p = &m.parts[0].points;
        assert_eq!(p.len(), 3);
        // Mirrored and lifted, winding swapped so it still faces up.
        assert!(p.iter().all(|q| q[0] <= 0.0 && q[1] == 1.5));
        assert!(tri_normal(p)[1] > 0.99);
        assert_eq!(m.min, [-1.0, 1.5, 0.0]);
    }

    #[test]
    fn rejects_what_is_not_a_glb() {
        assert!(mesh(b"not a glb at all").is_err());
        assert!(mesh(&[]).is_err());
    }

    #[test]
    fn luau_reads_a_mesh_by_path() {
        let (pos, idx) = square(0.0, 0.0, 1.0, 1.0, 0.5, true);
        let data: Arc<[u8]> = glb(
            &[(Some([1.0, 1.0, 1.0]), pos, idx)],
            json!([{"mesh": 0}]),
            &[0],
        )
        .into();
        let lua = Lua::new();
        install(
            &lua,
            Arc::new(move |path: &str| (path == "@std/art/x.glb").then(|| data.clone())),
        )
        .unwrap();
        let (colour, count, top): (String, usize, f64) = lua
            .load(
                r#"local m = assets.mesh("@std/art/x.glb")
                return m.parts[1].color, #m.parts[1].points, m.max[2]"#,
            )
            .eval()
            .unwrap();
        assert_eq!((colour.as_str(), count, top), ("#ffffff", 18, 0.5));
        let err = lua
            .load(r#"return assets.mesh("@std/art/missing.glb")"#)
            .exec()
            .unwrap_err();
        assert!(err.to_string().contains("no file"), "{err}");
    }
}
