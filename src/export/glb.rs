//! The drawn geometry as one self-contained glTF binary.
use super::{levels::Level, valid_path};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// UVs for the exported textures: a painted terrain's baked picture covers it
/// exactly once.
fn baked_uvs(
    project: &crate::Project,
    mesh: &crate::geometry::EvaluatedMesh,
    root: &Path,
) -> Vec<[f32; 2]> {
    let uvs = crate::material::uvs(project, mesh, root);
    match project.entities.get(&mesh.entity_id).map(|e| &e.kind) {
        Some(crate::EntityKind::Terrain {
            width,
            depth,
            spacing,
            layers,
            ..
        }) if !layers.is_empty() => uvs
            .into_iter()
            .map(|[u, v]| {
                [
                    u / ((width - 1) as f32 * spacing),
                    v / ((depth - 1) as f32 * spacing),
                ]
            })
            .collect(),
        _ => uvs,
    }
}

/// How far, in meters, a painted terrain's exported mesh may sit from the
/// terrain. Games draw it from its heights; the mesh is for ray casts, things
/// scattered over it and viewers without Mapper's plugin.
const TERRAIN_ERROR_M: f32 = 0.03;
/// Texels a side of a painted terrain's baked picture, which Mapper's plugin
/// replaces with the splat map.
const FALLBACK_SIZE: u32 = 512;

fn painted(project: &crate::Project, mesh: &crate::geometry::EvaluatedMesh) -> bool {
    matches!(
        project.entities.get(&mesh.entity_id).map(|e| &e.kind),
        Some(crate::EntityKind::Terrain { layers, .. }) if !layers.is_empty()
    )
}

/// The fewest triangles within [`TERRAIN_ERROR_M`] of `welded`'s, its edges
/// kept, and the vertices they no longer use dropped:
/// [`super::compact::reorder`] needs every vertex used (meshopt's Rust
/// `optimize_vertex_fetch_remap` cuts its table short otherwise).
fn simplify_terrain(welded: &mut Welded) {
    use meshopt::{SimplifyOptions, VertexDataAdapter};
    let bytes: Vec<u8> = welded
        .positions
        .iter()
        .flatten()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let Ok(vertices) = VertexDataAdapter::new(&bytes, 12, 0) else {
        return;
    };
    welded.indices = meshopt::simplify(
        &welded.indices,
        &vertices,
        0,
        TERRAIN_ERROR_M,
        SimplifyOptions::LockBorder | SimplifyOptions::ErrorAbsolute,
        None,
    );
    let mut to = vec![u32::MAX; welded.positions.len()];
    let mut kept = Welded {
        positions: Vec::new(),
        normals: Vec::new(),
        uvs: Vec::new(),
        indices: std::mem::take(&mut welded.indices),
    };
    for index in &mut kept.indices {
        let from = *index as usize;
        if to[from] == u32::MAX {
            to[from] = kept.positions.len() as u32;
            kept.positions.push(welded.positions[from]);
            kept.normals.push(welded.normals[from]);
            kept.uvs.push(welded.uvs[from]);
        }
        *index = to[from];
    }
    *welded = kept;
}

/// `size` by `size` RGBA pixels no larger than they need to be: halved to
/// `most` texels a side, and a few texels when they are all one color.
fn fit(size: u32, pixels: &[u8], most: u32) -> (u32, std::borrow::Cow<'_, [u8]>) {
    let first = &pixels[..4.min(pixels.len())];
    if size > 4 && most != 0 && pixels.as_chunks::<4>().0.iter().all(|p| p == first) {
        return (4, first.repeat(16).into());
    }
    let (mut size, mut pixels) = (size, std::borrow::Cow::Borrowed(pixels));
    while most != 0 && size > most && size % 2 == 0 {
        let (from, to) = (size as usize, size as usize / 2);
        let mut half = vec![0u8; to * to * 4];
        for (i, out) in half.iter_mut().enumerate() {
            let (texel, c) = (i / 4, i % 4);
            let at = (texel / to * 2 * from + texel % to * 2) * 4 + c;
            let sum: u16 = [at, at + 4, at + from * 4, at + from * 4 + 4]
                .iter()
                .map(|&k| u16::from(pixels[k]))
                .sum();
            *out = ((sum + 2) / 4) as u8;
        }
        (size, pixels) = (to as u32, half.into());
    }
    (size, pixels)
}

