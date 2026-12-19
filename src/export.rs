//! Deterministic jackdaw BSN and Modeler-compatible plain map exports.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    path::{Component, Path},
};

mod bsn;
mod collision;
mod compact;
mod draws;
mod files;
mod glb;
mod heights;
mod instancing;
mod ktx2;
mod levels;
pub mod probes;
mod uv_map;
pub(crate) use bsn::value;
pub use bsn::{export_scene, render};
use bsn::{render_with_generated, valid_path};
use collision::{built_solids, encode_collision, linked_solids};
pub use draws::{Draw, Draws, Range, draws, draws_of};
use files::{absolute_clean, check_asset, reject_symlinks, validate_self_contained_glb};
#[cfg(test)]
use glb::encode_glb;
use heights::encode_heights;
pub(crate) use levels::coarse;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Vocabulary {
    #[serde(default)]
    pub header: Vec<String>,
    #[serde(default)]
    pub components: BTreeMap<String, ComponentDef>,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ComponentDef {
    #[serde(default, rename = "type")]
    pub type_path: String,
    #[serde(default)]
    pub fields: BTreeMap<String, String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entity {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light: Option<Light>,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    pub translation: [f32; 3],
    /// Quaternion [x,y,z,w].
    pub rotation: [f32; 4],
    pub yaw: f32,
    pub scale: [f32; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[f32; 3]>,
    /// Path relative to the asset root, using forward slashes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gltf: Option<String>,
    /// Which of the glTF's scenes it draws; the default one when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gltf_scene: Option<usize>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub components: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    /// `dynamic` on a loose prop: the game simulates it, and the collision
    /// file leaves it out.
    #[serde(default, skip_serializing_if = "crate::Body::is_static")]
    pub body: crate::Body,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Light {
    #[serde(default, skip_serializing_if = "crate::LightType::is_point")]
    pub light_type: crate::LightType,
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Scene {
    pub scene: String,
    pub entities: Vec<Entity>,
    #[serde(default)]
    pub terrains: Vec<Terrain>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collision: Option<String>,
    /// Clear color and atmosphere for the game to apply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub world: Option<crate::World>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Terrain {
    pub name: String,
    pub heights: String,
}

/// All generated output is prepared in memory before any destination is written.
struct PreparedProject {
    output_path: std::path::PathBuf,
    asset_root: std::path::PathBuf,
    dir: std::path::PathBuf,
    stem: String,
    outputs: Vec<(String, Vec<u8>)>,
    bsn: String,
    json: String,
    has_collision: bool,
}

/// Test the real BSN export preparation without writing or deleting any files.
/// The output path controls same-project versus cross-project asset checks.
pub fn validate_project_export(
    project: &crate::Project,
    project_dir: &Path,
    path: &Path,
) -> Result<(), String> {
    prepare_project(project, project_dir, path, Options::default()).map(drop)
}

/// How an export is written.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// The glb's geometry compressed (`EXT_meshopt_compression`, see
    /// `export/compact.rs`); otherwise plain glTF.
    pub compact: bool,
    /// Baked textures as KTX2 files shared between the maps of an asset
    /// root (see `export/ktx2.rs`); otherwise PNGs inside the glb.
    pub ktx2: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            compact: true,
            ktx2: true,
        }
    }
}

/// Export the currently supported project entities. Refuse unsupported kinds
/// rather than silently producing an incomplete level.
pub fn export_project(
    project: &crate::Project,
    project_dir: &Path,
    path: &Path,
) -> Result<(), String> {
    export_project_with(project, project_dir, path, Options::default())
}

/// [`export_project`] written as `options` say.
pub fn export_project_with(
    project: &crate::Project,
    project_dir: &Path,
    path: &Path,
    options: Options,
) -> Result<(), String> {
    write_project(prepare_project(project, project_dir, path, options)?)
}

fn prepare_project(
    project: &crate::Project,
    project_dir: &Path,
    path: &Path,
    options: Options,
) -> Result<PreparedProject, String> {
    project.validate().map_err(|e| e.to_string())?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("invalid scene filename")?;
    if path.extension().and_then(|s| s.to_str()) != Some("bsn") {
        return Err("scene output must have a .bsn extension".into());
    }
    let project_root =
        std::fs::canonicalize(project_dir).map_err(|e| format!("project directory: {e}"))?;
    let output_path = absolute_clean(path)?;
    let dir = output_path.parent().ok_or("invalid output path")?;
    let asset_root = dir
        .ancestors()
        .find(|p| p.file_name().is_some_and(|n| n == "assets"))
        .map(Path::to_path_buf)
        .unwrap_or_else(|| project_root.clone());
    let relative_dir = dir
        .strip_prefix(&asset_root)
        .map_err(|_| "output must be inside an assets directory or the project directory")?;
    reject_symlinks(&asset_root, relative_dir)?;
    let same_root = std::fs::canonicalize(&asset_root).is_ok_and(|root| root == project_root);
    let relative = |name: &str| -> Result<String, String> {
        let p = relative_dir.join(name);
        let s = p
            .to_str()
            .ok_or("export path is not UTF-8")?
            .replace('\\', "/");
        if !valid_path(&s) {
            return Err(format!("invalid export path `{s}`"));
        }
        Ok(s)
    };
    // Blocks, roads and buildings export as what they are made of.
    let authored = project;
    let (lowered, _) = crate::generate::lower(project);
    let project = lowered.as_ref();
    let evaluated = instancing::drawn(authored, project, true)?;
    let mut outputs: Vec<(String, Vec<u8>)> = Vec::new();
    let mut scene = Scene {
        world: Some(project.world.clone()),
        scene: stem.to_owned(),
        ..Scene::default()
    };
    for source in project.entities.values().filter(|entity| !entity.hidden) {
        let (gltf, kind, light) = match &source.kind {
            crate::EntityKind::LinkedProp { asset, .. } => {
                let original = asset
                    .to_str()
                    .ok_or("asset path is not UTF-8")?
                    .replace('\\', "/");
                if !valid_path(&original) {
                    return Err(format!("invalid linked asset path `{original}`"));
                }
                let source_path = project_root.join(asset);
                let resolved = std::fs::canonicalize(&source_path)
                    .map_err(|e| format!("missing asset `{}`: {e}", source_path.display()))?;
                if !resolved.starts_with(&project_root) || !resolved.is_file() {
                    return Err(format!("asset `{original}` escapes the project directory"));
                }
                let link = if same_root {
                    original
                } else {
                    if asset
                        .extension()
                        .and_then(|s| s.to_str())
                        .is_none_or(|s| !s.eq_ignore_ascii_case("glb"))
                    {
                        return Err(format!(
                            "cross-project linked asset `{original}` must be a self-contained .glb"
                        ));
                    }
                    let bytes = std::fs::read(&resolved).map_err(|e| e.to_string())?;
                    validate_self_contained_glb(&bytes, &original)?;
                    let destination = format!("_mapper/linked/{original}");
                    reject_symlinks(&asset_root, Path::new(&destination))?;
                    let output_path = asset_root.join(&destination);
                    match std::fs::read(&output_path) {
                        Ok(existing) if existing != bytes => {
                            return Err(format!(
                                "linked asset destination `{}` already contains different data",
                                output_path.display()
                            ));
                        }
                        Ok(_) => {}
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                        Err(e) => return Err(format!("{}: {e}", output_path.display())),
                    }
                    if let Some((_, old)) = outputs.iter().find(|(name, _)| name == &destination) {
                        if old != &bytes {
                            return Err(format!("conflicting linked asset `{destination}`"));
                        }
                    } else {
                        outputs.push((destination.clone(), bytes));
                    }
                    destination
                };
                (Some(link), None, None)
            }
            crate::EntityKind::Marker { category } => (None, Some(category.clone()), None),
            crate::EntityKind::Light {
                light_type,
                color,
                intensity,
                range,
            } => (
                None,
                None,
                Some(Light {
                    light_type: *light_type,
                    color: *color,
                    intensity: *intensity,
                    range: *range,
                }),
            ),
            crate::EntityKind::Instance { .. }
            | crate::EntityKind::Custom { .. }
            | crate::EntityKind::PluginRun { .. } => continue,
            crate::EntityKind::Brush { .. }
            | crate::EntityKind::MeshPatch { .. }
            | crate::EntityKind::Terrain { .. }
            | crate::EntityKind::Collider { .. } => {
                if !source.components.is_empty() {
                    return Err(format!(
                        "entity `{}`: components on packaged geometry or colliders are not yet supported",
                        source.name
                    ));
                }
                continue;
            }
        };
        let [x, y, z] = source.transform.rotation.map(|v| v * 0.5);
        let (sx, cx) = x.sin_cos();
        let (sy, cy) = y.sin_cos();
        let (sz, cz) = z.sin_cos();
        // XYZ Euler rotation, matching the preview's convention.
        let rotation = [
            sx * cy * cz + cx * sy * sz,
            cx * sy * cz - sx * cy * sz,
            cx * cy * sz + sx * sy * cz,
            cx * cy * cz - sx * sy * sz,
        ];
        let [qx, qy, qz, qw] = rotation;
        let yaw = (2.0 * (qx * qz + qw * qy))
            .atan2(1.0 - 2.0 * (qx * qx + qy * qy))
            .to_degrees();
        scene.entities.push(Entity {
            light,
            name: source.name.clone(),
            kind,
            translation: source.transform.translation,
            rotation,
            yaw,
            scale: source.transform.scale,
            size: None,
            gltf,
            gltf_scene: None,
            components: source.components.clone().into_iter().collect(),
            variant: None,
            body: match &source.kind {
                crate::EntityKind::LinkedProp { body, .. } => *body,
                _ => crate::Body::Static,
            },
        });
    }
    if !evaluated.all.is_empty() {
        let name = relative(&format!("{stem}.mapper.glb"))?;
        let mut shared = options
            .ktx2
            .then(|| ktx2::Shared::new(asset_root.clone(), relative_dir));
        if shared.is_some() {
            reject_symlinks(&asset_root, Path::new(ktx2::FOLDER))?;
        }
        let (glb, placed) = glb::encode_glb_with(
            authored,
            evaluated.meshes(),
            &evaluated.copies,
            &project_root,
            options.compact,
            shared.as_mut(),
        )?;
        outputs.extend(shared.map(|s| s.files).unwrap_or_default());
        outputs.push((name.clone(), glb));
        // Each part and each copy is an entity of the scene, placed where it
        // is and drawing its glTF scene.
        let taken: BTreeSet<String> = scene.entities.iter().map(|e| e.name.clone()).collect();
        for part in placed {
            let mut label = format!("{stem}:{}", part.name);
            while taken.contains(&label) {
                label.push('_');
            }
            let [qx, qy, qz, qw] = part.rotation;
            scene.entities.push(Entity {
                name: label,
                kind: None,
                light: None,
                translation: part.translation,
                rotation: part.rotation,
                yaw: (2.0 * (qx * qz + qw * qy))
                    .atan2(1.0 - 2.0 * (qx * qx + qy * qy))
                    .to_degrees(),
                scale: [1.; 3],
                size: None,
                gltf: Some(name.clone()),
                gltf_scene: Some(part.scene),
                components: Map::new(),
                variant: None,
                body: crate::Body::Static,
            });
        }
    }
    for (i, entity) in project.entities.values().filter(|e| !e.hidden).enumerate() {
        if let crate::EntityKind::Terrain { .. } = &entity.kind {
            let field = crate::heightfield::Field::of(&entity.kind)
                .ok_or("terrain dimensions must match heights")?;
            // The drawn surface on one grid, as fine as its finest tiles.
            let (width, depth, spacing, heights, holes) = field.resampled();
            let name = relative(&format!("{stem}.terrain-{i}.heights"))?;
            outputs.push((
                name.clone(),
                encode_heights(width, depth, spacing, &heights, &holes, &entity.transform)?,
            ));
            scene.terrains.push(Terrain {
                name: entity.name.clone(),
                heights: name,
            });
        }
    }
    // Files plugins' generators ask for, such as lanes for traffic.
    let data = crate::generate::lower_data(authored);
    for export in crate::generate::exports() {
        let filled = export
            .data
            .first()
            .and_then(|key| data.get(key))
            .and_then(|v| v.as_array())
            .is_some_and(|v| !v.is_empty());
        if !filled {
            continue;
        }
        let body: serde_json::Map<String, serde_json::Value> = export
            .data
            .iter()
            .map(|key| {
                let value = data.get(key).cloned();
                (key.clone(), value.unwrap_or_else(|| serde_json::json!([])))
            })
            .collect();
        outputs.push((
            relative(&format!("{stem}.{}", export.file))?,
            serde_json::to_vec(&body).map_err(|e| e.to_string())?,
        ));
    }
    let exported = |kind: &str| {
        let name = relative(&format!("{stem}.{kind}.json")).ok()?;
        outputs
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, bytes)| bytes.as_slice())
    };
    if let Some(bytes) = probes::placement(exported("lanes"), exported("walks")) {
        outputs.push((relative(&format!("{stem}.probes.json"))?, bytes));
    }
    let collision = encode_collision(
        project,
        &built_solids(authored, &evaluated.all),
        &linked_solids(authored, project, &project_root),
        options.compact,
    )?;
    let has_collision = collision.is_some();
    if let Some(bytes) = collision {
        let name = relative(&format!("{stem}.collision"))?;
        outputs.push((name.clone(), bytes));
        scene.collision = Some(name);
    }
    // A project's imported definitions are authoritative. Legacy projects may
    // still use Modeler's components.json when no definitions were imported.
    let vocabulary = if let Some(definitions) = &project.definitions {
        definitions.vocabulary()?
    } else {
        let vocabulary_path = project_dir.join(".modeler/components.json");
        match std::fs::read(&vocabulary_path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|e| format!("{}: {e}", vocabulary_path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vocabulary::default(),
            Err(e) => return Err(format!("{}: {e}", vocabulary_path.display())),
        }
    };
    let generated = outputs.iter().map(|(name, _)| name.clone()).collect();
    let (bsn, json) = render_with_generated(&scene, &vocabulary, &asset_root, &generated)?;
    Ok(PreparedProject {
        dir: dir.to_owned(),
        stem: stem.to_owned(),
        output_path,
        asset_root,
        outputs,
        bsn,
        json,
        has_collision,
    })
}

fn write_project(plan: PreparedProject) -> Result<(), String> {
    let PreparedProject {
        output_path,
        asset_root,
        dir,
        stem,
        outputs,
        bsn,
        json,
        has_collision,
    } = plan;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for (name, bytes) in outputs {
        let destination = asset_root.join(name);
        let parent = destination.parent().ok_or("invalid export path")?;
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        std::fs::write(destination, bytes).map_err(|e| e.to_string())?;
    }
    std::fs::write(output_path.with_file_name(format!("{stem}.map.json")), json)
        .map_err(|e| e.to_string())?;
    std::fs::write(&output_path, bsn).map_err(|e| e.to_string())?;
    if !has_collision {
        let stale = dir.join(format!("{stem}.collision"));
        match std::fs::remove_file(stale) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(())
}

#[cfg(test)]
mod budget_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod plugin_lod_tests;

#[cfg(test)]
mod piece_tests;
