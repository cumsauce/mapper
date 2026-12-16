//! The arguments of each tool, with the schemas clients see.

use super::*;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct DescribeOp {
    /// Omit to list operations and entity kinds, or provide put, delete, or an entity kind.
    pub(super) kind: Option<String>,
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub(super) struct Inspect {
    /// List each entity as id, name, kind, group, position and hidden only.
    #[serde(default)]
    pub(super) summary: bool,
    /// Only these entity IDs.
    pub(super) ids: Option<Vec<String>>,
    /// Only members of this group.
    pub(super) group: Option<String>,
    /// Only entities whose ID or name contains this, ignoring case.
    pub(super) name: Option<String>,
    /// Only this entity kind, such as linked_prop or light.
    pub(super) kind: Option<String>,
    /// Only entities whose position is inside this world XZ rectangle.
    pub(super) area: Option<Area>,
}

#[derive(Deserialize, JsonSchema, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub(super) struct Area {
    /// [x, z]
    pub(super) min: [f32; 2],
    /// [x, z]
    pub(super) max: [f32; 2],
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ListAssets {
    pub(super) doc: u64,
    /// Only paths containing this, ignoring case.
    pub(super) query: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Document {
    /// Active document ID as returned by inspect_map.
    pub(super) doc: u64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct PluginReport {
    /// Active document ID as returned by inspect_map.
    pub(super) doc: u64,
    /// The report's name, such as `roads`.
    pub(super) report: String,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub(super) struct ListMaterials {
    /// Active document ID as returned by inspect_map.
    pub(super) doc: u64,
    /// Keep materials whose name, description or tags contain this.
    #[serde(default)]
    pub(super) query: Option<String>,
    /// Draw the first 24 matches, left to right then down. Default true.
    #[serde(default)]
    pub(super) thumbnails: Option<bool>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(super) enum MapSectionAxis {
    X,
    Y,
    Z,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SectionMap {
    pub(super) doc: u64,
    /// Normal axis of the cutting plane.
    pub(super) axis: MapSectionAxis,
    /// Position of the plane along its normal axis, in world meters.
    pub(super) at_m: f32,
    /// Restrict output to these visible entity IDs. Omit to section the map.
    pub(super) entity_ids: Option<Vec<String>>,
    /// Include explicit colliders, tagged by shape. Defaults to true.
    pub(super) include_colliders: Option<bool>,
    /// Start at this segment index. Defaults to zero.
    pub(super) offset: Option<usize>,
    /// Maximum segments to return (1–4096). Defaults to 1024.
    pub(super) limit: Option<usize>,
}

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema, Default)]
#[serde(rename_all = "snake_case")]
pub(super) enum MapGeometryScope {
    /// Brushes, mesh patches, terrain and linked models.
    Visual,
    /// Brushes, mesh patches, and terrain plus explicit colliders.
    Collision,
    /// Visual surfaces and explicit colliders together.
    #[default]
    All,
}

impl From<MapGeometryScope> for GeometryScope {
    fn from(scope: MapGeometryScope) -> Self {
        match scope {
            MapGeometryScope::Visual => Self::Visual,
            MapGeometryScope::Collision => Self::Collision,
            MapGeometryScope::All => Self::All,
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct MeasureGeometry {
    pub(super) doc: u64,
    /// First visible entity ID.
    pub(super) a: String,
    /// Second visible entity ID.
    pub(super) b: String,
    #[serde(default)]
    pub(super) scope: MapGeometryScope,
    /// Optional minimum required surface clearance, in meters.
    pub(super) clearance_m: Option<f32>,
    /// Also measure shared volume and containment for closed solids. Defaults to false.
    #[serde(default)]
    pub(super) solid_overlap: bool,
}

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum MapView {
    Front,
    Back,
    Left,
    Right,
    Top,
    Bottom,
    Iso,
}

impl From<MapView> for DiagnosticView {
    fn from(view: MapView) -> Self {
        match view {
            MapView::Front => Self::Front,
            MapView::Back => Self::Back,
            MapView::Left => Self::Left,
            MapView::Right => Self::Right,
            MapView::Top => Self::Top,
            MapView::Bottom => Self::Bottom,
            MapView::Iso => Self::Iso,
        }
    }
}

#[derive(Deserialize, Serialize, JsonSchema, Clone, Copy)]
pub(super) struct MapCamera {
    /// World position of the eye.
    pub(super) position: [f32; 3],
    /// World point looked at.
    pub(super) target: [f32; 3],
    /// Vertical field of view in degrees. Defaults to 60.
    pub(super) fov_deg: Option<f32>,
    /// Set the eye this far above the terrain or brush under it, replacing
    /// position's height; 1.7 is a standing player's eye level.
    pub(super) above_ground_m: Option<f32>,
}

/// A plane that opens the scene up, to look into rooms and under roofs.
#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct MapCut {
    /// `x`, `y` (height) or `z`.
    pub(super) axis: CutAxis,
    /// Where the plane stands, in meters along that axis.
    pub(super) at: f32,
    /// Keep what is below the plane (the default; a roof comes off) or above it.
    #[serde(default)]
    pub(super) keep: CutKeep,
}

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum CutAxis {
    X,
    Y,
    Z,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum CutKeep {
    #[default]
    Below,
    Above,
}

impl From<MapCut> for Cut {
    fn from(cut: MapCut) -> Self {
        Self {
            axis: cut.axis as usize,
            at: cut.at,
            keep_below: matches!(cut.keep, CutKeep::Below),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum ViewDetail {
    #[default]
    Auto,
    Full,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ViewMap {
    pub(super) doc: u64,
    /// Auto-framed orthographic view direction. Give this or camera.
    pub(super) view: Option<MapView>,
    /// A perspective view from a point in the map.
    pub(super) camera: Option<MapCamera>,
    /// Cut the scene open at a plane, as a section view: `{"axis":"y","at":3}`
    /// takes the roofs off a building 3 m up, to see its rooms from above.
    pub(super) cut: Option<MapCut>,
    /// Light from the map's own sun and sky instead of the fixed diagnostic
    /// light. On by default for camera views.
    pub(super) map_light: Option<bool>,
    /// Restrict rendering to these visible entity IDs if supplied.
    pub(super) entity_ids: Option<Vec<String>>,
    /// Restrict rendering to the visible members of these groups. With
    /// `kinds` or `entity_ids` too, what any of them names is drawn.
    pub(super) groups: Option<Vec<String>>,
    /// Restrict rendering to visible entities of these kinds, such as
    /// `terrain`, `road`, `building` or `ground`.
    pub(super) kinds: Option<Vec<String>>,
    /// `auto` (the default) draws what is far away, or small in the picture,
    /// at its kind's simpler far level, so a whole city fits; `full` draws
    /// everything as generated.
    pub(super) detail: Option<ViewDetail>,
    /// Defaults to visual geometry.
    pub(super) scope: Option<MapGeometryScope>,
    /// Width in pixels (64–2048). Defaults to 768.
    pub(super) width: Option<usize>,
    /// Height in pixels (64–2048). Defaults to 512.
    pub(super) height: Option<usize>,
    /// Draw Modeler materials and painted terrain with their textures
    /// instead of entity colors.
    #[serde(default)]
    pub(super) textures: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum MapProbe {
    Ray {
        origin: [f32; 3],
        direction: [f32; 3],
        max_distance_m: Option<f32>,
    },
    Nearest {
        point: [f32; 3],
        max_distance_m: Option<f32>,
    },
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct AuditMap {
    pub(super) doc: u64,
    /// Check BSN export constraints at this destination without writing to it.
    /// Omit to check the constraints for a same-project export.
    pub(super) output_path: Option<PathBuf>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct InspectGeometry {
    pub(super) doc: u64,
    /// Restrict the query to these visible entity IDs if supplied.
    pub(super) entity_ids: Option<Vec<String>>,
    #[serde(default)]
    pub(super) scope: MapGeometryScope,
    /// Optional ray or nearest-surface query. Bounds are always returned.
    pub(super) probe: Option<MapProbe>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
pub(super) enum MapWaypoint {
    Position([f32; 3]),
    Marker(String),
}

impl MapWaypoint {
    pub(super) fn position(self, project: &Project) -> Result<[f32; 3], String> {
        match self {
            Self::Position(position) => Ok(position),
            Self::Marker(id) => marker_position(project, &id),
        }
    }
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub(super) struct RouteAgent {
    /// Player capsule radius in meters. Defaults to 0.3.
    pub(super) radius_m: Option<f32>,
    /// Standing height in meters. Defaults to 1.8.
    pub(super) height_m: Option<f32>,
    /// Tallest allowed step in meters. Defaults to 0.3.
    pub(super) step_m: Option<f32>,
    /// Steepest walkable slope in degrees. Defaults to 45.
    pub(super) max_slope_deg: Option<f32>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct CheckRoute {
    pub(super) doc: u64,
    /// Start position or the ID of a visible marker.
    pub(super) from: MapWaypoint,
    /// End position or the ID of a visible marker.
    pub(super) to: MapWaypoint,
    /// Optional positions or marker IDs that the route must visit in order.
    #[serde(default)]
    pub(super) via: Vec<MapWaypoint>,
    #[serde(default)]
    pub(super) agent: RouteAgent,
    /// Optional navigation sampling resolution in meters.
    pub(super) cell_m: Option<f32>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct CheckSpawns {
    pub(super) doc: u64,
    /// Stable spawn marker ID. Omit to check all visible spawn markers.
    pub(super) marker_id: Option<String>,
    /// Required vertical clearance in meters from the floor. Defaults to 1.8.
    pub(super) standing_height_m: Option<f32>,
    /// Maximum distance to the floor in meters. Defaults to 0.5.
    pub(super) max_drop_m: Option<f32>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct OpenMap {
    /// Path to a saved Mapper project. Omit to create a blank map.
    pub(super) path: Option<PathBuf>,
    /// Name for a new blank map.
    pub(super) name: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SaveMap {
    pub(super) doc: u64,
    /// Destination file. Omit to save to the current file.
    pub(super) path: Option<PathBuf>,
    /// Fold the map's edit history into one change before saving, keeping the
    /// last 50 edits for undo. The file shrinks, but older versions and any
    /// heads you hold are gone: inspect again afterwards. Not for a map other
    /// people have open.
    #[serde(default)]
    pub(super) compact: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct JoinMap {
    /// The invite file. It is a credential for editing that map.
    pub(super) invite: PathBuf,
    /// Name shown to the people in the session.
    #[serde(default)]
    pub(super) name: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SetWorld {
    pub(super) doc: u64,
    pub(super) author: String,
    /// The complete settings, as returned in inspect_map's project.world.
    pub(super) world: mapper::World,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct EditMap {
    pub(super) doc: u64,
    pub(super) author: String,
    pub(super) description: String,
    /// The entire batch is sent for human review when this is true.
    #[serde(default)]
    pub(super) suggest: bool,
    /// Commands are {"command":"put","entity":{...}} or {"command":"delete","id":"..."}.
    /// A put carries the complete entity with id, name, transform, and kind.
    /// {"command":"patch","id":"...","set":{...}} changes only the fields in
    /// set, merging objects (null clears an optional field).
    pub(super) commands: Vec<Value>,
    /// Unique edit identifier. Reuse it when retrying.
    #[schemars(with = "Option<String>")]
    pub(super) operation_id: Option<Uuid>,
    /// Document heads from inspect_map. Pass these when editing concurrently.
    pub(super) base_heads: Option<Vec<String>>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ShapeMap {
    pub(super) doc: u64,
    pub(super) author: String,
    pub(super) description: String,
    /// The entire batch is sent for human review when this is true.
    #[serde(default)]
    pub(super) suggest: bool,
    /// Core ops and the ops plugins declare (see describe_op).
    #[schemars(schema_with = "op_list_schema")]
    pub(super) ops: Vec<mapper::shaping::ShapeOp>,
    #[schemars(with = "Option<String>")]
    pub(super) operation_id: Option<Uuid>,
    /// Document heads from inspect_map. Pass these when editing concurrently.
    pub(super) base_heads: Option<Vec<String>>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Selection {
    pub(super) doc: u64,
    pub(super) author: String,
    pub(super) ids: Vec<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct History {
    pub(super) doc: u64,
    pub(super) author: String,
    #[serde(default)]
    pub(super) redo: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Export {
    pub(super) doc: u64,
    /// Output .bsn path inside the consuming game's assets tree.
    pub(super) path: PathBuf,
    /// Compress the glb's geometry (EXT_meshopt_compression), which
    /// `mapper_terrain::MapperTerrainPlugin` decodes; default true. False
    /// writes plain glTF for tools that cannot read the extension.
    #[serde(default)]
    pub(super) compact: Option<bool>,
    /// How baked textures are written. `ktx2` (the default with `compact`):
    /// GPU-compressed files in `textures/mapper/` under the asset root,
    /// shared by every map there; prefer it whenever the engine loads KTX2
    /// (Bevy does). `png`: inside the glb, for engines and viewers that don't.
    #[serde(default)]
    pub(super) textures: Option<ExportTextures>,
}

#[derive(Deserialize, JsonSchema, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum ExportTextures {
    Ktx2,
    Png,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum PluginAction {
    Install,
    Remove,
    Enable,
    Disable,
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ManagePlugins {
    pub(super) doc: u64,
    pub(super) action: PluginAction,
    /// For install: the absolute path of a folder holding plugin.json, or a
    /// `.zip` of one.
    pub(super) path: Option<PathBuf>,
    /// For remove, enable and disable: the plugin's id.
    pub(super) id: Option<String>,
}