/// A procedural surface's identity is its whole recipe, too long to name it by.
fn material_name(identity: &str) -> &str {
    if crate::procedural::strip(identity).is_some() {
        "layered surface"
    } else {
        identity
    }
}

/// The glTF being written: its binary chunk and the arrays that point into it.
#[derive(Default)]
struct Writer<'a> {
    /// Where baked textures go as KTX2 files; PNGs in the binary chunk without.
    ktx2: Option<&'a mut super::ktx2::Shared>,
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
    materials: Vec<Value>,
    images: Vec<Value>,
    textures: Vec<Value>,
    /// Textures already written, by their pixels.
    shared: HashMap<Vec<u8>, u64>,
    /// Textures already written, by their file's bytes.
    files: HashMap<Vec<u8>, usize>,
    /// Materials already written, by identity.
    known: BTreeMap<Option<String>, usize>,
    /// Geometry compressed ([`super::compact`]).
    compact: bool,
    /// Bytes the compressed views decode to, laid out in the fallback
    /// buffer (buffer 1, which holds nothing).
    fallback: usize,
    /// The compressed streams being filled, and each accessor waiting for
    /// its stream's view.
    streams: super::compact::Streams,
    waiting: Vec<(usize, usize)>,
}

impl Writer<'_> {
    /// A texture of `size` by `size` baked RGBA pixels, halved to `most`
    /// texels a side.
    fn baked(
        &mut self,
        name: &str,
        size: u32,
        pixels: &[u8],
        most: u32,
        srgb: bool,
    ) -> Result<Value, String> {
        let (size, pixels) = fit(size, pixels, most);
        let Some(shared) = self.ktx2.as_deref_mut() else {
            let png = scene_raster::encode_png(size, size, &pixels)?;
            return Ok(self.image(name, &png, "image/png"));
        };
        let uri = shared.texture([size, size], &pixels, srgb)?;
        let key = uri.clone().into_bytes();
        if let Some(&texture) = self.files.get(&key) {
            return Ok(json!({"index": texture, "texCoord": 0}));
        }
        self.files.insert(key, self.textures.len());
        let source = self.images.len();
        self.images
            .push(json!({"name": name, "uri": uri, "mimeType": "image/ktx2"}));
        self.textures.push(json!({"source": source}));
        Ok(json!({"index": self.textures.len() - 1, "texCoord": 0}))
    }

    fn view(&mut self, bytes: &[u8], target: Option<u32>) -> usize {
        while self.bin.len() % 4 != 0 {
            self.bin.push(0);
        }
        let offset = self.bin.len();
        self.bin.extend_from_slice(bytes);
        let mut view = json!({"buffer": 0, "byteOffset": offset, "byteLength": bytes.len()});
        if let Some(target) = target {
            view["target"] = json!(target);
        }
        self.views.push(view);
        self.views.len() - 1
    }

    /// A view of `stream` compressed in the binary chunk, decoding into its
    /// place in the fallback buffer.
    fn compressed(&mut self, stream: &super::compact::Stream, target: u32) -> usize {
        while self.bin.len() % 4 != 0 {
            self.bin.push(0);
        }
        let offset = self.bin.len();
        self.bin.extend_from_slice(&stream.bytes);
        while self.fallback % 4 != 0 {
            self.fallback += 1;
        }
        let mut ext = json!({
            "buffer": 0, "byteOffset": offset, "byteLength": stream.bytes.len(),
            "byteStride": stream.stride, "count": stream.count, "mode": stream.mode,
        });
        if let Some(filter) = stream.filter {
            ext["filter"] = json!(filter);
        }
        let mut view = json!({
            "buffer": 1, "byteOffset": self.fallback, "byteLength": stream.raw_len(),
            "target": target, "extensions": {"EXT_meshopt_compression": ext},
        });
        if stream.mode == "ATTRIBUTES" {
            view["byteStride"] = json!(stream.stride);
        }
        self.fallback += stream.raw_len();
        self.views.push(view);
        self.views.len() - 1
    }

    /// Compresses the streams and points their accessors at them.
    fn finish_streams(&mut self) {
        let streams = std::mem::take(&mut self.streams).finish();
        let views: Vec<usize> = streams
            .iter()
            .map(|(kind, stream)| self.compressed(stream, kind.target()))
            .collect();
        for (accessor, stream) in std::mem::take(&mut self.waiting) {
            self.accessors[accessor]["bufferView"] = json!(views[stream]);
        }
    }

    /// A texture of `bytes`, stored once however often it is used.
    fn image(&mut self, name: &str, bytes: &[u8], mime: &str) -> Value {
        if let Some(&texture) = self.files.get(bytes) {
            return json!({"index": texture, "texCoord": 0});
        }
        self.files.insert(bytes.to_vec(), self.textures.len());
        let view = self.view(bytes, None);
        let source = self.images.len();
        self.images
            .push(json!({"name": name,"bufferView":view,"mimeType":mime}));
        self.textures.push(json!({"source":source}));
        json!({"index":self.textures.len() - 1,"texCoord":0})
    }

    /// A primitive for each of `meshes`, their positions as they are.
    fn primitives(
        &mut self,
        project: &crate::Project,
        meshes: &[crate::geometry::EvaluatedMesh],
        project_root: &Path,
    ) -> Result<Vec<Value>, String> {
        let floats =
            |values: &[f32]| -> Vec<u8> { values.iter().flat_map(|v| v.to_le_bytes()).collect() };
        let mut primitives = Vec::new();
        for mesh in meshes {
            if mesh
                .positions
                .iter()
                .chain(&mesh.normals)
                .flatten()
                .chain(mesh.uvs.iter().flatten())
                .any(|x| !x.is_finite())
            {
                return Err("evaluated geometry has non-finite values".into());
            }
            let mut welded = weld(mesh, &baked_uvs(project, mesh, project_root));
            if self.compact && painted(project, mesh) {
                simplify_terrain(&mut welded);
            }
            // Two bytes an index where they fit.
            let short = welded.positions.len() <= 1 << 16;
            if self.compact {
                use super::compact::{Kind, reorder};
                let Welded {
                    positions,
                    normals,
                    uvs,
                    indices,
                } = &mut welded;
                reorder(positions, normals, uvs, indices);
                let a = self.accessors.len();
                let (p, p_at, decoded) = self.streams.floats(positions, Kind::Position);
                let (min, max) = bounds(&decoded);
                let (n, n_at, _) = self.streams.floats(normals, Kind::Normal);
                let (u, u_at, _) = self.streams.floats(uvs, Kind::Uv);
                let (i, i_at) = self.streams.triangles(indices, short);
                let count = positions.len();
                self.accessors.push(json!({"byteOffset":p_at,"componentType":5126,"count":count,"type":"VEC3","min":min,"max":max}));
                self.accessors.push(
                    json!({"byteOffset":n_at,"componentType":5126,"count":count,"type":"VEC3"}),
                );
                self.accessors.push(
                    json!({"byteOffset":u_at,"componentType":5126,"count":count,"type":"VEC2"}),
                );
                self.accessors.push(json!({"byteOffset":i_at,"componentType":if short { 5123 } else { 5125 },"count":indices.len(),"type":"SCALAR"}));
                self.waiting
                    .extend([(a, p), (a + 1, n), (a + 2, u), (a + 3, i)]);
                let material = self.material(project, mesh, project_root)?;
                primitives.push(json!({"attributes":{"POSITION":a,"NORMAL":a+1,"TEXCOORD_0":a+2},"indices":a+3,"material":material,"mode":4}));
                continue;
            }
            let pos = self.view(&floats(welded.positions.as_flattened()), Some(34962));
            let norm = self.view(&floats(welded.normals.as_flattened()), Some(34962));
            let uv = self.view(&floats(welded.uvs.as_flattened()), Some(34962));
            let idx = self.view(
                &welded
                    .indices
                    .iter()
                    .flat_map(|&v| {
                        if short {
                            (v as u16).to_le_bytes().to_vec()
                        } else {
                            v.to_le_bytes().to_vec()
                        }
                    })
                    .collect::<Vec<_>>(),
                Some(34963),
            );
            let min: [f32; 3] = std::array::from_fn(|i| {
                mesh.positions
                    .iter()
                    .map(|p| p[i])
                    .fold(f32::INFINITY, f32::min)
            });
            let max: [f32; 3] = std::array::from_fn(|i| {
                mesh.positions
                    .iter()
                    .map(|p| p[i])
                    .fold(f32::NEG_INFINITY, f32::max)
            });
            let a = self.accessors.len();
            self.accessors.push(json!({"bufferView":pos,"componentType":5126,"count":welded.positions.len(),"type":"VEC3","min":min,"max":max}));
            self.accessors.push(json!({"bufferView":norm,"componentType":5126,"count":welded.normals.len(),"type":"VEC3"}));
            self.accessors.push(
                json!({"bufferView":uv,"componentType":5126,"count":welded.uvs.len(),"type":"VEC2"}),
            );
            self.accessors.push(json!({"bufferView":idx,"componentType":if short { 5123 } else { 5125 },"count":mesh.indices.len(),"type":"SCALAR"}));
            let material = self.material(project, mesh, project_root)?;
            primitives.push(json!({"attributes":{"POSITION":a,"NORMAL":a+1,"TEXCOORD_0":a+2},"indices":a+3,"material":material,"mode":4}));
        }
        Ok(primitives)
    }

    /// The index of `mesh`'s material, written the first time it is used.
    fn material(
        &mut self,
        project: &crate::Project,
        mesh: &crate::geometry::EvaluatedMesh,
        project_root: &Path,
    ) -> Result<usize, String> {
        let identity = crate::material::identity(project, mesh);
        if let Some(&index) = self.known.get(&identity) {
            return Ok(index);
        }
        let key = mesh.material.as_deref();
        let mut entry = json!({"name":identity.as_deref().map(material_name).unwrap_or("default"),"alphaMode":"OPAQUE"});
        let mut pbr =
            json!({"baseColorFactor":[1., 1., 1., 1.],"metallicFactor":0.0,"roughnessFactor":0.8});
        let surface = crate::material::surface(project, mesh, project_root)?;
        // Generic viewers see a painted terrain as one baked picture;
        // the splat map itself travels in the material's extras.
        if let Some(crate::material::Surface::Procedural(layered)) = &surface {
            let mut slots = Vec::new();
            for layer in &layered.slots {
                let mut map = |name: &str, pixels: &[u8], srgb: bool| {
                    // Roads share their materials' images.
                    if let Some(found) = self.shared.get(pixels) {
                        return Ok::<_, String>(json!({"index": found}));
                    }
                    let texture = self.baked(name, layered.size, pixels, 0, srgb)?;
                    self.shared
                        .insert(pixels.to_vec(), texture["index"].as_u64().unwrap_or(0));
                    Ok(texture)
                };
                slots.push(json!({
                    "tile_m": layer.tile,
                    "baseColorTexture": map(&layer.name, &layer.base, true)?,
                    "normalTexture": map(&layer.name, &layer.normal, false)?,
                    "metallicRoughnessTexture": map(&layer.name, &layer.metal_rough, false)?,
                }));
            }
            // Without Mapper's plugin: the first material alone.
            let mut first = slots[0]["baseColorTexture"].clone();
            let repeats = 1. / layered.slots[0].tile;
            first["extensions"] = json!({"KHR_texture_transform": {"scale": [repeats, repeats]}});
            entry["pbrMetallicRoughness"] =
                json!({"baseColorTexture": first, "metallicFactor": 0.0});
            if layered.recipe.blends() {
                entry["alphaMode"] = json!("BLEND");
            }
            entry["extras"] = json!({"mapper_surface": {"recipe": layered.recipe, "slots": slots}});
            self.materials.push(entry);
            self.known.insert(identity, self.materials.len() - 1);
            return Ok(self.materials.len() - 1);
        }
        let (baked, splat) = match surface {
            Some(crate::material::Surface::One(baked)) => (Some(baked), None),
            Some(crate::material::Surface::Procedural(_)) => {
                unreachable!("handled above")
            }
            Some(crate::material::Surface::Blend(splat)) => {
                (Some(std::sync::Arc::new(splat.composite())), Some(splat))
            }
            None => (None, None),
        };
        let painted = splat.is_some();
        if let Some(splat) = splat {
            let samples = (splat.grid[0] * splat.grid[1]) as usize * 4;
            let weights = splat
                .weights
                .chunks_exact(samples)
                .take((splat.layers.len() - 1).div_ceil(4))
                .map(|map| {
                    let png = scene_raster::encode_png(splat.grid[0], splat.grid[1], map)?;
                    Ok(self.image("weights", &png, "image/png"))
                })
                .collect::<Result<Vec<_>, String>>()?;
            let mut layers = Vec::new();
            for layer in &splat.layers {
                let mut map = |pixels: &[u8], srgb: bool| {
                    self.baked(&layer.name, splat.size, pixels, 0, srgb)
                };
                layers.push(json!({
                    "material": layer.name,
                    "tile_m": layer.tile,
                    "baseColorTexture": map(&layer.base, true)?,
                    "normalTexture": map(&layer.normal, false)?,
                    "metallicRoughnessTexture": map(&layer.metal_rough, false)?,
                }));
            }
            entry["extras"] = json!({"mapper_splat": {
                "extent_m": splat.extent(),
                "grid": splat.grid,
                "weight_maps": weights,
                "layers": layers,
            }});
        }
        if let Some(baked) = baked {
            let name = identity.as_deref().map(material_name).unwrap_or("material");
            let most = if painted { FALLBACK_SIZE } else { u32::MAX };
            pbr["baseColorTexture"] = self.baked(name, baked.size, &baked.base, most, true)?;
            // A painted terrain's fallback is its color alone.
            if !painted {
                pbr["metallicFactor"] = json!(1.0);
                pbr["roughnessFactor"] = json!(1.0);
                pbr["metallicRoughnessTexture"] =
                    self.baked(name, baked.size, &baked.metal_rough, most, false)?;
                entry["normalTexture"] =
                    self.baked(name, baked.size, &baked.normal, most, false)?;
            }
            if let Some(emissive) = &baked.emissive {
                entry["emissiveTexture"] = self.baked(name, baked.size, emissive, most, true)?;
                entry["emissiveFactor"] = json!([1., 1., 1.]);
            }
            if baked.translucent {
                entry["alphaMode"] = json!("BLEND");
            }
        } else if let Some(material) = key {
            if let Some(glow) = material.strip_prefix("glow:") {
                let color = parse_color(glow)?;
                pbr["baseColorFactor"] = json!(color);
                entry["emissiveFactor"] = json!([color[0], color[1], color[2]]);
            } else if material.starts_with('#') {
                let color = parse_color(material)?;
                pbr["baseColorFactor"] = json!(color);
                if color[3] < 1.0 {
                    entry["alphaMode"] = json!("BLEND");
                }
            } else {
                let (bytes, mime) = read_texture(project_root, material)?;
                pbr["baseColorTexture"] = self.image(material, &bytes, mime);
            }
        }
        entry["pbrMetallicRoughness"] = pbr;
        self.materials.push(entry);
        self.known.insert(identity, self.materials.len() - 1);
        Ok(self.materials.len() - 1)
    }
}

