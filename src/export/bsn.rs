//! The BSN text of an exported scene: its entities, their components and
//! transforms, written the same way every time.
use super::*;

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
pub(super) fn valid_path(s: &str) -> bool {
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

pub(super) fn render_with_generated(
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
        if let Some(g) = &e.gltf
            && !generated.contains(g)
        {
            check_asset(asset_root, g)?;
        }
    }
    for t in &scene.terrains {
        if !generated.contains(&t.heights) {
            check_asset(asset_root, &t.heights)?;
        }
    }
    if let Some(c) = &scene.collision
        && !generated.contains(c)
    {
        check_asset(asset_root, c)?;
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
        // A patch: what it leaves out keeps Bevy's default.
        let r = e.rotation;
        out.push_str("    bevy_transform::components::transform::Transform {\n");
        writeln!(out, "        translation: {},", vec3(e.translation)).unwrap();
        if r != [0., 0., 0., 1.] {
            writeln!(
                out,
                "        rotation: glam::Quat {{ x: {}, y: {}, z: {}, w: {} }},",
                float(r[0]),
                float(r[1]),
                float(r[2]),
                float(r[3])
            )
            .unwrap();
        }
        if e.scale != [1.; 3] {
            writeln!(out, "        scale: {},", vec3(e.scale)).unwrap();
        }
        out.push_str("    }\n");
        if let Some(g) = &e.gltf {
            // A glTF scene is spawned as Bevy spawns any: its meshes and
            // materials are one asset each, however many entities draw them.
            let label = format!("{g}#Scene{}", e.gltf_scene.unwrap_or(0));
            writeln!(
                out,
                "    bevy_world_serialization::components::WorldAssetRoot({})",
                quote(&label)
            )
            .unwrap();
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
