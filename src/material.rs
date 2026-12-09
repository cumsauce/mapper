//! Modeler's materials, read from its library and baked for Mapper. A brush
//! names one as `mat:<name>`; the graph itself is edited in Modeler.
use crate::{EntityKind, Project, TerrainLayer, geometry::EvaluatedMesh};
use modeler_material::{MatDoc, Samples, bake, doc::sphere_preview};
use scene_raster::Canvas;
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::SystemTime,
};

pub const PREFIX: &str = "mat:";

/// RGBA8 textures of one repeat.
pub struct Baked {
    pub size: u32,
    /// Meters one repeat covers.
    pub tile: f32,
    pub base: Vec<u8>,
    /// glTF packing: roughness in green, metallic in blue.
    pub metal_rough: Vec<u8>,
    pub normal: Vec<u8>,
    pub emissive: Option<Vec<u8>>,
    pub translucent: bool,
}

/// Library folders, nearest first: each `.modeler/materials` above the map,
/// the shared library, then the other projects Modeler has saved into.
fn folders(root: &Path) -> Vec<PathBuf> {
    let set = |name| std::env::var_os(name).filter(|v| !v.is_empty());
    let overridden = set("FRIENDSLOP_DATA_DIR").map(PathBuf::from);
    let mut found: Vec<PathBuf> = Vec::new();
    if overridden.is_none() {
        found.extend(root.ancestors().map(|dir| dir.join(".modeler/materials")));
    }
    let data = overridden.or_else(|| {
        let data = if cfg!(target_os = "macos") {
            "Library/Application Support"
        } else {
            ".local/share"
        };
        set("HOME").map(|home| PathBuf::from(home).join(data))
    });
    if let Some(data) = data {
        let modeler = data.join("friendslop/modeler");
        found.push(modeler.join("materials"));
        found.extend(
            projects(&modeler)
                .into_iter()
                .map(|project| project.join(".modeler/materials")),
        );
    }
    let mut seen = HashSet::new();
    found.retain(|dir| dir.is_dir() && seen.insert(dir.canonicalize().unwrap_or(dir.clone())));
    found
}

/// Modeler's list of the project folders its calls have named.
fn projects(modeler: &Path) -> Vec<PathBuf> {
    std::fs::read_to_string(modeler.join("projects.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn read(path: &Path) -> Option<MatDoc> {
    serde_json::from_str::<MatDoc>(&std::fs::read_to_string(path).ok()?)
        .ok()
        .filter(|doc| doc.domain == "tile")
}

/// A tiling material a map can use.
pub struct Entry {
    pub name: String,
    /// Meters one repeat covers.
    pub tile: f32,
    /// The library folder it comes from.
    pub folder: PathBuf,
    /// What it was saved with, if anything.
    pub description: String,
    pub tags: Vec<String>,
}

/// The material files of the library folders, nearest first.
fn files(root: &Path) -> impl Iterator<Item = (String, PathBuf)> {
    folders(root).into_iter().flat_map(|folder| {
        std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let name = path.file_stem()?.to_str()?.to_owned();
                (path.extension()? == "json" && valid_name(&name)).then_some((name, path))
            })
    })
}

/// The tiling materials a map can use, by name. The nearest folder wins.
pub fn library(root: &Path) -> Vec<Entry> {
    let mut found = BTreeMap::new();
    let mut indexes: HashMap<PathBuf, Value> = HashMap::new();
    for (name, path) in files(root) {
        if found.contains_key(&name) {
            continue;
        }
        let (Some(doc), Some(folder)) = (read(&path), path.parent()) else {
            continue;
        };
        let index = indexes.entry(folder.to_owned()).or_insert_with(|| {
            std::fs::read_to_string(folder.join("catalog.json"))
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok())
                .unwrap_or_default()
        });
        let file = format!("{name}.json");
        let saved = index["entries"]
            .as_array()
            .and_then(|all| all.iter().find(|entry| entry["file"] == file.as_str()));
        found.insert(
            name.clone(),
            Entry {
                name,
                tile: doc.tile,
                folder: folder.to_owned(),
                description: saved
                    .and_then(|entry| entry["description"].as_str())
                    .unwrap_or_default()
                    .to_owned(),
                tags: saved
                    .and_then(|entry| serde_json::from_value(entry["tags"].clone()).ok())
                    .unwrap_or_default(),
            },
        );
    }
    found.into_values().collect()
}