/// Which level a game draws at what distance (`mapper_terrain` does).
fn lod(level: Level) -> Option<Value> {
    match level {
        Level::Always => None,
        Level::Near(d) => Some(json!({"mapper_lod": {"level": "near", "until_m": d}})),
        Level::Far(d) => Some(json!({"mapper_lod": {"level": "far", "from_m": d}})),
    }
}

/// Where the BSN puts one of the glTF's scenes: a part of the map, or a
/// copy of a repeated piece.
pub(super) struct Placed {
    pub name: String,
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    /// The glTF scene it draws (`#SceneN`).
    pub scene: usize,
}

/// `meshes` as [`super::levels::levels`] lays them out, and each of `copies`
/// as one glTF mesh and a node per copy that draws it.
///
/// Scene 0 is the whole map, for any glTF viewer. Each further scene is one
/// part (an entity's levels, or a cell) or one repeated piece, at its own
/// origin; the [`Placed`] list says where each goes, so a scene file can
/// place them as entities of their own that share the meshes.
#[cfg(test)]
pub(super) fn encode_glb(
    project: &crate::Project,
    meshes: &[crate::geometry::EvaluatedMesh],
    copies: &[super::instancing::Copies],
    project_root: &Path,
    compact: bool,
) -> Result<(Vec<u8>, Vec<Placed>), String> {
    encode_glb_with(project, meshes, copies, project_root, compact, None)
}

