//! Deterministic jackdaw BSN and Modeler-compatible plain map exports.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    path::{Component, Path},
};

mod collision;
mod glb;
mod heights;
mod instancing;
mod levels;
use collision::{built_solids, encode_collision};
use glb::encode_glb;
use heights::encode_heights;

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
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub components: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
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

fn float(x: f32) -> String {
    let s = format!("{}", if x == 0.0 { 0.0 } else { x });
    if s.contains(['.', 'e', 'E']) {
        s
    } else {
        format!("{s}.0")
    }
}
fn vec3(v: [f32; 3]) -> String {
    format!(
        "glam::Vec3 {{ x: {}, y: {}, z: {} }}",
        float(v[0]),
        float(v[1]),
        float(v[2])
    )
}
fn node_id(scene: &str, name: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in scene.bytes().chain(*b"/").chain(name.bytes()) {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h >> 1
}
fn ident(s: &str) -> bool {
    s.chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}
fn quote(s: &str) -> String {
    serde_json::to_string(s).expect("strings serialize")
}
fn entity_name(s: &str) -> String {
    if ident(s) {
        format!("#{s}")
    } else {
        format!("#{}", quote(s))
    }
}
fn valid_path(s: &str) -> bool {
    !s.is_empty()
        && !s.contains('\\')
        && Path::new(s)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}
pub(crate) fn value(t: &str, v: &Value) -> Result<String, String> {
    let number = || {
        v.as_f64()
            .filter(|x| x.is_finite() && (*x as f32).is_finite())
            .ok_or_else(|| format!("expected finite {t}, got {v}"))
    };
    let strings = || {
        v.as_array()
            .and_then(|a| a.iter().map(Value::as_str).collect::<Option<Vec<_>>>())
            .ok_or_else(|| format!("expected {t}, got {v}"))
    };
    Ok(match t {
        "string" | "ref" => quote(v.as_str().ok_or_else(|| format!("expected {t}, got {v}"))?),
        "strings" | "refs" => format!(
            "[{}]",
            strings()?
                .iter()
                .map(|s| quote(s))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        "f32" => float(number()? as f32),
        "i32" | "u32" => {
            let x = number()?;
            let (lo, hi) = if t == "i32" {
                (i32::MIN as f64, i32::MAX as f64)
            } else {
                (0.0, u32::MAX as f64)
            };
            if x.fract() != 0.0 || x < lo || x > hi {
                return Err(format!("expected {t}, got {v}"));
            }
            format!("{}", x as i64)
        }
        "bool" => v
            .as_bool()
            .ok_or_else(|| format!("expected bool, got {v}"))?
            .to_string(),
        "vec2" | "vec3" => {
            let n = if t == "vec2" { 2 } else { 3 };
            let a = v
                .as_array()
                .filter(|a| a.len() == n)
                .ok_or_else(|| format!("expected {t}, got {v}"))?;
            let nums = a
                .iter()
                .map(|x| {
                    x.as_f64()
                        .filter(|x| x.is_finite() && (*x as f32).is_finite())
                        .map(|x| float(x as f32))
                        .ok_or_else(|| format!("expected {t}, got {v}"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            if n == 2 {
                format!("glam::Vec2 {{ x: {}, y: {} }}", nums[0], nums[1])
            } else {
                format!(
                    "glam::Vec3 {{ x: {}, y: {}, z: {} }}",
                    nums[0], nums[1], nums[2]
                )
            }
        }
        _ => return Err(format!("unknown component field type `{t}`")),
    })
}

/// Validate all references and build both outputs before touching disk.
pub fn render(
    scene: &Scene,
    vocab: &Vocabulary,
    asset_root: &Path,
) -> Result<(String, String), String> {
    render_with_generated(scene, vocab, asset_root, &BTreeSet::new())
}

fn render_with_generated(
    scene: &Scene,
    vocab: &Vocabulary,
    asset_root: &Path,
    generated: &BTreeSet<String>,
) -> Result<(String, String), String> {
    if scene.scene.is_empty() {
        return Err("scene name is empty".into());
    }
    let mut entities = scene.entities.iter().collect::<Vec<_>>();
    entities.sort_by(|a, b| a.name.cmp(&b.name));
    let mut names = BTreeSet::new();
    for e in &entities {
        if e.name.is_empty() || !names.insert(e.name.as_str()) {
            return Err(format!("empty or duplicate entity name `{}`", e.name));
        }
        if e.translation
            .iter()
            .chain(e.rotation.iter())
            .chain(e.scale.iter())
            .chain(std::iter::once(&e.yaw))
            .any(|x| !x.is_finite())
            || e.size.is_some_and(|s| s.iter().any(|x| !x.is_finite()))
        {
            return Err(format!("entity `{}` has a non-finite transform", e.name));
        }
        let norm: f32 = e.rotation.iter().map(|x| x * x).sum();
        if (norm - 1.0).abs() > 1e-3 {
            return Err(format!(
                "entity `{}` rotation must be a normalized quaternion",
                e.name
            ));
        }
        if let Some(g) = &e.gltf {
            if !generated.contains(g) {
                check_asset(asset_root, g)?;
            }
        }
    }
    for t in &scene.terrains {
        if !generated.contains(&t.heights) {
            check_asset(asset_root, &t.heights)?;
        }
    }
    if let Some(c) = &scene.collision {
        if !generated.contains(c) {
            check_asset(asset_root, c)?;
        }
    }
    let mut out = String::from("// jackdaw 0.20.2 | bevy 0.20\n");
    for h in &vocab.header {
        for line in h.lines() {
            if line.trim_start().starts_with("//") {
                writeln!(out, "{line}").unwrap();
            } else {
                writeln!(out, "// {line}").unwrap();
            }
        }
    }
    out.push_str("// Written by Mapper.\nbevy_ecs::hierarchy::Children [\n");
    for (i, e) in entities.iter().enumerate() {
        if i > 0 {
            out.push_str("    --\n");
        }
        writeln!(
            out,
            "    {}\n    jackdaw_scene_types::node_id::SceneNodeId({})",
            entity_name(&e.name),
            node_id(&scene.scene, &e.name)
        )
        .unwrap();
        let r = e.rotation;
        writeln!(out, "    bevy_transform::components::transform::Transform {{\n        translation: {},\n        rotation: glam::Quat {{ x: {}, y: {}, z: {}, w: {} }},\n        scale: {},\n    }}", vec3(e.translation), float(r[0]), float(r[1]), float(r[2]), float(r[3]), vec3(e.scale)).unwrap();
        if let Some(g) = &e.gltf {
            writeln!(out, "    jackdaw_scene_types::types::GltfSource {{\n        path: {},\n        scene_index: 0,\n    }}", quote(g)).unwrap();
        }
        if let Some(l) = &e.light {
            if l.color
                .iter()
                .chain([&l.intensity, &l.range])
                .any(|v| !v.is_finite() || *v < 0.0)
            {
                return Err(format!("entity `{}` has invalid light values", e.name));
            }
            let (path, power, range) = match l.light_type {
                crate::LightType::Point => ("point_light::PointLight", "intensity", true),
                crate::LightType::Spot => ("spot_light::SpotLight", "intensity", true),
                crate::LightType::Directional => {
                    ("directional_light::DirectionalLight", "illuminance", false)
                }
                crate::LightType::Rect => ("rect_light::RectLight", "intensity", true),
            };
            writeln!(out, "    bevy_light::{path} {{\n        color: bevy_color::color::Color::Srgba(bevy_color::srgba::Srgba {{ red: {}, green: {}, blue: {}, alpha: 1.0 }}),\n        {power}: {},", float(l.color[0]), float(l.color[1]), float(l.color[2]), float(l.intensity)).unwrap();
            if range {
                writeln!(out, "        range: {},", float(l.range)).unwrap();
            }
            out.push_str("    }\n");
        }
        if let Some(v) = &e.variant {
            writeln!(
                out,
                "    modeler_bevy::ModelerVariant {{ name: {} }}",
                quote(v)
            )
            .unwrap();
        }
        for (name, raw) in &e.components {
            let def = vocab
                .components
                .get(name)
                .ok_or_else(|| format!("entity `{}`: unknown component `{name}`", e.name))?;
            if def.type_path.split("::").count() < 2 || !def.type_path.split("::").all(ident) {
                return Err(format!(
                    "component `{name}` requires a valid Rust type path"
                ));
            }
            let empty = Map::new();
            let fields = match raw {
                Value::Object(m) => m,
                Value::Null | Value::Bool(true) => &empty,
                _ => return Err(format!("component `{name}` must be an object")),
            };
            if fields.is_empty() {
                writeln!(out, "    {}", def.type_path).unwrap();
                continue;
            }
            writeln!(out, "    {} {{", def.type_path).unwrap();
            for (field, val) in fields {
                if !ident(field) {
                    return Err(format!("invalid component field `{field}`"));
                }
                let ty = def
                    .fields
                    .get(field)
                    .ok_or_else(|| format!("component `{name}` has no field `{field}`"))?;
                let rendered =
                    value(ty, val).map_err(|err| format!("{}.{name}.{field}: {err}", e.name))?;
                let refs: Vec<&str> = match ty.as_str() {
                    "ref" => val.as_str().into_iter().collect(),
                    "refs" => val
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .collect(),
                    _ => Vec::new(),
                };
                for r in refs {
                    if !names.contains(r) {
                        return Err(format!(
                            "{}.{name}.{field} references missing entity `{r}`",
                            e.name
                        ));
                    }
                }
                writeln!(out, "        {field}: {rendered},").unwrap();
            }
            out.push_str("    }\n");
        }
    }
    out.push_str("]\n");
    let mut data = scene.clone();
    data.entities.sort_by(|a, b| a.name.cmp(&b.name));
    let json = serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?;
    Ok((out, json))
}
fn check_asset(root: &Path, rel: &str) -> Result<(), String> {
    if !valid_path(rel) {
        return Err(format!(
            "asset path `{rel}` must be relative to the asset root"
        ));
    }
    if !root.join(rel).is_file() {
        return Err(format!("missing asset `{}`", root.join(rel).display()));
    }
    Ok(())
}

/// Write the BSN and its `<stem>.map.json` sidecar.
pub fn export_scene(
    scene: &Scene,
    vocab: &Vocabulary,
    asset_root: &Path,
    path: &Path,
) -> Result<(), String> {
    if path.extension().and_then(|s| s.to_str()) != Some("bsn") {
        return Err("scene output must have a .bsn extension".into());
    }
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("invalid scene filename")?;
    if scene.scene != stem {
        return Err(format!(
            "scene name `{}` must match output stem `{stem}`",
            scene.scene
        ));
    }
    let (bsn, json) = render(scene, vocab, asset_root)?;
    let dir = path.parent().ok_or("invalid scene directory")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(path.with_file_name(format!("{stem}.map.json")), json)
        .map_err(|e| e.to_string())?;
    std::fs::write(path, bsn).map_err(|e| e.to_string())?;
    Ok(())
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
    prepare_project(project, project_dir, path).map(drop)
}

/// Export the currently supported project entities. Refuse unsupported kinds
/// rather than silently producing an incomplete level.
pub fn export_project(
    project: &crate::Project,
    project_dir: &Path,
    path: &Path,
) -> Result<(), String> {
    write_project(prepare_project(project, project_dir, path)?)
}

fn prepare_project(
    project: &crate::Project,
    project_dir: &Path,
    path: &Path,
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
    let evaluated = instancing::drawn(authored, project)?;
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
            components: source.components.clone().into_iter().collect(),
            variant: None,
        });
    }
    if !evaluated.all.is_empty() {
        let name = relative(&format!("{stem}.mapper.glb"))?;
        outputs.push((
            name.clone(),
            encode_glb(
                authored,
                evaluated.meshes(),
                &evaluated.copies,
                &project_root,
            )?,
        ));
        scene.entities.push(Entity {
            name: format!("{stem}_ground"),
            kind: None,
            light: None,
            translation: [0.; 3],
            rotation: [0., 0., 0., 1.],
            yaw: 0.,
            scale: [1.; 3],
            size: None,
            gltf: Some(name),
            components: Map::new(),
            variant: None,
        });
    }
    for (i, entity) in project.entities.values().filter(|e| !e.hidden).enumerate() {
        if let crate::EntityKind::Terrain {
            width,
            depth,
            spacing,
            heights,
            holes,
            ..
        } = &entity.kind
        {
            let name = relative(&format!("{stem}.terrain-{i}.heights"))?;
            outputs.push((
                name.clone(),
                encode_heights(*width, *depth, *spacing, heights, holes, &entity.transform)?,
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
    let collision = encode_collision(project, &built_solids(authored, &evaluated.all))?;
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

fn absolute_clean(path: &Path) -> Result<std::path::PathBuf, String> {
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| e.to_string())?
            .join(path)
    };
    let mut result = std::path::PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !result.pop() {
                    return Err("invalid output path".into());
                }
            }
            c => result.push(c.as_os_str()),
        }
    }
    let mut existing = result.as_path();
    let mut suffix = Vec::new();
    while !existing.exists() {
        suffix.push(
            existing
                .file_name()
                .ok_or("invalid output path")?
                .to_os_string(),
        );
        existing = existing.parent().ok_or("invalid output path")?;
    }
    let mut resolved = std::fs::canonicalize(existing).map_err(|e| e.to_string())?;
    for part in suffix.iter().rev() {
        resolved.push(part);
    }
    Ok(resolved)
}

// Never follow existing symlinks in the destination package.
fn reject_symlinks(root: &Path, relative: &Path) -> Result<(), String> {
    let mut current = root.to_path_buf();
    for part in std::iter::once(None).chain(relative.components().map(Some)) {
        if let Some(part) = part {
            current.push(part.as_os_str());
        }
        match std::fs::symlink_metadata(&current) {
            Ok(m) if m.file_type().is_symlink() => {
                return Err(format!(
                    "destination contains symlink `{}`",
                    current.display()
                ));
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", current.display())),
        }
    }
    Ok(())
}
fn validate_self_contained_glb(bytes: &[u8], name: &str) -> Result<(), String> {
    let invalid = || format!("linked asset `{name}` must be a valid self-contained GLB 2.0");
    if bytes.len() < 20
        || &bytes[0..4] != b"glTF"
        || u32::from_le_bytes(bytes[4..8].try_into().map_err(|_| invalid())?) != 2
        || u32::from_le_bytes(bytes[8..12].try_into().map_err(|_| invalid())?) as usize
            != bytes.len()
        || &bytes[16..20] != b"JSON"
    {
        return Err(invalid());
    }
    let length = u32::from_le_bytes(bytes[12..16].try_into().map_err(|_| invalid())?) as usize;
    let end = 20usize
        .checked_add(length)
        .filter(|end| *end <= bytes.len())
        .ok_or_else(invalid)?;
    let data: Value = serde_json::from_slice(&bytes[20..end]).map_err(|_| invalid())?;
    for section in ["buffers", "images"] {
        for item in data
            .get(section)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(uri) = item.get("uri") {
                if !uri.as_str().is_some_and(|s| s.starts_with("data:")) {
                    return Err(format!(
                        "linked GLB `{name}` has external {section} URI; embed it first"
                    ));
                }
            }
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