/// Changes whenever a library material is saved, added or removed.
pub fn stamp(root: &Path) -> u64 {
    let mut all: Vec<_> = files(root)
        .map(|(_, path)| {
            let changed = path.metadata().and_then(|m| m.modified()).ok();
            (path, changed)
        })
        .collect();
    all.sort();
    let mut hasher = DefaultHasher::new();
    all.hash(&mut hasher);
    hasher.finish()
}

const CELL: usize = 192;
const LABEL: usize = 20;
const COLUMNS: usize = 4;

/// A PNG of lit spheres, one per named material, in reading order.
pub fn sheet(root: &Path, names: &[String]) -> Result<Vec<u8>, String> {
    let columns = names.len().clamp(1, COLUMNS);
    let rows = names.len().div_ceil(columns).max(1);
    let mut out = Canvas::new(columns * CELL, rows * (CELL + LABEL), [24, 24, 28, 255]);
    for (index, name) in names.iter().enumerate() {
        let (x, y) = (index % columns * CELL, index / columns * (CELL + LABEL));
        let doc = files(root)
            .filter(|(found, _)| found == name)
            .find_map(|(_, path)| read(&path));
        let baked = doc.and_then(|doc| {
            let samples = Samples::tile(256, doc.tile);
            let channels = bake(&doc.nodes, &doc.params, &samples, true).ok()?;
            Some(sphere_preview(&doc, &channels, CELL, doc.tile * 2.))
        });
        if let Some(sphere) = &baked {
            for row in 0..CELL {
                let to = ((y + row) * out.w + x) * 4;
                out.px[to..to + CELL * 4].copy_from_slice(&sphere.px[row * CELL * 4..][..CELL * 4]);
            }
        }
        let label = match baked {
            Some(_) => name.clone(),
            None => format!("{name} (broken)"),
        };
        out.text(x + 4, y + CELL + 4, &label, 1);
    }
    out.to_png()
}

type Cache = HashMap<PathBuf, (SystemTime, Arc<Baked>)>;

/// Bakes a library material, reusing the result until its file changes.
pub fn load(root: &Path, name: &str) -> Result<Arc<Baked>, String> {
    if !valid_name(name) {
        return Err(format!("`{name}` is not a material name"));
    }
    let (path, changed) = folders(root)
        .into_iter()
        .map(|folder| folder.join(format!("{name}.json")))
        .find_map(|path| {
            let changed = path.metadata().ok()?.modified().ok()?;
            Some((path, changed))
        })
        .ok_or_else(|| format!("no material named `{name}` in Modeler's library"))?;
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some((at, baked)) = cache.lock().ok().and_then(|c| c.get(&path).cloned()) {
        if at == changed {
            return Ok(baked);
        }
    }
    let doc = read(&path).ok_or_else(|| format!("material `{name}` is not a tiling material"))?;
    let size = doc.resolution.clamp(16, 1024);
    let channels = bake(
        &doc.nodes,
        &doc.params,
        &Samples::tile(size as usize, doc.tile),
        true,
    )
    .map_err(|e| format!("material `{name}`: {e}"))?;
    let byte = |x: f32| (x.clamp(0., 1.) * 255. + 0.5) as u8;
    let color = |c: [f32; 3]| c.map(|x| byte(modeler_material::bake::to_srgb(x)));
    let count = channels.w * channels.h;
    let mut base = Vec::with_capacity(count * 4);
    let mut metal_rough = Vec::with_capacity(count * 4);
    let mut normal = Vec::with_capacity(count * 4);
    for i in 0..count {
        let [r, g, b] = color(channels.base_color[i]);
        base.extend([r, g, b, byte(channels.opacity[i])]);
        metal_rough.extend([
            255,
            byte(channels.roughness[i]),
            byte(channels.metallic[i]),
            255,
        ]);
        let [x, y, z] = channels.normal[i].map(|v| byte(v * 0.5 + 0.5));
        normal.extend([x, y, z, 255]);
    }
    let emissive = channels.driven.contains(&"emissive").then(|| {
        channels
            .emissive
            .iter()
            .flat_map(|&c| {
                let [r, g, b] = color(c);
                [r, g, b, 255]
            })
            .collect()
    });
    let baked = Arc::new(Baked {
        size,
        tile: doc.tile.max(1e-6),
        translucent: base.chunks_exact(4).any(|p| p[3] < 255),
        base,
        metal_rough,
        normal,
        emissive,
    });
    if let Ok(mut cache) = cache.lock() {
        cache.insert(path, (changed, baked.clone()));
    }
    Ok(baked)
}

