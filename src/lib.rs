//! Authoritative, renderer-independent Mapper project and editing model.
pub mod city;
pub mod collab;
pub mod definitions;
pub mod diagnostics;
pub mod export;
pub mod geometry;
pub mod material;
pub mod shaping;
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
    },
    LinkedProp {
        asset: PathBuf,
        #[serde(default)]
        source: Option<PathBuf>,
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
    /// A jump, loop, corkscrew or half-pipe, solid in a game.
    Stunt {
        piece: city::Stunt,
    },
    /// A live copy of the entities in the group `prefab`, moved by this
    /// entity's transform about `pivot`. Editing the group changes every copy.
    Instance {
        prefab: String,
        /// The group's origin; its bottom center when absent.
        #[serde(default)]
        pivot: Option<[f32; 3]>,
    },
    /// Where roads end and meet, at the entity's position.
    RoadNode {
        /// Curb radius here, in place of the roads' own.
        #[serde(default)]
        corner_radius: Option<f32>,
        #[serde(default)]
        control: city::Control,
        /// Radius of a roundabout's central island. Default 8.
        #[serde(default)]
        island_radius: Option<f32>,
    },
    /// A road between two road_node entities. Its transform is unused.
    Road {
        from: EntityId,
        to: EntityId,
        /// World points of intersection of the straights, in order. The axis
        /// rounds each and takes its height.
        #[serde(default)]
        via: Vec<[f32; 3]>,
        profile: city::RoadProfile,
        /// Curve radius wanted at each point.
        radius: f32,
        /// Length of the clothoid easing into and out of each curve.
        #[serde(default)]
        spiral: f32,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        furniture: Vec<city::Furniture>,
        /// Makes this a one-way ramp from `from` into the side of another
        /// road; `to` then names that road.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        merge: Option<city::Merge>,
    },
    /// A building standing on its footprint of local `[x, z]` corners.
    Building {
        footprint: Vec<[f32; 2]>,
        #[serde(default)]
        facade: city::Facade,
    },
}
/// The solid a brush fills its `size` with. Cylinders and cones stand along
/// local Y. A wedge and stairs are low at the front (+Z) and full height at
/// the back (-Z).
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
/// Map-wide settings. Colors are sRGB in 0..=1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct World {
    /// Viewport and game background.
    pub clear_color: [f32; 3],
    /// Absent until one is added.
    pub atmosphere: Option<Atmosphere>,
}
impl Default for World {
    fn default() -> Self {
        Self {
            // Modeler's viewport gray, #22242a.
            clear_color: [34. / 255., 36. / 255., 42. / 255.],
            atmosphere: None,
        }
    }
}
/// Bevy's atmosphere. The sun is a directional light in the map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Atmosphere {
    /// Which planet's air scatters the light.
    pub planet: Planet,
    /// Planet radius.
    pub radius_km: f32,
    /// Height of the air above the planet surface.
    pub height_km: f32,
    pub ground_albedo: [f32; 3],
    /// Brightness of the light the sky casts on the map.
    pub sky_light: f32,
    pub rendering: SkyRendering,
    /// Distance over which aerial haze is computed.
    pub haze_km: f32,
    pub sky_samples: u32,
    /// What the air is made of. Absent: the planet preset's own.
    pub air: Option<Air>,
    /// Where the sun stands. Setting it aims the map's sun light.
    pub sun: Option<SunPath>,
}
/// Air that works for any body. Thickness is optical depth straight up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Air {
    /// Light the gas scatters, strongest channel at full.
    pub gas_color: [f32; 3],
    pub gas_thickness: f32,
    pub gas_scale_height_km: f32,
    /// Share of the light dust and haze scatter rather than absorb.
    pub dust_color: [f32; 3],
    pub dust_thickness: f32,
    pub dust_scale_height_km: f32,
    /// Dust's forward scattering, -1 to 1.
    pub dust_forward: f32,
    /// Light an upper layer absorbs, as ozone does.
    pub absorber_color: [f32; 3],
    pub absorber_thickness: f32,
}
impl Air {
    /// Values close to the planet preset, as a starting point for editing.
    /// Earth's reproduce it; the others approximate it.
    pub fn preset(planet: Planet) -> Self {
        let air = |gas_color,
                   gas_thickness,
                   gas_scale_height_km,
                   dust: ([f32; 3], f32, f32, f32),
                   absorber_color,
                   absorber_thickness| Self {
            gas_color,
            gas_thickness,
            gas_scale_height_km,
            dust_color: dust.0,
            dust_thickness: dust.1,
            dust_scale_height_km: dust.2,
            dust_forward: dust.3,
            absorber_color,
            absorber_thickness,
        };
        let blue = [0.45, 0.67, 1.];
        let ozone = [0.62, 1., 0.24];
        match planet {
            Planet::Earth | Planet::Custom => {
                air(blue, 0.44, 13.3, ([0.955; 3], 0.009, 2., 0.8), ozone, 0.028)
            }
            Planet::HazyEarth => air(blue, 0.44, 13.3, ([0.955; 3], 0.071, 2., 0.8), ozone, 0.028),
            Planet::Mars => air(
                [0.8, 0.86, 1.],
                0.004,
                11.,
                ([0.99, 0.93, 0.85], 0.5, 11., 0.7),
                ozone,
                0.,
            ),
            Planet::Venus => air(
                blue,
                0.53,
                15.9,
                ([0.99, 0.91, 0.69], 0.55, 15.9, 0.7),
                ozone,
                0.,
            ),
            Planet::Titan => air(
                blue,
                1.65,
                50.,
                ([0.97, 0.84, 0.58], 0.45, 50., 0.7),
                ozone,
                0.,
            ),
        }
    }
}
/// The sun's place in the sky, in angles so any body reads the same. North
/// is -Z and east is +X until `north_deg` turns them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct SunPath {
    /// The body's turn from local noon, -180 to 180.
    pub rotation_deg: f32,
    /// Position in the orbit from the spring equinox, 0 to 360.
    pub orbit_deg: f32,
    pub latitude_deg: f32,
    /// 0 to 180; past 90 the body spins backwards.
    pub axial_tilt_deg: f32,
    /// Turns north clockwise as seen from above.
    pub north_deg: f32,
    /// Apparent diameter of the sun.
    pub size_deg: f32,
    pub illuminance_lx: f32,
}
impl Default for SunPath {
    fn default() -> Self {
        Self::preset(Planet::Earth)
    }
}
impl SunPath {
    pub fn preset(planet: Planet) -> Self {
        let (axial_tilt_deg, size_deg) = match planet {
            Planet::Earth | Planet::HazyEarth | Planet::Custom => (23.4, 0.533),
            Planet::Mars => (25.2, 0.35),
            Planet::Venus => (177.4, 0.74),
            Planet::Titan => (26.7, 0.056),
        };
        Self {
            rotation_deg: -30.,
            orbit_deg: 90.,
            latitude_deg: 45.,
            axial_tilt_deg,
            north_deg: 0.,
            size_deg,
            // Bevy's raw sunlight, which its atmosphere expects.
            illuminance_lx: 130_000.,
        }
    }
    /// Unit vector from the ground to the sun, in map axes.
    pub fn direction(&self) -> [f32; 3] {
        let declination =
            (self.axial_tilt_deg.to_radians().sin() * self.orbit_deg.to_radians().sin()).asin();
        let (sin_d, cos_d) = declination.sin_cos();
        let (sin_lat, cos_lat) = self.latitude_deg.to_radians().sin_cos();
        let (sin_h, cos_h) = self.rotation_deg.to_radians().sin_cos();
        let east = -cos_d * sin_h;
        let north = cos_lat * sin_d - sin_lat * cos_d * cos_h;
        let up = sin_lat * sin_d + cos_lat * cos_d * cos_h;
        let (sin_n, cos_n) = self.north_deg.to_radians().sin_cos();
        [
            east * cos_n + north * sin_n,
            up,
            east * sin_n - north * cos_n,
        ]
    }
    /// Degrees above the horizon; negative once the sun has set.
    pub fn elevation_deg(&self) -> f32 {
        self.direction()[1].clamp(-1., 1.).asin().to_degrees()
    }
    /// XYZ Euler rotation that points a directional light's -Z away from the sun.
    pub fn light_rotation(&self) -> [f32; 3] {
        let [x, y, z] = self.direction().map(|v| -v);
        [y.atan2(-z), (-x).clamp(-1., 1.).asin(), 0.]
    }
    /// Aim the map's sun: the directional light named "Sun", else the first.
    pub fn aim(&self, entities: &mut BTreeMap<EntityId, Entity>) {
        let id = Self::target(entities);
        if let Some(entity) = id.and_then(|id| entities.get_mut(&id)) {
            entity.transform.rotation = self.light_rotation();
            if let EntityKind::Light { intensity, .. } = &mut entity.kind {
                *intensity = self.illuminance_lx;
            }
            entity.revision += 1;
        }
    }

