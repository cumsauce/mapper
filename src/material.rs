//! Modeler's materials, read from its library and baked for Mapper. A brush
//! names one as `mat:<name>`; the graph itself is edited in Modeler.
use modeler_material::{MatDoc, Samples, bake};
use std::{
    collections::{BTreeMap, HashMap},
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
/// then the shared library.
fn folders(root: &Path) -> Vec<PathBuf> {
    if let Some(data) = std::env::var_os("FRIENDSLOP_DATA_DIR").filter(|v| !v.is_empty()) {
        return vec![PathBuf::from(data).join("friendslop/modeler/materials")];
    }
    let mut found: Vec<PathBuf> = root
        .ancestors()
        .map(|dir| dir.join(".modeler/materials"))
        .filter(|dir| dir.is_dir())
        .collect();
    if let Some(home) = std::env::var_os("HOME") {
        let data = if cfg!(target_os = "macos") {
            "Library/Application Support"
        } else {
            ".local/share"
        };
        found.push(
            PathBuf::from(home)
                .join(data)
                .join("friendslop/modeler/materials"),
        );
    }
    found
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

/// The tiling materials a map can use, by name, with their tile size.
pub fn list(root: &Path) -> Vec<(String, f32)> {
    let mut found = BTreeMap::new();
    for folder in folders(root) {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if path.extension().is_some_and(|e| e == "json") && valid_name(name) {
                if let Some(doc) = read(&path) {
                    found.entry(name.to_owned()).or_insert(doc.tile);
                }
            }
        }
    }
    found.into_iter().collect()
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

/// A mesh's UVs, with a material's own tile size applied where the face
/// does not set one.
pub fn uvs(mesh: &crate::geometry::EvaluatedMesh, root: &Path) -> Vec<[f32; 2]> {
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
    use crate::{BrushOperation, Editor, Entity, EntityKind, Face, FaceStyle, Mapping, Project};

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
        assert!(list(&root).contains(&("mapper-test-red".into(), 2.0)));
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
            },
        );
        editor.apply(vec![crate::Command::Put { entity }]).unwrap();
        let scene = crate::geometry::evaluate(&editor.project).unwrap();
        let front = scene.meshes.iter().find(|m| m.material.is_some()).unwrap();
        assert_eq!(scene.meshes.len(), 2);
        assert!(front.normals.iter().all(|n| *n == [0., 0., 1.]));
        // A 4 m face holds two repeats of a 2 m tile.
        let u: Vec<f32> = uvs(front, &root).iter().map(|uv| uv[0]).collect();
        let span =
            u.iter().copied().fold(f32::MIN, f32::max) - u.iter().copied().fold(f32::MAX, f32::min);
        assert!((span - 2.).abs() < 1e-5, "{span}");
        std::fs::remove_dir_all(root).unwrap();
    }
}