/// The painted layers of a mesh's terrain, with the ground they cover.
fn painted<'a>(
    project: &'a Project,
    mesh: &EvaluatedMesh,
) -> Option<(&'a [TerrainLayer], u32, u32, f32)> {
    match &project.entities.get(&mesh.entity_id)?.kind {
        EntityKind::Terrain {
            width,
            depth,
            spacing,
            layers,
            ..
        } if !layers.is_empty() => Some((layers, *width, *depth, *spacing)),
        _ => None,
    }
}

/// A name shared by meshes that look the same.
pub fn identity(project: &Project, mesh: &EvaluatedMesh) -> Option<String> {
    match painted(project, mesh) {
        Some(_) => Some(format!("painted:{}", mesh.entity_id)),
        None => mesh.material.clone(),
    }
}

/// How a textured mesh looks.
pub enum Surface {
    /// One material, read at UVs counting repeats.
    One(Arc<Baked>),
    /// A painted terrain's splat map, read at UVs counting local meters.
    Blend(Box<Splat>),
    /// Layers and weathering over tiling materials, at UVs counting meters
    /// (a `surface:` material; see [`crate::procedural`]).
    Procedural(Box<crate::procedural::Procedural>),
}

/// The layers of a painted terrain, the standard splat-map arrangement: tiled
/// layer textures of one size, blended by per-sample weight maps.
pub struct Splat {
    /// Texels a side of every layer.
    pub size: u32,
    /// The terrain's own material first, then the painted ones in order.
    pub layers: Vec<Layer>,
    /// Height samples across and down; the weight maps have one texel each.
    pub grid: [u32; 2],
    pub spacing: f32,
    /// Eight coverages per sample as two RGBA maps, one after the other.
    pub weights: Vec<u8>,
}

#[derive(Clone)]
pub struct Layer {
    pub name: String,
    /// Meters one repeat covers.
    pub tile: f32,
    pub base: Vec<u8>,
    pub metal_rough: Vec<u8>,
    pub normal: Vec<u8>,
}

/// A surface at one point.
pub struct Texel {
    /// Linear light.
    pub color: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    /// Tangent space, +Y toward the top of the texture.
    pub normal: [f32; 3],
    /// Linear light.
    pub emissive: [f32; 3],
    /// Under a half, the surface is not there.
    pub alpha: f32,
}