pub(super) fn encode_glb_with(
    project: &crate::Project,
    meshes: &[crate::geometry::EvaluatedMesh],
    copies: &[super::instancing::Copies],
    project_root: &Path,
    compact: bool,
    ktx2: Option<&mut super::ktx2::Shared>,
) -> Result<(Vec<u8>, Vec<Placed>), String> {
    let mut w = Writer {
        ktx2,
        compact,
        ..Writer::default()
    };
    let mut nodes = Vec::new();
    let mut drawn = Vec::new();
    // Each part's nodes at its origin, and where it goes.
    let mut parts: BTreeMap<String, ([f32; 3], Vec<Value>)> = BTreeMap::new();
    for node in super::levels::levels(project, meshes, true) {
        let primitives = w.primitives(project, &node.meshes, project_root)?;
        if primitives.is_empty() {
            continue;
        }
        let mut entry = json!({"name": node.name, "mesh": drawn.len()});
        if let Some(extras) = lod(node.level) {
            entry["extras"] = extras;
        }
        parts
            .entry(node.part.clone())
            .or_insert_with(|| (node.translation, Vec::new()))
            .1
            .push(entry.clone());
        if node.translation != [0.; 3] {
            entry["translation"] = json!(node.translation);
        }
        drawn.push(json!({"name": node.name, "primitives": primitives}));
        nodes.push(entry);
    }
    // Repeated pieces: the mesh once, a node for each copy.
    let mut pieces = Vec::new();
    for (piece, levels) in copies.iter().zip(super::instancing::shapes(copies)) {
        let mut origin = Vec::new();
        for (level, meshes) in levels {
            let primitives = w.primitives(project, &meshes, project_root)?;
            if primitives.is_empty() {
                continue;
            }
            let suffix = match level {
                Level::Always => "",
                Level::Near(_) => " near",
                Level::Far(_) => " far",
            };
            let mesh = drawn.len();
            drawn
                .push(json!({"name": format!("{}{suffix}", piece.name), "primitives": primitives}));
            let mut first = json!({"name": format!("{}{suffix}", piece.name), "mesh": mesh});
            if let Some(extras) = lod(level) {
                first["extras"] = extras;
            }
            origin.push(first);
            for frame in &piece.frames {
                let mut entry = json!({"name": format!("{}{suffix}", frame.name), "mesh": mesh});
                if frame.translation != [0.; 3] {
                    entry["translation"] = json!(frame.translation);
                }
                if frame.rotation != [0., 0., 0., 1.] {
                    entry["rotation"] = json!(frame.rotation);
                }
                if let Some(extras) = lod(level) {
                    entry["extras"] = extras;
                }
                nodes.push(entry);
            }
        }
        if !origin.is_empty() {
            pieces.push((piece, origin));
        }
    }
    if nodes.is_empty() {
        return Err("evaluated geometry contains no triangles".into());
    }
    let mut scenes = vec![json!({"name": "map", "nodes": (0..nodes.len()).collect::<Vec<_>>()})];
    let mut placed = Vec::new();
    let mut scene = |name: &str, entries: Vec<Value>, nodes: &mut Vec<Value>| {
        let first = nodes.len();
        nodes.extend(entries);
        scenes.push(json!({"name": name, "nodes": (first..nodes.len()).collect::<Vec<_>>()}));
        scenes.len() - 1
    };
    for (part, (translation, entries)) in parts {
        let index = scene(&part, entries, &mut nodes);
        placed.push(Placed {
            name: part,
            translation,
            rotation: [0., 0., 0., 1.],
            scene: index,
        });
    }
    for (piece, origin) in pieces {
        let index = scene(&piece.name, origin, &mut nodes);
        for frame in &piece.frames {
            placed.push(Placed {
                name: frame.name.clone(),
                translation: frame.translation,
                rotation: frame.rotation,
                scene: index,
            });
        }
    }
    w.finish_streams();
    let Writer {
        mut bin,
        views,
        accessors,
        materials,
        images,
        textures,
        fallback,
        ..
    } = w;
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let mut buffers = vec![json!({"byteLength":bin.len()})];
    if fallback > 0 {
        buffers.push(json!({"byteLength": fallback, "extensions": {"EXT_meshopt_compression": {"fallback": true}}}));
    }
    let mut json = json!({"asset":{"version":"2.0","generator":"Mapper"},"scene":0,"scenes":scenes,"nodes":nodes,"meshes":drawn,"materials":materials,"images":images,"textures":textures,"buffers":buffers,"bufferViews":views,"accessors":accessors});
    let mut used = Vec::new();
    if json["materials"].as_array().is_some_and(|m| {
        m.iter().any(|m| {
            m["extras"]["mapper_surface"].is_object() || m["extras"]["mapper_road"].is_object()
        })
    }) {
        used.push("KHR_texture_transform");
    }
    if fallback > 0 {
        used.push("EXT_meshopt_compression");
        json["extensionsRequired"] = json!(["EXT_meshopt_compression"]);
    }
    if !used.is_empty() {
        json["extensionsUsed"] = json!(used);
    }
    trim(&mut json);
    let mut text = serde_json::to_vec(&json).map_err(|e| e.to_string())?;
    while text.len() % 4 != 0 {
        text.push(b' ');
    }
    let total =
        u32::try_from(12usize + 8 + text.len() + 8 + bin.len()).map_err(|_| "GLB exceeds 4 GB")?;
    let mut glb = Vec::new();
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&total.to_le_bytes());
    glb.extend_from_slice(&(text.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(&text);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"BIN\0");
    glb.extend_from_slice(&bin);
    Ok((glb, placed))
}

