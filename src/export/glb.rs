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
struct Writer {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
    materials: Vec<Value>,
    images: Vec<Value>,
    textures: Vec<Value>,
    /// Textures already written, by their pixels.
    shared: HashMap<Vec<u8>, u64>,
    /// Materials already written, by identity.
    known: BTreeMap<Option<String>, usize>,
}

impl Writer {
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

    fn image(&mut self, name: &str, bytes: &[u8], mime: &str) -> Value {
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
            let welded = weld(mesh, &baked_uvs(project, mesh, project_root));
            let pos = self.view(&floats(welded.positions.as_flattened()), Some(34962));
            let norm = self.view(&floats(welded.normals.as_flattened()), Some(34962));
            let uv = self.view(&floats(welded.uvs.as_flattened()), Some(34962));
            // Two bytes an index where they fit.
            let short = welded.positions.len() <= 1 << 16;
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
                let mut map = |name: &str, pixels: &[u8]| {
                    // Roads share their materials' images.
                    if let Some(found) = self.shared.get(pixels) {
                        return Ok::<_, String>(json!({"index": found}));
                    }
                    let png = scene_raster::encode_png(layered.size, layered.size, pixels)?;
                    let texture = self.image(name, &png, "image/png");
                    self.shared
                        .insert(pixels.to_vec(), texture["index"].as_u64().unwrap_or(0));
                    Ok(texture)
                };
                slots.push(json!({
                    "tile_m": layer.tile,
                    "baseColorTexture": map(&layer.name, &layer.base)?,
                    "normalTexture": map(&layer.name, &layer.normal)?,
                    "metallicRoughnessTexture": map(&layer.name, &layer.metal_rough)?,
                }));
            }
            // Without Mapper's plugin: the first material alone.
            let mut first = slots[0]["baseColorTexture"].clone();
            let repeats = 1. / layered.slots[0].tile;
            first["extensions"] = json!({"KHR_texture_transform": {"scale": [repeats, repeats]}});
            entry["pbrMetallicRoughness"] =
                json!({"baseColorTexture": first, "metallicFactor": 0.0});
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
                let mut map = |pixels: &[u8]| {
                    scene_raster::encode_png(splat.size, splat.size, pixels)
                        .map(|png| self.image(&layer.name, &png, "image/png"))
                };
                layers.push(json!({
                    "material": layer.name,
                    "tile_m": layer.tile,
                    "baseColorTexture": map(&layer.base)?,
                    "normalTexture": map(&layer.normal)?,
                    "metallicRoughnessTexture": map(&layer.metal_rough)?,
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
            let png = |pixels: &[u8]| scene_raster::encode_png(baked.size, baked.size, pixels);
            pbr["metallicFactor"] = json!(1.0);
            pbr["roughnessFactor"] = json!(1.0);
            pbr["baseColorTexture"] = self.image(name, &png(&baked.base)?, "image/png");
            pbr["metallicRoughnessTexture"] =
                self.image(name, &png(&baked.metal_rough)?, "image/png");
            entry["normalTexture"] = self.image(name, &png(&baked.normal)?, "image/png");
            if let Some(emissive) = &baked.emissive {
                entry["emissiveTexture"] = self.image(name, &png(emissive)?, "image/png");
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

/// `meshes` as [`super::levels::levels`] lays them out, and each of `copies`
/// as one glTF mesh and a node per copy that draws it.
pub(super) fn encode_glb(
    project: &crate::Project,
    meshes: &[crate::geometry::EvaluatedMesh],
    copies: &[super::instancing::Copies],
    project_root: &Path,
) -> Result<Vec<u8>, String> {
    let mut w = Writer::default();
    let mut nodes = Vec::new();
    let mut drawn = Vec::new();
    for node in super::levels::levels(project, meshes) {
        let primitives = w.primitives(project, &node.meshes, project_root)?;
        if primitives.is_empty() {
            continue;
        }
        let mut entry = json!({"name": node.name, "mesh": drawn.len()});
        if node.translation != [0.; 3] {
            entry["translation"] = json!(node.translation);
        }
        if let Some(extras) = lod(node.level) {
            entry["extras"] = extras;
        }
        drawn.push(json!({"name": node.name, "primitives": primitives}));
        nodes.push(entry);
    }
    // Repeated pieces: the mesh once, a node for each copy.
    for (piece, levels) in copies.iter().zip(super::instancing::shapes(copies)) {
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
    }
    if nodes.is_empty() {
        return Err("evaluated geometry contains no triangles".into());
    }
    let Writer {
        mut bin,
        views,
        accessors,
        materials,
        images,
        textures,
        ..
    } = w;
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let mut json = json!({"asset":{"version":"2.0","generator":"Mapper"},"scene":0,"scenes":[{"nodes":(0..nodes.len()).collect::<Vec<_>>()}],"nodes":nodes,"meshes":drawn,"materials":materials,"images":images,"textures":textures,"buffers":[{"byteLength":bin.len()}],"bufferViews":views,"accessors":accessors});
    if json["materials"].as_array().is_some_and(|m| {
        m.iter().any(|m| {
            m["extras"]["mapper_surface"].is_object() || m["extras"]["mapper_road"].is_object()
        })
    }) {
        json["extensionsUsed"] = json!(["KHR_texture_transform"]);
    }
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
    Ok(glb)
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

/// One vertex for corners that agree in everything, normals to within a
/// thousandth (a flat face's triangles work theirs out a hair apart).
fn weld(mesh: &crate::geometry::EvaluatedMesh, uvs: &[[f32; 2]]) -> Welded {
    let mut out = Welded {
        positions: Vec::new(),
        normals: Vec::new(),
        uvs: Vec::new(),
        indices: Vec::with_capacity(mesh.indices.len()),
    };
    let mut known = std::collections::HashMap::new();
    for &i in &mesh.indices {
        let i = i as usize;
        let (p, n, t) = (mesh.positions[i], mesh.normals[i], uvs[i]);
        let turn = n.map(|v| (v * 1024.).round() as i32 as u32);
        let key = [p[0], p[1], p[2]]
            .map(f32::to_bits)
            .into_iter()
            .chain(turn)
            .chain(t.map(f32::to_bits))
            .collect::<Vec<u32>>();
        let index = *known.entry(key).or_insert_with(|| {
            out.positions.push(p);
            out.normals.push(n);
            out.uvs.push(t);
            out.positions.len() as u32 - 1
        });
        out.indices.push(index);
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