    /// The light a sun path drives: the directional light named "Sun", else the first.
    pub fn target(entities: &BTreeMap<EntityId, Entity>) -> Option<EntityId> {
        let directional = |entity: &Entity| {
            matches!(
                entity.kind,
                EntityKind::Light {
                    light_type: LightType::Directional,
                    ..
                }
            )
        };
        entities
            .values()
            .find(|e| directional(e) && e.name == "Sun")
            .or_else(|| entities.values().find(|e| directional(e)))
            .map(|e| e.id.clone())
    }
}
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Planet {
    #[default]
    Earth,
    HazyEarth,
    Mars,
    Venus,
    Titan,
    /// Starts as Earth, for air of your own.
    Custom,
}
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SkyRendering {
    #[default]
    Lookup,
    Raymarched,
}
impl Atmosphere {
    /// The starting values for a planet. Earth and Mars match Bevy's presets.
    pub fn preset(planet: Planet) -> Self {
        let (radius_km, height_km, albedo) = match planet {
            Planet::Earth | Planet::HazyEarth | Planet::Custom => (6360., 100., 0.3),
            Planet::Mars => (3389.5, 120., 0.1),
            Planet::Venus => (6051.8, 100., 0.15),
            Planet::Titan => (2574.7, 300., 0.2),
        };
        Self {
            planet,
            radius_km,
            height_km,
            ground_albedo: [albedo; 3],
            sky_light: 1.,
            rendering: SkyRendering::Lookup,
            haze_km: 32.,
            sky_samples: 16,
            air: (planet == Planet::Custom).then(|| Air::preset(planet)),
            sun: None,
        }
    }
}
impl Default for Atmosphere {
    fn default() -> Self {
        Self::preset(Planet::Earth)
    }
}
impl World {
    pub fn validate(&self) -> Result<(), Error> {
        let unit = |color: &[f32; 3]| color.iter().all(|v| (0. ..=1.).contains(v));
        if !unit(&self.clear_color) {
            return Err(Error::Invalid("world colors must be in 0..=1".into()));
        }
        let Some(air) = &self.atmosphere else {
            return Ok(());
        };
        let positive = [air.radius_km, air.height_km, air.haze_km];
        if !unit(&air.ground_albedo)
            || positive.iter().any(|v| !v.is_finite() || *v <= 0.)
            || !air.sky_light.is_finite()
            || air.sky_light < 0.
            || !(1..=256).contains(&air.sky_samples)
        {
            return Err(Error::Invalid(
                "atmosphere colors must be in 0..=1, distances positive, sky_light non-negative and sky_samples 1 to 256".into(),
            ));
        }
        if let Some(a) = &air.air {
            let depths = [a.gas_thickness, a.dust_thickness, a.absorber_thickness];
            let heights = [a.gas_scale_height_km, a.dust_scale_height_km];
            if ![a.gas_color, a.dust_color, a.absorber_color]
                .iter()
                .all(unit)
                || depths.iter().any(|v| !v.is_finite() || *v < 0.)
                || heights.iter().any(|v| !v.is_finite() || *v <= 0.)
                || !(-0.99..=0.99).contains(&a.dust_forward)
            {
                return Err(Error::Invalid(
                    "air colors must be in 0..=1, thickness non-negative, scale heights positive and dust_forward within -0.99..=0.99".into(),
                ));
            }
        }
        if let Some(sun) = &air.sun
            && (!sun.direction().iter().all(|v| v.is_finite())
                || !(-90. ..=90.).contains(&sun.latitude_deg)
                || !(0. ..=180.).contains(&sun.axial_tilt_deg)
                || !(0. ..=180.).contains(&sun.size_deg)
                || !sun.illuminance_lx.is_finite()
                || sun.illuminance_lx < 0.)
        {
            return Err(Error::Invalid(
                "sun latitude must be -90..=90, axial tilt 0..=180, size 0..=180 and illuminance non-negative".into(),
            ));
        }
        Ok(())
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
#[allow(clippy::collapsible_if)]
fn validate_entity(e: &Entity) -> Result<(), Error> {
    if let EntityKind::LinkedProp { asset, source } = &e.kind {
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
    if let Some(problem) = city_problem(e) {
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
    }
    Ok(())
}
fn city_problem(e: &Entity) -> Option<&'static str> {
    let finite = |v: &[f32]| v.iter().all(|v| v.is_finite());
    let ok = match &e.kind {
        EntityKind::Instance { prefab, pivot } => {
            let [x, y, z] = e.transform.scale;
            return (prefab.is_empty()
                || x <= 0.
                || x != y
                || x != z
                || !pivot.iter().all(|p| finite(p)))
            .then_some("an instance needs a prefab group name and an even, positive scale");
        }
        EntityKind::Stunt { piece } => piece.is_valid(),
        EntityKind::RoadNode {
            corner_radius,
            island_radius,
            ..
        } => {
            finite(&e.transform.translation)
                && island_radius.is_none_or(|r| (2. ..=100.).contains(&r))
                && corner_radius.is_none_or(|r| (0. ..=50.).contains(&r))
        }
        EntityKind::Road {
            via,
            profile,
            radius,
            spiral,
            furniture,
            merge,
            ..
        } => {
            merge.as_ref().is_none_or(|m| {
                finite(&m.at)
                    && m.leaves.is_none_or(|p| finite(&p))
                    && (0. ..=1000.).contains(&m.lane)
                    && (1. ..=500.).contains(&m.taper)
            }) && via.len() <= 200
                && via.iter().all(|p| finite(p))
                && profile.is_valid()
                && (0.5..=10_000.).contains(radius)
                && (0. ..=500.).contains(spiral)
                && furniture.iter().all(|f| {
                    f.spacing >= 0.5
                        && finite(&[f.spacing, f.offset, f.yaw])
                        && (f.prefab.is_some() != f.asset.is_some())
                })
        }
        EntityKind::Building { footprint, facade } => {
            (3..=200).contains(&footprint.len())
                && footprint.iter().all(|p| finite(p))
                && facade.is_valid()
        }
        _ => true,
    };
    (!ok).then_some("road or building values are out of range; see describe_op")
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Command {
    Put { entity: Entity },
    Delete { id: EntityId },
}
impl Command {
    fn id(&self) -> &str {
        match self {
            Self::Put { entity } => &entity.id,
            Self::Delete { id } => id,
        }
    }
}
#[derive(Debug, Clone)]
pub struct Suggestion {
    commands: Vec<Command>,
    expected: BTreeMap<EntityId, u64>,
}
#[derive(Debug, Clone)]
struct Change {
    before: BTreeMap<EntityId, Option<Entity>>,
    after: BTreeMap<EntityId, Option<Entity>>,
}
/// Revisions are monotonic for each ID, including deleted IDs and undo/redo.
#[derive(Debug)]
pub struct Editor {
    pub project: Project,
    revisions: BTreeMap<EntityId, u64>,
    undo: Vec<Change>,
    redo: Vec<Change>,
}
impl Editor {
    pub fn new(project: Project) -> Result<Self, Error> {
        project.validate()?;
        let revisions = project
            .entities
            .iter()
            .map(|(id, e)| (id.clone(), e.revision))
            .collect();
        Ok(Self {
            project,
            revisions,
            undo: Vec::new(),
            redo: Vec::new(),
        })
    }
    fn revision(&self, id: &str) -> u64 {
        self.revisions.get(id).copied().unwrap_or(0)
    }
    pub fn suggest(&self, commands: Vec<Command>) -> Suggestion {
        let expected = commands
            .iter()
            .map(|c| (c.id().to_owned(), self.revision(c.id())))
            .collect();
        Suggestion { commands, expected }
    }
    pub fn accept(&mut self, suggestion: Suggestion) -> Result<(), Error> {
        for (id, expected) in suggestion.expected {
            if self.revision(&id) != expected {
                return Err(Error::Conflict(id));
            }
        }
        self.apply(suggestion.commands)
    }
    pub fn apply(&mut self, commands: Vec<Command>) -> Result<(), Error> {
        if commands.is_empty() {
            return Ok(());
        }
        let ids: BTreeSet<_> = commands.iter().map(|c| c.id().to_owned()).collect();
        let before = ids
            .iter()
            .map(|id| (id.clone(), self.project.entities.get(id).cloned()))
            .collect();
        let mut next = self.project.clone();
        for command in commands {
            match command {
                Command::Put { entity } => {
                    if entity.id.is_empty() {
                        return Err(Error::Invalid("entity id cannot be empty".into()));
                    }
                    validate_entity(&entity)?;
                    next.entities.insert(entity.id.clone(), entity);
                }
                Command::Delete { id } => {
                    if next.entities.remove(&id).is_none() {
                        return Err(Error::Missing(id));
                    }
                }
            }
        }
        let after = ids
            .iter()
            .map(|id| (id.clone(), next.entities.get(id).cloned()))
            .collect();
        self.restore(&after);
        self.undo.push(Change { before, after });
        self.redo.clear();
        Ok(())
    }
    fn restore(&mut self, values: &BTreeMap<EntityId, Option<Entity>>) {
        self.project.revision += 1;
        for (id, value) in values {
            let revision = self.revision(id) + 1;
            self.revisions.insert(id.clone(), revision);
            match value {
                Some(entity) => {
                    let mut e = entity.clone();
                    e.revision = revision;
                    self.project.entities.insert(id.clone(), e);
                }
                None => {
                    self.project.entities.remove(id);
                }
            }
        }
    }
    pub fn undo(&mut self) -> bool {
        if let Some(change) = self.undo.pop() {
            self.restore(&change.before);
            self.redo.push(change);
            true
        } else {
            false
        }
    }
    pub fn redo(&mut self) -> bool {
        if let Some(change) = self.redo.pop() {
            self.restore(&change.after);
            self.undo.push(change);
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn marker(id: &str) -> Entity {
        Entity::new(
            id,
            id,
            EntityKind::Marker {
                category: "spawn".into(),
            },
        )
    }
    fn put(entity: Entity) -> Command {
        Command::Put { entity }
    }
    #[test]
    fn batch_is_atomic() {
        let mut e = Editor::new(Project::new("test")).unwrap();
        assert!(
            e.apply(vec![
                put(marker("a")),
                Command::Delete {
                    id: "missing".into()
                }
            ])
            .is_err()
        );
        assert!(e.project.entities.is_empty());
        assert_eq!(e.project.revision, 0);
    }
    #[test]
    fn suggestions_check_only_touched_entities_and_track_deletions() {
        let mut e = Editor::new(Project::new("test")).unwrap();
        let stale = e.suggest(vec![put(marker("a"))]);
        e.apply(vec![put(marker("a"))]).unwrap();
        e.apply(vec![Command::Delete { id: "a".into() }]).unwrap();
        assert!(matches!(e.accept(stale), Err(Error::Conflict(_))));
        let valid = e.suggest(vec![put(marker("a"))]);
        e.apply(vec![put(marker("b"))]).unwrap();
        e.accept(valid).unwrap();
    }
    #[test]
    fn undo_redo_revisions_and_branch() {
        let mut e = Editor::new(Project::new("test")).unwrap();
        e.apply(vec![put(marker("a"))]).unwrap();
        let suggestion = e.suggest(vec![put(marker("a"))]);
        assert!(e.undo());
        assert!(e.project.entities.is_empty());
        assert!(e.redo());
        assert!(matches!(e.accept(suggestion), Err(Error::Conflict(_))));
        assert!(e.undo());
        e.apply(vec![put(marker("b"))]).unwrap();
        assert!(!e.redo());
    }
    #[test]
    fn project_round_trip() {
        let mut e = Editor::new(Project::new("test")).unwrap();
        e.apply(vec![put(Entity::new(
            "prop-1",
            "crate",
            EntityKind::LinkedProp {
                asset: "assets/crate.glb".into(),
                source: None,
            },
        ))])
        .unwrap();
        let path =
            std::env::temp_dir().join(format!("mapper-core-test-{}.json", std::process::id()));
        e.project.save_atomic(&path).unwrap();
        assert_eq!(Project::load(&path).unwrap(), e.project);
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn rejects_asset_traversal() {
        let mut e = Editor::new(Project::new("test")).unwrap();
        assert!(
            e.apply(vec![put(Entity::new(
                "bad",
                "bad",
                EntityKind::LinkedProp {
                    asset: "../outside.glb".into(),
                    source: None
                }
            ))])
            .is_err()
        );
    }
}