fn linear(v: u8) -> f32 {
    let v = f32::from(v) / 255.;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// Reads one repeating map at (u, v) in repeats.
fn read_map(map: &[u8], size: u32, u: f32, v: f32) -> [u8; 3] {
    let n = size as usize;
    let at = |t: f32| (t.rem_euclid(1.) * n as f32) as usize % n;
    let i = (at(v) * n + at(u)) * 4;
    [map[i], map[i + 1], map[i + 2]]
}

impl Splat {
    pub fn extent(&self) -> [f32; 2] {
        self.grid.map(|n| (n - 1) as f32 * self.spacing)
    }

    /// Coverage of each painted layer at a point, bilinear between samples.
    fn coverage(&self, x: f32, z: f32) -> [f32; 8] {
        let [w, d] = self.grid.map(|n| n as usize);
        let gx = (x / self.spacing).clamp(0., (w - 1) as f32);
        let gz = (z / self.spacing).clamp(0., (d - 1) as f32);
        let (ix, iz) = ((gx as usize).min(w - 2), (gz as usize).min(d - 2));
        let (fx, fz) = (gx - ix as f32, gz - iz as f32);
        std::array::from_fn(|layer| {
            let at = |dx: usize, dz: usize| {
                let sample = (iz + dz) * w + ix + dx;
                let i = (layer / 4) * w * d * 4 + sample * 4 + layer % 4;
                f32::from(self.weights[i]) / 255.
            };
            let near = at(0, 0) + (at(1, 0) - at(0, 0)) * fx;
            let far = at(0, 1) + (at(1, 1) - at(0, 1)) * fx;
            near + (far - near) * fz
        })
    }

    /// The blend at a point in local meters, composited like the shader.
    fn sample(&self, x: f32, z: f32) -> Texel {
        let coverage = self.coverage(x, z);
        let mut out = Texel {
            alpha: 1.,
            color: [0.; 3],
            roughness: 0.,
            metallic: 0.,
            normal: [0.; 3],
            emissive: [0.; 3],
        };
        for (index, layer) in self.layers.iter().enumerate() {
            let weight = if index == 0 { 1. } else { coverage[index - 1] };
            if weight <= 0. {
                continue;
            }
            let (u, v) = (x / layer.tile, z / layer.tile);
            let color = read_map(&layer.base, self.size, u, v).map(linear);
            let [_, rough, metal] = read_map(&layer.metal_rough, self.size, u, v);
            let normal =
                read_map(&layer.normal, self.size, u, v).map(|c| f32::from(c) / 255. * 2. - 1.);
            let mix = |under: f32, over: f32| under + (over - under) * weight;
            out.color = std::array::from_fn(|i| mix(out.color[i], color[i]));
            out.normal = std::array::from_fn(|i| mix(out.normal[i], normal[i]));
            out.roughness = mix(out.roughness, f32::from(rough) / 255.);
            out.metallic = mix(out.metallic, f32::from(metal) / 255.);
        }
        out
    }

    /// The whole terrain as one picture, for viewers without splat shading.
    pub fn composite(&self) -> Baked {
        let extent = self.extent();
        let size = ((extent[0].max(extent[1]) * 64.) as u32)
            .next_power_of_two()
            .clamp(256, 2048);
        let byte = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as u8;
        let (mut base, mut metal_rough, mut normal) = (Vec::new(), Vec::new(), Vec::new());
        for row in 0..size {
            for column in 0..size {
                let t = self.sample(
                    (column as f32 + 0.5) / size as f32 * extent[0],
                    (row as f32 + 0.5) / size as f32 * extent[1],
                );
                let [r, g, b] = t.color.map(|c| byte(modeler_material::bake::to_srgb(c)));
                base.extend([r, g, b, 255]);
                metal_rough.extend([255, byte(t.roughness), byte(t.metallic), 255]);
                let [x, y, z] = t.normal.map(|v| byte(v * 0.5 + 0.5));
                normal.extend([x, y, z, 255]);
            }
        }
        Baked {
            size,
            tile: 1.,
            base,
            metal_rough,
            normal,
            emissive: None,
            translucent: false,
        }
    }
}

impl Layer {
    /// The maps of `size` texels a side at `uv` repeats.
    pub(crate) fn sample(&self, size: u32, [u, v]: [f32; 2]) -> mapper_terrain::surface::Point {
        let [_, rough, metal] = read_map(&self.metal_rough, size, u, v);
        mapper_terrain::surface::Point {
            color: read_map(&self.base, size, u, v).map(linear),
            roughness: f32::from(rough) / 255.,
            metallic: f32::from(metal) / 255.,
            normal: read_map(&self.normal, size, u, v).map(|c| f32::from(c) / 255. * 2. - 1.),
            alpha: 1.,
        }
    }
}

impl Surface {
    pub fn sample(&self, uv: [f32; 2]) -> Texel {
        match self {
            Self::Blend(splat) => splat.sample(uv[0], uv[1]),
            Self::Procedural(layered) => {
                let p = layered.sample(uv);
                Texel {
                    color: p.color,
                    roughness: p.roughness,
                    metallic: p.metallic,
                    normal: p.normal,
                    emissive: [0.; 3],
                    alpha: layered.recipe.presence(uv),
                }
            }
            Self::One(baked) => {
                let at = |map: &[u8]| read_map(map, baked.size, uv[0], uv[1]);
                let [_, rough, metal] = at(&baked.metal_rough);
                Texel {
                    alpha: 1.,
                    color: at(&baked.base).map(linear),
                    roughness: f32::from(rough) / 255.,
                    metallic: f32::from(metal) / 255.,
                    normal: at(&baked.normal).map(|c| f32::from(c) / 255. * 2. - 1.),
                    emissive: baked
                        .emissive
                        .as_ref()
                        .map_or([0.; 3], |map| at(map).map(linear)),
                }
            }
        }
    }
}

/// The textures a mesh needs: a Modeler material, or a painted terrain's
/// splat map. Plain colors and image files need none.
pub fn surface(
    project: &Project,
    mesh: &EvaluatedMesh,
    root: &Path,
) -> Result<Option<Surface>, String> {
    if let Some((layers, width, depth, spacing)) = painted(project, mesh) {
        return splat(
            mesh.material.as_deref(),
            layers,
            [width, depth],
            spacing,
            root,
        )
        .map(|splat| Some(Surface::Blend(Box::new(splat))));
    }
    let Some(material) = mesh.material.as_deref() else {
        return Ok(None);
    };
    if let Some(sheet) = crate::procedural::strip(material) {
        return crate::procedural::load(root, sheet)
            .map(|layered| Some(Surface::Procedural(Box::new(layered))));
    }
    material
        .strip_prefix(PREFIX)
        .map(|name| load(root, name).map(Surface::One))
        .transpose()
}

/// A material as a splat layer of `size` texels a side.
pub(crate) fn layer(name: Option<&str>, size: u32, root: &Path) -> Result<Layer, String> {
    let fill = |rgb: [u8; 3]| [rgb[0], rgb[1], rgb[2], 255].repeat((size * size) as usize);
    let flat = |color: [u8; 3]| Layer {
        name: name.unwrap_or("default").into(),
        tile: 1.,
        base: fill(color),
        metal_rough: fill([255, 217, 0]),
        normal: fill([128, 128, 255]),
    };
    let Some(material) = name else {
        return Ok(flat([150, 153, 145]));
    };
    if let Some(saved) = material.strip_prefix(PREFIX) {
        let baked = load(root, saved)?;
        let scaled = |map: &[u8]| {
            let from = baked.size as usize;
            let mut out = Vec::with_capacity((size * size * 4) as usize);
            for y in 0..size as usize {
                for x in 0..size as usize {
                    let i = (y * from / size as usize * from + x * from / size as usize) * 4;
                    out.extend_from_slice(&map[i..i + 4]);
                }
            }
            out
        };
        return Ok(Layer {
            name: material.into(),
            tile: baked.tile,
            base: scaled(&baked.base),
            metal_rough: scaled(&baked.metal_rough),
            normal: scaled(&baked.normal),
        });
    }
    material
        .strip_prefix('#')
        .filter(|hex| hex.len() >= 6 && hex.is_ascii())
        .and_then(|hex| u32::from_str_radix(&hex[..6], 16).ok())
        .map(|v| flat([(v >> 16) as u8, (v >> 8) as u8, v as u8]))
        .ok_or_else(|| format!("painted terrain cannot use `{material}`"))
}

fn splat(
    base: Option<&str>,
    painted: &[TerrainLayer],
    grid: [u32; 2],
    spacing: f32,
    root: &Path,
) -> Result<Splat, String> {
    let names: Vec<Option<&str>> = std::iter::once(base)
        .chain(painted.iter().map(|l| Some(l.material.as_str())))
        .collect();
    // Array textures share one size: the largest material's.
    let mut size = 16;
    for name in names.iter().flatten() {
        if let Some(saved) = name.strip_prefix(PREFIX) {
            size = size.max(load(root, saved)?.size);
        }
    }
    let layers = names
        .into_iter()
        .map(|name| layer(name, size, root))
        .collect::<Result<_, _>>()?;
    let samples = (grid[0] * grid[1]) as usize;
    let mut weights = vec![0; samples * 8];
    for (index, painted) in painted.iter().enumerate() {
        for (sample, &weight) in painted.weights.iter().enumerate() {
            weights[(index / 4) * samples * 4 + sample * 4 + index % 4] = weight;
        }
    }
    Ok(Splat {
        size,
        layers,
        grid,
        spacing,
        weights,
    })
}

/// A mesh's UVs, with a material's own tile size applied where the face
/// does not set one.
pub fn uvs(project: &Project, mesh: &EvaluatedMesh, root: &Path) -> Vec<[f32; 2]> {
    if painted(project, mesh).is_some() {
        // A splat map is read in local meters.
        return mesh.uvs.clone();
    }
    let tile = mesh
        .natural_tile
        .then_some(mesh.material.as_deref())
        .flatten()
        .and_then(|material| material.strip_prefix(PREFIX))
        .and_then(|name| load(root, name).ok())
        .map_or(1., |baked| baked.tile);
    mesh.uvs.iter().map(|uv| uv.map(|v| v / tile)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BrushOperation, Editor, Entity, Face, FaceStyle, Mapping};

    #[test]
    fn a_face_takes_a_library_material_at_its_own_tile_size() {
        let root = std::env::temp_dir().join(format!("mapper-material-{}", std::process::id()));
        let library = root.join(".modeler/materials");
        std::fs::create_dir_all(&library).unwrap();
        std::fs::write(
            library.join("mapper-test-red.json"),
            r##"{"name":"mapper-test-red","tile":2.0,"resolution":16,
                "nodes":[{"type":"output","name":"out","base_color":"#ff0000"}]}"##,
        )
        .unwrap();
        assert!(
            super::library(&root)
                .iter()
                .any(|entry| entry.name == "mapper-test-red" && entry.tile == 2.0)
        );
        let baked = load(&root, "mapper-test-red").unwrap();
        assert_eq!(&baked.base[..4], &[255, 0, 0, 255]);
        assert!(load(&root, "../secret").is_err());

        let mut editor = Editor::new(Project::new("test")).unwrap();
        let entity = Entity::new(
            "wall",
            "wall",
            EntityKind::Brush {
                operation: BrushOperation::Add,
                size: [4., 2., 1.],
                material: None,
                targets: vec![],
                mapping: Mapping::default(),
                faces: [(
                    Face::Front,
                    FaceStyle {
                        material: Some("mat:mapper-test-red".into()),
                        mapping: Mapping::default(),
                    },
                )]
                .into(),
                shape: Default::default(),
            },
        );
        editor.apply(vec![crate::Command::Put { entity }]).unwrap();
        let scene = crate::geometry::evaluate(&editor.project).unwrap();
        let front = scene.meshes.iter().find(|m| m.material.is_some()).unwrap();
        assert_eq!(scene.meshes.len(), 2);
        assert!(front.normals.iter().all(|n| *n == [0., 0., 1.]));
        // A 4 m face holds two repeats of a 2 m tile.
        let u: Vec<f32> = uvs(&editor.project, front, &root)
            .iter()
            .map(|uv| uv[0])
            .collect();
        let span =
            u.iter().copied().fold(f32::MIN, f32::max) - u.iter().copied().fold(f32::MAX, f32::min);
        assert!((span - 2.).abs() < 1e-5, "{span}");
        std::fs::remove_dir_all(root).unwrap();
    }
}
