//! Deterministic jackdaw BSN and Modeler-compatible plain map exports.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    path::{Component, Path},
};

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
    let evaluated = crate::geometry::evaluate(project).map_err(|e| e.to_string())?;
    // Blocks, roads and buildings export as what they are made of.
    let authored = project;
    let (lowered, _) = crate::generate::lower(project);
    let project = lowered.as_ref();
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
    if !evaluated.meshes.is_empty() {
        let name = relative(&format!("{stem}.mapper.glb"))?;
        outputs.push((
            name.clone(),
            encode_glb(authored, &evaluated.meshes, &project_root)?,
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
            ..
        } = &entity.kind
        {
            let name = relative(&format!("{stem}.terrain-{i}.heights"))?;
            outputs.push((
                name.clone(),
                encode_heights(*width, *depth, *spacing, heights, &entity.transform)?,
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
    let collision = encode_collision(project, &built_solids(authored, &evaluated.meshes))?;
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

fn encode_glb(
    project: &crate::Project,
    meshes: &[crate::geometry::EvaluatedMesh],
    project_root: &Path,
) -> Result<Vec<u8>, String> {
    use serde_json::json;
    let mut bin = Vec::new();
    let mut views = Vec::new();
    let mut accessors = Vec::new();
    let mut primitives = Vec::new();
    let mut materials = Vec::new();
    let mut images = Vec::new();
    let mut shared = std::collections::HashMap::<Vec<u8>, u64>::new();
    let mut textures = Vec::new();
    let mut known: std::collections::BTreeMap<Option<String>, usize> = Default::default();
    for mesh in &merged(project, meshes) {
        let mut append = |bytes: &[u8], target: u32| -> usize {
            while bin.len() % 4 != 0 {
                bin.push(0);
            }
            let offset = bin.len();
            bin.extend_from_slice(bytes);
            let i = views.len();
            views.push(json!({"buffer": 0, "byteOffset": offset, "byteLength": bytes.len(), "target": target}));
            i
        };
        let floats =
            |values: &[f32]| -> Vec<u8> { values.iter().flat_map(|v| v.to_le_bytes()).collect() };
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
        let pos = append(&floats(welded.positions.as_flattened()), 34962);
        let norm = append(&floats(welded.normals.as_flattened()), 34962);
        let uv = append(&floats(welded.uvs.as_flattened()), 34962);
        let idx = append(
            &welded
                .indices
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect::<Vec<_>>(),
            34963,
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
        let a = accessors.len();
        accessors.push(json!({"bufferView":pos,"componentType":5126,"count":welded.positions.len(),"type":"VEC3","min":min,"max":max}));
        accessors.push(json!({"bufferView":norm,"componentType":5126,"count":welded.normals.len(),"type":"VEC3"}));
        accessors.push(
            json!({"bufferView":uv,"componentType":5126,"count":welded.uvs.len(),"type":"VEC2"}),
        );
        accessors.push(json!({"bufferView":idx,"componentType":5125,"count":mesh.indices.len(),"type":"SCALAR"}));
        let identity = crate::material::identity(project, mesh);
        let material = match known.get(&identity) {
            Some(&index) => index,
            None => {
                let key = mesh.material.as_deref();
                let mut image = |name: &str, bytes: &[u8], mime: &str| {
                    while bin.len() % 4 != 0 {
                        bin.push(0);
                    }
                    let offset = bin.len();
                    bin.extend_from_slice(bytes);
                    let view = views.len();
                    views.push(json!({"buffer":0,"byteOffset":offset,"byteLength":bytes.len()}));
                    let source = images.len();
                    images.push(json!({"name": name,"bufferView":view,"mimeType":mime}));
                    textures.push(json!({"source":source}));
                    json!({"index":textures.len() - 1,"texCoord":0})
                };
                let mut entry = json!({"name":identity.as_deref().map(material_name).unwrap_or("default"),"alphaMode":"OPAQUE"});
                let mut pbr = json!({"baseColorFactor":[1., 1., 1., 1.],"metallicFactor":0.0,"roughnessFactor":0.8});
                let surface = crate::material::surface(project, mesh, project_root)?;
                // Generic viewers see a painted terrain as one baked picture;
                // the splat map itself travels in the material's extras.
                if let Some(crate::material::Surface::Procedural(layered)) = &surface {
                    let slots = layered
                        .slots
                        .iter()
                        .map(|layer| {
                            let mut map = |name: &str, pixels: &[u8]| {
                                // Roads share their materials' images.
                                if let Some(found) = shared.get(pixels) {
                                    return Ok::<_, String>(json!({"index": found}));
                                }
                                let png = scene_raster::encode_png(layered.size, layered.size, pixels)?;
                                let texture = image(name, &png, "image/png");
                                shared.insert(
                                    pixels.to_vec(),
                                    texture["index"].as_u64().unwrap_or(0),
                                );
                                Ok(texture)
                            };
                            Ok(json!({
                                "tile_m": layer.tile,
                                "baseColorTexture": map(&layer.name, &layer.base)?,
                                "normalTexture": map(&layer.name, &layer.normal)?,
                                "metallicRoughnessTexture": map(&layer.name, &layer.metal_rough)?,
                            }))
                        })
                        .collect::<Result<Vec<_>, String>>()?;
                    // Without Mapper's plugin: the first material alone.
                    let mut first = slots[0]["baseColorTexture"].clone();
                    let repeats = 1. / layered.slots[0].tile;
                    first["extensions"] =
                        json!({"KHR_texture_transform": {"scale": [repeats, repeats]}});
                    entry["pbrMetallicRoughness"] =
                        json!({"baseColorTexture": first, "metallicFactor": 0.0});
                    entry["extras"] =
                        json!({"mapper_surface": {"recipe": layered.recipe, "slots": slots}});
                    materials.push(entry);
                    known.insert(identity.clone(), materials.len() - 1);
                    primitives.push(json!({"attributes":{"POSITION":a,"NORMAL":a+1,"TEXCOORD_0":a+2},"indices":a+3,"material":materials.len() - 1,"mode":4}));
                    continue;
                }
                let (baked, splat) = match surface {
                    Some(crate::material::Surface::One(baked)) => (Some(baked), None),
                    Some(crate::material::Surface::Procedural(_)) => unreachable!("handled above"),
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
                            Ok(image("weights", &png, "image/png"))
                        })
                        .collect::<Result<Vec<_>, String>>()?;
                    let mut layers = Vec::new();
                    for layer in &splat.layers {
                        let mut map = |pixels: &[u8]| {
                            scene_raster::encode_png(splat.size, splat.size, pixels)
                                .map(|png| image(&layer.name, &png, "image/png"))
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
                    let png =
                        |pixels: &[u8]| scene_raster::encode_png(baked.size, baked.size, pixels);
                    pbr["metallicFactor"] = json!(1.0);
                    pbr["roughnessFactor"] = json!(1.0);
                    pbr["baseColorTexture"] = image(name, &png(&baked.base)?, "image/png");
                    pbr["metallicRoughnessTexture"] =
                        image(name, &png(&baked.metal_rough)?, "image/png");
                    entry["normalTexture"] = image(name, &png(&baked.normal)?, "image/png");
                    if let Some(emissive) = &baked.emissive {
                        entry["emissiveTexture"] = image(name, &png(emissive)?, "image/png");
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
                        pbr["baseColorTexture"] = image(material, &bytes, mime);
                    }
                }
                entry["pbrMetallicRoughness"] = pbr;
                materials.push(entry);
                known.insert(identity.clone(), materials.len() - 1);
                materials.len() - 1
            }
        };
        primitives.push(json!({"attributes":{"POSITION":a,"NORMAL":a+1,"TEXCOORD_0":a+2},"indices":a+3,"material":material,"mode":4}));
    }
    if primitives.is_empty() {
        return Err("evaluated geometry contains no triangles".into());
    }
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let json = json!({"asset":{"version":"2.0","generator":"Mapper"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],"meshes":[{"primitives":primitives}],"materials":materials,"images":images,"textures":textures,"buffers":[{"byteLength":bin.len()}],"bufferViews":views,"accessors":accessors});
    let mut json = json;
    if json["materials"]
        .as_array()
        .is_some_and(|m| {
            m.iter().any(|m| {
                m["extras"]["mapper_surface"].is_object() || m["extras"]["mapper_road"].is_object()
            })
        })
    {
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
fn read_texture(root: &Path, path: &str) -> Result<(Vec<u8>, &'static str), String> {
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

/// Side of the squares generated geometry is gathered into, so that it can
/// still be culled.
const CELL: f32 = 96.;

/// The meshes to draw: what roads, buildings and ground generated is joined by
/// material and place, and authored meshes stay as they are.
fn merged(
    project: &crate::Project,
    meshes: &[crate::geometry::EvaluatedMesh],
) -> Vec<crate::geometry::EvaluatedMesh> {
    let mut out: Vec<crate::geometry::EvaluatedMesh> = Vec::new();
    let mut known = std::collections::HashMap::new();
    for mesh in meshes.iter().filter(|m| !m.indices.is_empty()) {
        let generated = project
            .entities
            .get(&mesh.entity_id)
            .is_none_or(|e| crate::generate::generated(&e.kind));
        if !generated {
            out.push(mesh.clone());
            continue;
        }
        let p = mesh.positions[0];
        let key = (
            mesh.material.clone(),
            mesh.natural_tile,
            (p[0] / CELL).floor() as i64,
            (p[2] / CELL).floor() as i64,
        );
        let &mut at = known.entry(key).or_insert_with(|| {
            let mut empty = mesh.clone();
            empty.positions.clear();
            empty.normals.clear();
            empty.uvs.clear();
            empty.indices.clear();
            out.push(empty);
            out.len() - 1
        });
        let into = &mut out[at];
        let base = into.positions.len() as u32;
        into.positions.extend(&mesh.positions);
        into.normals.extend(&mesh.normals);
        into.uvs.extend(&mesh.uvs);
        into.indices.extend(mesh.indices.iter().map(|i| i + base));
    }
    out
}

struct Welded {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

/// One vertex for corners that agree in everything.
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
        let key = [p[0], p[1], p[2], n[0], n[1], n[2], t[0], t[1]].map(f32::to_bits);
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
fn encode_heights(
    width: u32,
    depth: u32,
    spacing: f32,
    heights: &[f32],
    t: &crate::Transform,
) -> Result<Vec<u8>, String> {
    if t.rotation.iter().any(|v| v.abs() > 1e-6)
        || t.scale[0] <= 0.
        || (t.scale[0] - t.scale[2]).abs() > 1e-6
    {
        return Err("terrain heights require no rotation and equal positive X/Z scale".into());
    }
    let world: Vec<f32> = heights
        .iter()
        .map(|h| h * t.scale[1] + t.translation[1])
        .collect();
    if world.iter().any(|v| !v.is_finite()) {
        return Err("terrain heights overflow".into());
    }
    let lo = world.iter().copied().fold(f32::INFINITY, f32::min);
    let hi = world
        .iter()
        .copied()
        .fold(f32::NEG_INFINITY, f32::max)
        .max(lo + 1e-3);
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"MHT1");
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&depth.to_le_bytes());
    for f in [
        t.translation[0],
        t.translation[2],
        spacing * t.scale[0],
        lo,
        hi,
    ] {
        bytes.extend_from_slice(&f.to_le_bytes());
    }
    for h in world {
        bytes.extend_from_slice(
            &(((h - lo) / (hi - lo) * 65535.).round().clamp(0., 65535.) as u16).to_le_bytes(),
        );
    }
    bytes.resize(bytes.len() + heights.len(), 0);
    Ok(bytes)
}
/// What the kinds their plugin declares `solid` (roads, buildings and stunt
/// pieces in the built-in `city` plugin) build is solid without authored
/// colliders.
fn built_solids<'a>(
    project: &crate::Project,
    meshes: &'a [crate::geometry::EvaluatedMesh],
) -> Vec<&'a crate::geometry::EvaluatedMesh> {
    meshes
        .iter()
        .filter(|mesh| {
            matches!(
                project.entities.get(&mesh.entity_id).map(|e| &e.kind),
                Some(crate::EntityKind::Custom { kind, .. }) if crate::generate::solid(kind)
            )
        })
        .collect()
}

fn encode_collision(
    project: &crate::Project,
    solids: &[&crate::geometry::EvaluatedMesh],
) -> Result<Option<Vec<u8>>, String> {
    let mut vertices = Vec::<[f32; 3]>::new();
    let mut indices = Vec::<u32>::new();
    for mesh in solids {
        let base = u32::try_from(vertices.len()).map_err(|_| "too many collision vertices")?;
        vertices.extend(&mesh.positions);
        indices.extend(mesh.indices.iter().map(|i| base + i));
    }
    for entity in project.entities.values().filter(|e| !e.hidden) {
        let crate::EntityKind::Collider { shape } = &entity.kind else {
            continue;
        };
        let geometry = crate::geometry::collider_geometry(entity, shape)?;
        let base = u32::try_from(vertices.len()).map_err(|_| "too many collision vertices")?;
        vertices.extend(geometry.vertices);
        for index in geometry.indices {
            indices.push(
                base.checked_add(index)
                    .ok_or("too many collision vertices")?,
            );
        }
    }
    if indices.is_empty() {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"MCL1");
    let vertex_count = u32::try_from(vertices.len()).map_err(|_| "too many collision vertices")?;
    let index_count = u32::try_from(indices.len()).map_err(|_| "too many collision indices")?;
    bytes.extend_from_slice(&vertex_count.to_le_bytes());
    bytes.extend_from_slice(&index_count.to_le_bytes());
    for f in vertices.iter().flatten() {
        bytes.extend_from_slice(&f.to_le_bytes());
    }
    for i in indices {
        bytes.extend_from_slice(&i.to_le_bytes());
    }
    Ok(Some(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mcl1_curved_colliders_use_the_shared_world_geometry() -> Result<(), String> {
        use crate::{ColliderShape, Entity, EntityKind, Project, geometry::collider_geometry};

        let mut project = Project::new("Curved collision");
        let capsule = ColliderShape::Capsule {
            radius: 0.5,
            height: 1.8,
        };
        let mut entity = Entity::new(
            "body",
            "Body",
            EntityKind::Collider {
                shape: capsule.clone(),
            },
        );
        entity.transform.translation = [0., 1., 2.];
        entity.transform.scale = [1., 2., -1.];
        let geometry = collider_geometry(&entity, &capsule)?;
        project.entities.insert(entity.id.clone(), entity);
        let data = encode_collision(&project, &[])?.ok_or("missing collision data")?;
        let mut expected = Vec::new();
        expected.extend_from_slice(b"MCL1");
        expected.extend_from_slice(&(geometry.vertices.len() as u32).to_le_bytes());
        expected.extend_from_slice(&(geometry.indices.len() as u32).to_le_bytes());
        for value in geometry.vertices.iter().flatten() {
            expected.extend_from_slice(&value.to_le_bytes());
        }
        for value in geometry.indices {
            expected.extend_from_slice(&value.to_le_bytes());
        }
        assert_eq!(data, expected);
        Ok(())
    }

    #[test]
    fn project_export_is_parseable_and_deterministic() {
        let tmp = std::env::temp_dir().join(format!("mapper-export-{}", std::process::id()));
        std::fs::create_dir_all(tmp.join("assets")).unwrap();
        std::fs::write(tmp.join("assets/crate.glb"), b"glTF").unwrap();
        let mut p = crate::Project::new("test");
        let a = crate::Entity::new(
            "a",
            "crate 1",
            crate::EntityKind::LinkedProp {
                asset: "assets/crate.glb".into(),
                source: None,
            },
        );
        let mut b = crate::Entity::new(
            "b",
            "spawn",
            crate::EntityKind::Marker {
                category: "spawn".into(),
            },
        );
        b.transform.rotation[1] = std::f32::consts::FRAC_PI_2;
        p.entities.insert(a.id.clone(), a);
        p.entities.insert(b.id.clone(), b);
        let light = crate::Entity::new(
            "c",
            "lamp",
            crate::EntityKind::Light {
                light_type: Default::default(),
                color: [1.0, 0.8, 0.5],
                intensity: 100.0,
                range: 8.0,
            },
        );
        p.entities.insert(light.id.clone(), light);
        for (id, light_type) in [
            ("d", crate::LightType::Spot),
            ("e", crate::LightType::Directional),
            ("f", crate::LightType::Rect),
        ] {
            let light = crate::Entity::new(
                id,
                id,
                crate::EntityKind::Light {
                    light_type,
                    color: [1.0; 3],
                    intensity: 100.0,
                    range: 8.0,
                },
            );
            p.entities.insert(light.id.clone(), light);
        }
        let path = tmp.join("map.bsn");
        export_project(&p, &tmp, &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        jackdaw_bsn::parse_bsn_text(&text).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
        for path in [
            "point_light::PointLight",
            "spot_light::SpotLight",
            "directional_light::DirectionalLight",
            "rect_light::RectLight",
        ] {
            assert!(text.contains(path), "{path}");
        }
        assert!(text.contains("illuminance: 100"));
        let json: Scene =
            serde_json::from_slice(&std::fs::read(tmp.join("map.map.json")).unwrap()).unwrap();
        assert_eq!(json.entities[0].gltf.as_deref(), Some("assets/crate.glb"));
        assert!(
            (json
                .entities
                .iter()
                .find(|e| e.name == "spawn")
                .unwrap()
                .yaw
                - 90.0)
                .abs()
                < 1e-4
        );
        export_project(&p, &tmp, &path).unwrap();
        assert_eq!(text, std::fs::read_to_string(&path).unwrap());
        std::fs::remove_dir_all(tmp).unwrap();
    }
    #[test]
    fn imported_definitions_export_typed_template_components() {
        let tmp =
            std::env::temp_dir().join(format!("mapper-definition-export-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        let defs = crate::definitions::Definitions::from_json(r#"{ "version":1, "templates":[{"id":"patrol_guard","label":"Patrol guard","preview":"npc","components":["GuardSpawn"]}], "components":{"GuardSpawn":{"type":"my_game::GuardSpawn","fields":{"team":{"type":"string","label":"Team","default":"Mill guards"},"alert_radius":{"type":"f32","label":"Alert radius","default":8},"respawns":{"type":"bool","label":"Respawns","default":false}}}} }"#).unwrap();
        let mut project = crate::Project::new("map");
        let mut marker = crate::Entity::new(
            "guard",
            "guard",
            crate::EntityKind::Marker {
                category: "npc".into(),
            },
        );
        marker.components = defs.template_components("patrol_guard").unwrap();
        project.entities.insert(marker.id.clone(), marker);
        project.definitions = Some(defs);
        let path = tmp.join("map.bsn");
        export_project(&project, &tmp, &path).unwrap();
        let bsn = std::fs::read_to_string(&path).unwrap();
        jackdaw_bsn::parse_bsn_text(&bsn).unwrap();
        assert!(bsn.contains("my_game::GuardSpawn"));
        assert!(bsn.contains("alert_radius: 8.0"));
        assert!(bsn.contains("team: \"Mill guards\""));
        assert!(bsn.contains("respawns: false"));
        let map: Scene =
            serde_json::from_slice(&std::fs::read(tmp.join("map.map.json")).unwrap()).unwrap();
        assert_eq!(
            map.entities[0].components["GuardSpawn"]["team"],
            "Mill guards"
        );
        std::fs::remove_dir_all(tmp).unwrap();
    }
    #[test]
    fn rotated_brush_exports_deterministically_as_bsn_and_glb() {
        let tmp =
            std::env::temp_dir().join(format!("mapper-rotated-export-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        let mut project = crate::Project::new("rotated");
        let mut e = crate::Entity::new(
            "box",
            "box",
            crate::EntityKind::Brush {
                operation: crate::BrushOperation::Add,
                size: [2., 2., 2.],
                material: None,
                targets: vec![],
                mapping: Default::default(),
                faces: Default::default(),
                shape: Default::default(),
            },
        );
        e.transform.translation = [4., 0., 0.];
        e.transform.rotation[1] = std::f32::consts::FRAC_PI_4;
        project.entities.insert(e.id.clone(), e);
        let path = tmp.join("rotated.bsn");
        export_project(&project, &tmp, &path).unwrap();
        let bsn = std::fs::read_to_string(&path).unwrap();
        jackdaw_bsn::parse_bsn_text(&bsn).unwrap();
        let glb = std::fs::read(tmp.join("rotated.mapper.glb")).unwrap();
        let n = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let json: Value = serde_json::from_slice(&glb[20..20 + n]).unwrap();
        let max = json["accessors"][0]["max"][0].as_f64().unwrap();
        assert!((max - (4. + 2f64.sqrt())).abs() < 1e-5);
        export_project(&project, &tmp, &path).unwrap();
        assert_eq!(glb, std::fs::read(tmp.join("rotated.mapper.glb")).unwrap());
        assert_eq!(bsn, std::fs::read_to_string(path).unwrap());
        std::fs::remove_dir_all(tmp).unwrap();
    }
    #[test]
    fn geometry_heights_and_collision_are_packaged() {
        let tmp = std::env::temp_dir().join(format!("mapper-package-{}", std::process::id()));
        std::fs::create_dir_all(tmp.join("maps")).unwrap();
        let mut p = crate::Project::new("world");
        let mut terrain = crate::Entity::new(
            "t",
            "terrain",
            crate::EntityKind::Terrain {
                width: 2,
                depth: 2,
                spacing: 2.,
                heights: vec![0., 1., 2., 3.],
                material: Some("#808080".into()),
                layers: Default::default(),
                holes: Vec::new(),
            },
        );
        terrain.transform.translation = [4., 5., 6.];
        p.entities.insert(terrain.id.clone(), terrain);
        let mut patch = crate::Entity::new(
            "p",
            "patch",
            crate::EntityKind::MeshPatch {
                vertices: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
                indices: vec![0, 1, 2],
                uvs: vec![],
                material: None,
                uvs_in_meters: Default::default(),
            },
        );
        patch.transform.translation = [10., 0., 0.];
        p.entities.insert(patch.id.clone(), patch);
        let brush = crate::Entity::new(
            "b",
            "brush",
            crate::EntityKind::Brush {
                operation: crate::BrushOperation::Add,
                size: [2.; 3],
                material: None,
                targets: vec![],
                mapping: Default::default(),
                faces: Default::default(),
                shape: Default::default(),
            },
        );
        p.entities.insert(brush.id.clone(), brush);
        let mut collider = crate::Entity::new(
            "c",
            "wall",
            crate::EntityKind::Collider {
                shape: crate::ColliderShape::Box { size: [2., 2., 2.] },
            },
        );
        collider.transform.translation = [9., 0., 0.];
        p.entities.insert(collider.id.clone(), collider);
        let path = tmp.join("maps/world.bsn");
        export_project(&p, &tmp, &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        jackdaw_bsn::parse_bsn_text(&text).unwrap();
        let map: Scene =
            serde_json::from_slice(&std::fs::read(tmp.join("maps/world.map.json")).unwrap())
                .unwrap();
        assert_eq!(map.collision.as_deref(), Some("maps/world.collision"));
        assert_eq!(map.terrains.len(), 1);
        let height = std::fs::read(tmp.join(&map.terrains[0].heights)).unwrap();
        assert_eq!(&height[..4], b"MHT1");
        let readf = |offset| f32::from_le_bytes(height[offset..offset + 4].try_into().unwrap());
        assert_eq!(
            [readf(12), readf(16), readf(20), readf(24), readf(28)],
            [4., 6., 2., 5., 8.]
        );
        let collision = std::fs::read(tmp.join("maps/world.collision")).unwrap();
        assert_eq!(&collision[..4], b"MCL1");
        assert_eq!(u32::from_le_bytes(collision[4..8].try_into().unwrap()), 8);
        assert!((f32::from_le_bytes(collision[12..16].try_into().unwrap()) - 8.).abs() < 1e-5);
        let glb = std::fs::read(tmp.join("maps/world.mapper.glb")).unwrap();
        assert_eq!(&glb[..4], b"glTF");
        let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let doc: Value = serde_json::from_slice(&glb[20..20 + json_len]).unwrap();
        assert_eq!(doc["meshes"][0]["primitives"].as_array().unwrap().len(), 3);
        assert!(
            doc["accessors"]
                .as_array()
                .unwrap()
                .iter()
                .any(|a| a["min"][0] == 10.)
        );
        assert!(
            doc["materials"]
                .as_array()
                .unwrap()
                .iter()
                .any(|m| m["name"] == "#808080")
        );
        let mesh = crate::Entity::new(
            "bad",
            "mesh collider",
            crate::EntityKind::Collider {
                shape: crate::ColliderShape::Mesh,
            },
        );
        p.entities.insert(mesh.id.clone(), mesh);
        assert!(
            export_project(&p, &tmp, &path)
                .unwrap_err()
                .contains("no geometry owner")
        );
        std::fs::remove_dir_all(tmp).unwrap();
    }
    #[test]
    fn image_material_is_embedded_in_exported_glb() {
        let root = std::env::temp_dir().join(format!("mapper-image-{}", std::process::id()));
        std::fs::create_dir_all(root.join("textures")).unwrap();
        let png: &[u8] = &[
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1,
            8, 2, 0, 0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 223,
            192, 0, 0, 4, 1, 1, 128, 197, 42, 24, 93, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
        ];
        std::fs::write(root.join("textures/tile.png"), png).unwrap();
        let mut project = crate::Project::new("image");
        let patch = crate::Entity::new(
            "patch",
            "patch",
            crate::EntityKind::MeshPatch {
                vertices: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
                indices: vec![0, 1, 2],
                uvs: vec![[0., 0.], [1., 0.], [0., 1.]],
                material: Some("textures/tile.png".into()),
                uvs_in_meters: Default::default(),
            },
        );
        project.entities.insert(patch.id.clone(), patch);
        export_project(&project, &root, &root.join("image.bsn")).unwrap();
        let bytes = std::fs::read(root.join("image.mapper.glb")).unwrap();
        let json_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let json: Value = serde_json::from_slice(&bytes[20..20 + json_len]).unwrap();
        assert_eq!(json["images"][0]["mimeType"], "image/png");
        assert_eq!(
            json["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["index"],
            0
        );
        assert_eq!(json["textures"][0]["source"], 0);
        let view = json["images"][0]["bufferView"].as_u64().unwrap() as usize;
        let offset = json["bufferViews"][view]["byteOffset"].as_u64().unwrap() as usize;
        let size = json["bufferViews"][view]["byteLength"].as_u64().unwrap() as usize;
        let bin_start = 20 + json_len + 8;
        assert_eq!(&bytes[bin_start + offset..bin_start + offset + size], png);
        assert!(
            read_texture(&root, "../escape.png")
                .unwrap_err()
                .contains("project-relative")
        );
        assert!(read_texture(&root, "textures/missing.png").is_err());
        assert!(
            read_texture(&root, "textures/tile.gif")
                .unwrap_err()
                .contains("PNG or JPEG")
        );
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn cross_project_packages_glb_and_rejects_conflicts() {
        let tmp = std::env::temp_dir().join(format!("mapper-cross-{}", std::process::id()));
        let source = tmp.join("author");
        let assets = tmp.join("game/assets");
        std::fs::create_dir_all(source.join("models")).unwrap();
        std::fs::create_dir_all(&assets).unwrap();
        let mesh = crate::geometry::EvaluatedMesh {
            entity_id: "a".into(),
            positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            normals: vec![[0., 0., 1.]; 3],
            uvs: vec![[0., 0.]; 3],
            indices: vec![0, 1, 2],
            material: None,
            natural_tile: false,
        };
        let bytes = encode_glb(&crate::Project::new("t"), &[mesh], &source).unwrap();
        std::fs::write(source.join("models/prop.glb"), &bytes).unwrap();
        let mut project = crate::Project::new("cross");
        let prop = crate::Entity::new(
            "a",
            "prop",
            crate::EntityKind::LinkedProp {
                asset: "models/prop.glb".into(),
                source: None,
            },
        );
        project.entities.insert(prop.id.clone(), prop);
        let output = assets.join("maps/nested/map.bsn");
        export_project(&project, &source, &output).unwrap();
        let map: Scene = serde_json::from_slice(
            &std::fs::read(assets.join("maps/nested/map.map.json")).unwrap(),
        )
        .unwrap();
        let link = map.entities[0].gltf.as_deref().unwrap();
        assert_eq!(link, "_mapper/linked/models/prop.glb");
        assert_eq!(std::fs::read(assets.join(link)).unwrap(), bytes);
        jackdaw_bsn::parse_bsn_text(&std::fs::read_to_string(&output).unwrap()).unwrap();
        std::fs::write(assets.join(link), b"other content").unwrap();
        assert!(
            export_project(&project, &source, &output)
                .unwrap_err()
                .contains("different data")
        );
        assert_eq!(std::fs::read(assets.join(link)).unwrap(), b"other content");
        let prop = project.entities.get_mut("a").unwrap();
        prop.kind = crate::EntityKind::LinkedProp {
            asset: "models/prop.gltf".into(),
            source: None,
        };
        std::fs::write(source.join("models/prop.gltf"), b"{}").unwrap();
        assert!(
            export_project(&project, &source, &output)
                .unwrap_err()
                .contains("self-contained .glb")
        );
        std::fs::remove_dir_all(tmp).unwrap();
    }
    #[test]
    fn fails_for_missing_assets_and_unsupported_geometry() {
        let mut p = crate::Project::new("test");
        let a = crate::Entity::new(
            "a",
            "crate",
            crate::EntityKind::LinkedProp {
                asset: "missing.glb".into(),
                source: None,
            },
        );
        p.entities.insert(a.id.clone(), a);
        assert!(
            export_project(&p, Path::new("/tmp"), Path::new("/tmp/map.bsn"))
                .unwrap_err()
                .contains("missing asset")
        );
    }
}
