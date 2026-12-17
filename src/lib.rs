//! Authoritative, renderer-independent Mapper project and editing model.
// `!(x > 0.)` rejects NaN as well, on purpose.
#![allow(clippy::neg_cmp_op_on_partial_ord)]
pub mod api;
pub mod collab;
pub mod definitions;
pub mod diagnostics;
pub mod export;
pub mod filter;
pub mod generate;
pub mod geom;
pub mod geometry;
pub mod heightfield;
pub mod instance;
pub mod material;
pub mod parallel;
pub mod patch;
pub mod plugin;
pub mod procedural;
pub mod script;
pub mod shaping;
pub mod testing;
pub mod texture;
pub mod workspace;

use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
mod editor;
mod world;
pub use editor::*;
pub use world::*;

pub const FORMAT_VERSION: u32 = 1;
pub type EntityId = String;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Transform {
    pub translation: [f32; 3],
    pub rotation: [f32; 3],
    pub scale: [f32; 3],
}
impl Default for Transform {
    fn default() -> Self {
        Self {
            translation: [0.; 3],
            rotation: [0.; 3],
            scale: [1.; 3],
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EntityKind {
    /// What a plugin run made and with which settings. Written by the `plugin`
    /// op; it has no geometry. Deleting it detaches the run.
    PluginRun {
        plugin: String,
        tool: String,
        args: serde_json::Value,
        seed: u64,
        /// Each object made, with a fingerprint that shows later hand edits.
        made: BTreeMap<EntityId, String>,
    },
    Brush {
        operation: BrushOperation,
        size: [f32; 3],
        material: Option<String>,
        /// Additive brush IDs that a subtract brush cuts. Empty cuts all of them.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        targets: Vec<EntityId>,
        /// How the material is laid over every face.
        #[serde(default, skip_serializing_if = "Mapping::is_default")]
        mapping: Mapping,
        /// Faces that differ from the brush's own material and mapping.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        faces: BTreeMap<Face, FaceStyle>,
        /// The solid fitted into `size`.
        #[serde(default, skip_serializing_if = "BrushShape::is_box")]
        shape: BrushShape,
    },
    MeshPatch {
        vertices: Vec<[f32; 3]>,
        indices: Vec<u32>,
        #[serde(default)]
        uvs: Vec<[f32; 2]>,
        material: Option<String>,
        /// The UVs count meters, so a Modeler material keeps its own tile
        /// size. Otherwise they count texture repeats.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        uvs_in_meters: bool,
        /// The level of detail it is drawn at, when the kind that generated
        /// it declares a far level.
        #[serde(default, skip_serializing_if = "Detail::is_all")]
        detail: Detail,
    },
    Terrain {
        width: u32,
        depth: u32,
        spacing: f32,
        heights: Vec<f32>,
        material: Option<String>,
        /// Materials painted over `material`, bottom first.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        layers: Vec<TerrainLayer>,
        /// Cells left open, counted row by row, where tunnels come through.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        holes: Vec<u32>,
        /// Finer tiles over the base grid where edits asked for more detail
        /// (see [`heightfield`]).
        #[serde(default, skip_serializing_if = "heightfield::Tiles::is_empty")]
        tiles: heightfield::Tiles,
    },
    LinkedProp {
        asset: PathBuf,
        #[serde(default)]
        source: Option<PathBuf>,
        /// Whether a game holds it in place or simulates it.
        #[serde(default, skip_serializing_if = "Body::is_static")]
        body: Body,
    },
    Light {
        #[serde(default, skip_serializing_if = "LightType::is_point")]
        light_type: LightType,
        color: [f32; 3],
        intensity: f32,
        range: f32,
    },
    Collider {
        shape: ColliderShape,
    },
    Marker {
        category: String,
    },
    /// A live copy of the entities in the group `prefab`, moved by this
    /// entity's transform about `pivot`. Editing the group changes every copy.
    Instance {
        prefab: String,
        /// The group's origin; its bottom center when absent.
        #[serde(default)]
        pivot: Option<[f32; 3]>,
    },
    /// An entity of a kind a plugin defines. Stored as `{"type": kind, ...data}`;
    /// see `docs/generators.md`. Never produced by the derived serde impls.
    #[serde(skip)]
    Custom {
        kind: String,
        data: serde_json::Map<String, serde_json::Value>,
    },
}

/// Reads an entity's `kind`: the core kinds as usual, any other `type` as a
/// plugin-defined [`EntityKind::Custom`], with the defaults its plugin
/// declares filled in.
fn read_kind<'de, D: serde::Deserializer<'de>>(de: D) -> Result<EntityKind, D::Error> {
    use serde::de::Error;
    let mut value = serde_json::Value::deserialize(de)?;
    let tag = value
        .get("type")
        .and_then(|t| t.as_str())
        .map(str::to_owned);
    match serde_json::from_value::<EntityKind>(value.clone()) {
        Ok(kind) => Ok(kind),
        Err(error) => match (tag, value.as_object_mut()) {
            (Some(kind), Some(data)) if error.to_string().starts_with("unknown variant") => {
                data.remove("type");
                let mut data = std::mem::take(data);
                generate::normalize(&kind, &mut data);
                Ok(EntityKind::Custom { kind, data })
            }
            _ => Err(D::Error::custom(error)),
        },
    }
}

impl EntityKind {
    /// A kind from its JSON (`{"type": ..., ...}`), as entities are read: a
    /// plugin-defined kind becomes [`EntityKind::Custom`] with its defaults.
    pub fn from_value(value: serde_json::Value) -> Result<Self, serde_json::Error> {
        read_kind(value)
    }
}

fn write_kind<S: serde::Serializer>(kind: &EntityKind, ser: S) -> Result<S::Ok, S::Error> {
    match kind {
        EntityKind::Custom { kind, data } => {
            let mut map = serde_json::Map::new();
            map.insert("type".into(), kind.clone().into());
            map.extend(data.iter().map(|(k, v)| (k.clone(), v.clone())));
            serde_json::Value::Object(map).serialize(ser)
        }
        other => other.serialize(ser),
    }
}
/// The solid a brush fills its `size` with. Cylinders and cones stand along
/// local Y. A wedge and stairs are low at the front (+Z) and full height at
/// the back (-Z).
/// Which level of detail a mesh patch belongs to. Export draws `near`
/// patches close up and `far` ones from the distance the generating kind's
/// `far.from_m` gives, and simplifies the rest for its far level; `far`
/// patches never collide, and only export draws them.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Detail {
    /// At every distance.
    #[default]
    All,
    /// Only close up.
    Near,
    /// Only in the distance.
    Far,
}

impl Detail {
    pub fn is_all(&self) -> bool {
        *self == Detail::All
    }
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BrushShape {
    #[default]
    Box,
    Wedge,
    Cylinder {
        sides: u32,
    },
    Cone {
        sides: u32,
    },
    Sphere {
        segments: u32,
    },
    Stairs {
        steps: u32,
    },
    /// A half ring spanning X, open at the bottom, extruded along Z.
    Arch {
        segments: u32,
        /// Ring thickness as a percentage of the half width and height.
        thickness: u32,
    },
}
impl BrushShape {
    pub fn is_box(&self) -> bool {
        *self == Self::Box
    }
    fn is_valid(&self) -> bool {
        match *self {
            Self::Box | Self::Wedge => true,
            Self::Cylinder { sides } | Self::Cone { sides } => (3..=64).contains(&sides),
            Self::Sphere { segments } => (4..=64).contains(&segments),
            Self::Stairs { steps } => (1..=64).contains(&steps),
            Self::Arch {
                segments,
                thickness,
            } => (2..=64).contains(&segments) && (1..=99).contains(&thickness),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TerrainLayer {
    /// "#RRGGBB" or "mat:name".
    pub material: String,
    /// Coverage at each height sample, 0 to 255.
    pub weights: Vec<u8>,
}
/// Most painted layers one terrain holds.
pub const MAX_LAYERS: usize = 8;
/// A box brush face, named in the brush's own axes: top is +Y, front is +Z
/// and right is +X.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Face {
    Top,
    Bottom,
    Front,
    Back,
    Left,
    Right,
}
/// Texture placement on a brush face.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Mapping {
    /// Meters one repeat of the texture covers. Absent uses the material's own
    /// tile size, or 1 m for image files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile: Option<f32>,
    /// Shift along the face, in meters.
    #[serde(default)]
    pub offset: [f32; 2],
    /// Turn on the face, in degrees.
    #[serde(default)]
    pub rotation: f32,
}
impl Mapping {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
    fn is_valid(&self) -> bool {
        self.tile.is_none_or(|tile| tile.is_finite() && tile > 0.)
            && self.offset.iter().all(|v| v.is_finite())
            && self.rotation.is_finite()
    }
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FaceStyle {
    /// "#RRGGBB", a project-relative image, or "mat:name" for a Modeler material.
    #[serde(default)]
    pub material: Option<String>,
    #[serde(default)]
    pub mapping: Mapping,
}
/// Which Bevy light a `light` entity becomes. Spot, directional and rect
/// lights shine along the entity's local -Z axis. `intensity` is lumens,
/// except for directional lights (lux). Directional lights ignore `range`.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum LightType {
    #[default]
    Point,
    Spot,
    Directional,
    Rect,
}
impl LightType {
    pub fn is_point(&self) -> bool {
        *self == Self::Point
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BrushOperation {
    Add,
    Subtract,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ColliderShape {
    Box { size: [f32; 3] },
    Sphere { radius: f32 },
    Capsule { radius: f32, height: f32 },
    Mesh,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Entity {
    pub id: EntityId,
    pub name: String,
    pub revision: u64,
    pub transform: Transform,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub components: BTreeMap<String, serde_json::Value>,
    #[serde(deserialize_with = "read_kind", serialize_with = "write_kind")]
    pub kind: EntityKind,
}
impl Entity {
    pub fn new(id: impl Into<String>, name: impl Into<String>, kind: EntityKind) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            revision: 0,
            transform: Transform::default(),
            hidden: false,
            group: None,
            components: BTreeMap::new(),
            kind,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub version: u32,
    pub name: String,
    pub revision: u64,
    pub entities: BTreeMap<EntityId, Entity>,
    #[serde(default)]
    pub definitions: Option<definitions::Definitions>,
    #[serde(default)]
    pub world: World,
    /// The schema each plugin's data was in when the map was last saved, by
    /// plugin ID. A plugin it lacks (every one, in older maps) is at 1. See
    /// `plugin::migrate`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub schemas: BTreeMap<String, u32>,
}
impl Project {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            version: FORMAT_VERSION,
            name: name.into(),
            revision: 0,
            entities: BTreeMap::new(),
            definitions: None,
            world: World::default(),
            schemas: BTreeMap::new(),
        }
    }
    pub fn validate(&self) -> Result<(), Error> {
        self.world.validate()?;
        if self.version != FORMAT_VERSION {
            return Err(Error::Invalid(format!(
                "unsupported project version {}",
                self.version
            )));
        }
        if let Some(definitions) = &self.definitions {
            definitions.validate().map_err(Error::Invalid)?;
            for entity in self.entities.values() {
                definitions
                    .validate_components(&entity.components)
                    .map_err(Error::Invalid)?;
            }
        }
        for (id, entity) in &self.entities {
            if id.is_empty() || id != &entity.id {
                return Err(Error::Invalid(
                    "entity key and nonempty id must match".into(),
                ));
            }
            validate_entity(entity)?;
        }
        Ok(())
    }
    pub fn load(path: impl AsRef<Path>) -> Result<Self, Error> {
        let project: Self = serde_json::from_slice(&fs::read(path)?)?;
        project.validate()?;
        Ok(project)
    }
    /// Save alongside the destination and rename only after the complete file is synced.
    pub fn save_atomic(&self, path: impl AsRef<Path>) -> Result<(), Error> {
        self.validate()?;
        let path = path.as_ref();
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let filename = path
            .file_name()
            .ok_or_else(|| Error::Invalid("project path has no filename".into()))?;
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let mut temp_name = filename.to_os_string();
        temp_name.push(format!(
            ".tmp-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let temp = parent.join(temp_name);
        let result = (|| -> Result<(), Error> {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)?;
            serde_json::to_writer_pretty(&mut file, self)?;
            file.write_all(b"\n")?;
            file.sync_all()?;
            fs::rename(&temp, path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result
    }
}
/// How a game's physics treats a placed model.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Body {
    /// Part of the map: it never moves, and its shape is in the collision file.
    #[default]
    Static,
    /// A loose prop, a traffic cone: left out of the collision file for the
    /// game to simulate.
    Dynamic,
}
impl Body {
    pub fn is_static(&self) -> bool {
        *self == Body::Static
    }
}
#[allow(clippy::collapsible_if)]
fn validate_entity(e: &Entity) -> Result<(), Error> {
    if let EntityKind::LinkedProp { asset, source, .. } = &e.kind {
        if std::iter::once(asset).chain(source.iter()).any(|path| {
            path.as_os_str().is_empty()
                || path
                    .components()
                    .any(|c| !matches!(c, Component::Normal(_)))
        }) {
            return Err(Error::Invalid(
                "asset path must be project-relative without traversal".into(),
            ));
        }
    }
    if let Some(problem) = kind_problem(e) {
        return Err(Error::Invalid(format!("{}: {problem}", e.id)));
    }
    if let EntityKind::Terrain {
        width,
        depth,
        layers,
        ..
    } = &e.kind
    {
        let samples = u64::from(*width) * u64::from(*depth);
        if layers.len() > MAX_LAYERS
            || layers.iter().any(|layer| {
                layer.weights.len() as u64 != samples
                    || !(layer.material.starts_with('#') || layer.material.starts_with("mat:"))
            })
        {
            return Err(Error::Invalid(
                "terrain layers (at most 8) need a #RRGGBB or mat: material and one weight per height".into(),
            ));
        }
    }
    if let EntityKind::Brush { shape, .. } = &e.kind {
        if !shape.is_valid() {
            return Err(Error::Invalid(
                "cylinder and cone sides are 3 to 64, sphere segments 4 to 64, stair steps 1 to 64, arch segments 2 to 64 and thickness 1 to 99"
                    .into(),
            ));
        }
    }
    if let EntityKind::Brush { mapping, faces, .. } = &e.kind {
        if !mapping.is_valid() || faces.values().any(|face| !face.mapping.is_valid()) {
            return Err(Error::Invalid(
                "texture mapping needs a positive tile size and finite values".into(),
            ));
        }
    }
    if let EntityKind::Brush {
        operation: BrushOperation::Add,
        targets,
        ..
    } = &e.kind
    {
        if !targets.is_empty() {
            return Err(Error::Invalid(
                "only subtract brushes can have targets".into(),
            ));
        }
    }
    if let EntityKind::MeshPatch {
        vertices,
        indices,
        uvs,
        ..
    } = &e.kind
    {
        if indices.len() % 3 != 0
            || indices.iter().any(|i| *i as usize >= vertices.len())
            || (!uvs.is_empty() && uvs.len() != vertices.len())
        {
            return Err(Error::Invalid(
                "mesh patch indices must form valid triangles".into(),
            ));
        }
    }
    if let EntityKind::Terrain {
        width,
        depth,
        heights,
        ..
    } = &e.kind
    {
        if (*width as usize).checked_mul(*depth as usize) != Some(heights.len()) {
            return Err(Error::Invalid(
                "terrain dimensions must match heights".into(),
            ));
        }
        if let EntityKind::Terrain { spacing, tiles, .. } = &e.kind {
            tiles.validate(*spacing).map_err(Error::Invalid)?;
        }
    }
    Ok(())
}
/// An instance's own checks, and a plugin-defined kind's: its declared
/// schema and validator (see `docs/generators.md`).
fn kind_problem(e: &Entity) -> Option<String> {
    match &e.kind {
        EntityKind::Instance { prefab, pivot } => {
            let finite = |v: &[f32]| v.iter().all(|v| v.is_finite());
            let [x, y, z] = e.transform.scale;
            (prefab.is_empty() || x <= 0. || x != y || x != z || !pivot.iter().all(|p| finite(p)))
                .then(|| "an instance needs a prefab group name and an even, positive scale".into())
        }
        EntityKind::Custom { kind, data } => generate::check(kind, data).err(),
        _ => None,
    }
}
#[derive(Debug)]
pub enum Error {
    Invalid(String),
    Conflict(EntityId),
    Missing(EntityId),
    Io(io::Error),
    Json(serde_json::Error),
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(s) => write!(f, "{s}"),
            Self::Conflict(id) => write!(f, "entity {id} changed since suggestion"),
            Self::Missing(id) => write!(f, "entity {id} does not exist"),
            Self::Io(e) => e.fmt(f),
            Self::Json(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for Error {}
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}
#[cfg(test)]
mod tests;