/// Numbers as the `f32` they came from, written shortest (`0.4`, not
/// `0.4000000059604645`): what any reader gets back is the same.
fn trim(value: &mut Value) {
    match value {
        Value::Number(n) if n.is_f64() => {
            if let Some(x) = n.as_f64().map(|x| x as f32)
                && x.is_finite()
                && let Ok(short) = format!("{x}").parse::<f64>()
                && let Some(number) = serde_json::Number::from_f64(short)
            {
                *n = number;
            }
        }
        Value::Array(items) => items.iter_mut().for_each(trim),
        Value::Object(map) => map.values_mut().for_each(trim),
        _ => {}
    }
}
pub(super) fn read_texture(root: &Path, path: &str) -> Result<(Vec<u8>, &'static str), String> {
    if !valid_path(path) {
        return Err(format!(
            "texture `{path}` must be a project-relative path without traversal"
        ));
    }
    let mime = match Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        _ => return Err(format!("texture `{path}` must be PNG or JPEG")),
    };
    let file = root.join(path);
    let canonical = std::fs::canonicalize(&file).map_err(|e| format!("texture `{path}`: {e}"))?;
    if !canonical.starts_with(root) || !canonical.is_file() {
        return Err(format!("texture `{path}` escapes the project directory"));
    }
    let bytes = std::fs::read(&canonical).map_err(|e| format!("texture `{path}`: {e}"))?;
    let valid = match mime {
        "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        _ => bytes.starts_with(&[0xff, 0xd8, 0xff]),
    };
    if !valid {
        return Err(format!(
            "texture `{path}` does not match its {mime} extension"
        ));
    }
    Ok((bytes, mime))
}

struct Welded {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

/// Corners whose normals differ by less than this share a vertex, with the
/// mean normal: a curved road or wall shades smooth, a kerb or a box's edge
/// (much more) stays sharp.
const SMOOTH_DEG: f32 = 20.;

/// The least and greatest of each coordinate.
fn bounds(points: &[[f32; 3]]) -> ([f32; 3], [f32; 3]) {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for p in points {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    (lo, hi)
}

/// One vertex for corners that agree in position (to a tenth of a
/// millimeter) and UV, and whose normals are within [`SMOOTH_DEG`].
fn weld(mesh: &crate::geometry::EvaluatedMesh, uvs: &[[f32; 2]]) -> Welded {
    let mut out = Welded {
        positions: Vec::new(),
        normals: Vec::new(),
        uvs: Vec::new(),
        indices: Vec::with_capacity(mesh.indices.len()),
    };
    let close = SMOOTH_DEG.to_radians().cos();
    // By place and UV: each vertex there, with the first normal that made it.
    let mut known: HashMap<[i64; 5], Vec<(u32, [f32; 3])>> = HashMap::new();
    let mut sums: Vec<[f32; 3]> = Vec::new();
    for &i in &mesh.indices {
        let i = i as usize;
        let (p, n, t) = (mesh.positions[i], mesh.normals[i], uvs[i]);
        let key = [
            (p[0] * 1e4).round() as i64,
            (p[1] * 1e4).round() as i64,
            (p[2] * 1e4).round() as i64,
            (t[0] * 1e5).round() as i64,
            (t[1] * 1e5).round() as i64,
        ];
        let here = known.entry(key).or_default();
        let found = here
            .iter()
            .find(|(_, first)| first[0] * n[0] + first[1] * n[1] + first[2] * n[2] >= close)
            .map(|&(index, _)| index);
        let index = found.unwrap_or_else(|| {
            out.positions.push(p);
            out.normals.push(n);
            out.uvs.push(t);
            sums.push([0.; 3]);
            let index = out.positions.len() as u32 - 1;
            here.push((index, n));
            index
        });
        let sum = &mut sums[index as usize];
        for a in 0..3 {
            sum[a] += n[a];
        }
        out.indices.push(index);
    }
    for (normal, sum) in out.normals.iter_mut().zip(sums) {
        let length = (sum[0] * sum[0] + sum[1] * sum[1] + sum[2] * sum[2]).sqrt();
        if length > 1e-6 {
            *normal = sum.map(|v| v / length);
        }
    }
    out
}

fn parse_color(s: &str) -> Result<[f32; 4], String> {
    let h = s
        .strip_prefix('#')
        .filter(|s| (s.len() == 6 || s.len() == 8) && s.is_ascii())
        .ok_or_else(|| format!("unsupported material `{s}`: expected #RRGGBB or #RRGGBBAA"))?;
    let mut rgba = [1.; 4];
    for (i, component) in rgba.iter_mut().enumerate().take(h.len() / 2) {
        let byte = u8::from_str_radix(&h[i * 2..i * 2 + 2], 16)
            .map_err(|_| format!("invalid material color `{s}`"))?;
        let v = byte as f32 / 255.;
        *component = if i == 3 {
            v
        } else if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        };
    }
    Ok(rgba)
}

#[cfg(test)]
mod terrain_tests {
    #[test]
    fn a_simplified_terrain_uses_every_vertex_it_keeps() {
        let n = 40u32;
        let mut w = super::Welded {
            positions: Vec::new(),
            normals: Vec::new(),
            uvs: Vec::new(),
            indices: Vec::new(),
        };
        for z in 0..=n {
            for x in 0..=n {
                w.positions.push([x as f32, 0., z as f32]);
                w.normals.push([0., 1., 0.]);
                w.uvs.push([x as f32, z as f32]);
            }
        }
        for z in 0..n {
            for x in 0..n {
                let v = z * (n + 1) + x;
                w.indices
                    .extend([v, v + n + 1, v + 1, v + 1, v + n + 1, v + n + 2]);
            }
        }
        super::simplify_terrain(&mut w);
        assert!(
            w.indices.len() < (n * n) as usize,
            "{}",
            w.indices.len() / 3
        );
        let mut used = vec![false; w.positions.len()];
        for &i in &w.indices {
            used[i as usize] = true;
        }
        assert!(used.iter().all(|&u| u));
        for (p, uv) in w.positions.iter().zip(&w.uvs) {
            assert_eq!([p[0], p[2]], *uv);
        }
    }
}
