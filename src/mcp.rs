//! Stdio MCP adapter for the same session used by the native editor.
use crate::network::{Collaboration, Presence};
use base64::{Engine, engine::general_purpose::STANDARD};
use mapper::{
    Command, Project,
    diagnostics::{
        audit::audit_map,
        pairs::measure_pair,
        routes::{check_route, marker_position},
        sections::{SectionRequest, section_map},
        surfaces::{Geometry, GeometryScope, Probe},
        views::{Camera, Lighting, view},
    },
    workspace::{RemoteEdit, RemoteResponse, SharedWorkspace, Workspace},
};
use rmcp::{
    ErrorData, ServiceExt,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{CallToolResult, Content, ServerCapabilities, ServerInfo},
    tool, tool_handler, tool_router,
};
use scene_queries::{
    SectionAxis,
    walk::{Agent, WalkSpec},
};
use scene_raster::{DiagnosticView, PerspectiveCamera};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use uuid::Uuid;

#[derive(Clone)]
pub struct Server {
    session: SharedWorkspace,
    tool_router: ToolRouter<Self>,
    actor: Uuid,
    collaboration: Arc<Mutex<Option<Collaboration>>>,
    inspected: Arc<Mutex<Option<(u64, Vec<String>)>>>,
    /// This connection edits the map a person has open.
    window: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct DescribeOp {
    /// Omit to list operations and entity kinds, or provide put, delete, or an entity kind.
    kind: Option<String>,
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
struct Inspect {
    /// List each entity as id, name, kind, group, position and hidden only.
    #[serde(default)]
    summary: bool,
    /// Only these entity IDs.
    ids: Option<Vec<String>>,
    /// Only members of this group.
    group: Option<String>,
    /// Only entities whose ID or name contains this, ignoring case.
    name: Option<String>,
    /// Only this entity kind, such as linked_prop or light.
    kind: Option<String>,
    /// Only entities whose position is inside this world XZ rectangle.
    area: Option<Area>,
}

#[derive(Deserialize, JsonSchema, Clone, Copy)]
#[serde(deny_unknown_fields)]
struct Area {
    /// [x, z]
    min: [f32; 2],
    /// [x, z]
    max: [f32; 2],
}

/// The map as inspect_map reports it: matching entities, whole or summarized.
fn inspected_project(project: &Project, filter: &Inspect) -> Result<(Value, usize), String> {
    let wanted = filter.name.as_ref().map(|name| name.to_lowercase());
    let mut value = serde_json::to_value(project).map_err(|e| e.to_string())?;
    let mut entities = serde_json::Map::new();
    for (id, entity) in &project.entities {
        let full = serde_json::to_value(entity).map_err(|e| e.to_string())?;
        let kind = full["kind"]["type"].clone();
        let [x, _, z] = entity.transform.translation;
        let matches = filter.ids.as_ref().is_none_or(|ids| ids.contains(id))
            && filter
                .group
                .as_ref()
                .is_none_or(|group| entity.group.as_ref() == Some(group))
            && wanted.as_ref().is_none_or(|wanted| {
                id.to_lowercase().contains(wanted) || entity.name.to_lowercase().contains(wanted)
            })
            && filter.kind.as_ref().is_none_or(|k| kind == k.as_str())
            && filter.area.is_none_or(|area| {
                x >= area.min[0] && x <= area.max[0] && z >= area.min[1] && z <= area.max[1]
            });
        if matches {
            let shown = if filter.summary {
                json!({
                    "name": entity.name, "kind": kind, "group": entity.group,
                    "translation": entity.transform.translation, "hidden": entity.hidden,
                })
            } else {
                full
            };
            entities.insert(id.clone(), shown);
        }
    }
    let matched = entities.len();
    value["entities"] = Value::Object(entities);
    Ok((value, matched))
}

/// Turn each `patch` command into a `put` of the entity it changes, as it was
/// in `base`. Only the patched fields differ, so only they are submitted.
fn expand_patches(base: &Project, commands: Vec<Value>) -> Result<Vec<Command>, String> {
    let mut work = base.entities.clone();
    commands
        .into_iter()
        .map(|command| {
            if command["command"] != "patch" {
                let command: Command =
                    serde_json::from_value(command).map_err(|e| e.to_string())?;
                if let Command::Put { entity } = &command {
                    work.insert(entity.id.clone(), entity.clone());
                }
                return Ok(command);
            }
            let id = command["id"].as_str().ok_or("patch needs an id")?;
            let set = command["set"]
                .as_object()
                .ok_or("patch needs a `set` object of the fields to change")?;
            if let Some(key) = set.keys().find(|key| {
                !["name", "transform", "hidden", "group", "components", "kind"]
                    .contains(&key.as_str())
            }) {
                return Err(format!("`{key}` is not a field a patch can set"));
            }
            let old = work.get(id).ok_or_else(|| format!("no entity `{id}`"))?;
            let mut value = serde_json::to_value(old).map_err(|e| e.to_string())?;
            // Another kind has other fields, so it replaces the old one.
            if set
                .get("kind")
                .and_then(|kind| kind.get("type"))
                .is_some_and(|new| *new != value["kind"]["type"])
            {
                value["kind"] = Value::Null;
            }
            let set = Value::Object(set.clone());
            merge(&mut value, &set);
            let entity: mapper::Entity =
                serde_json::from_value(value).map_err(|e| format!("patch `{id}`: {e}"))?;
            let kept = serde_json::to_value(&entity).map_err(|e| e.to_string())?;
            if let Some(path) = ignored(&set, &kept) {
                return Err(format!("patch `{id}`: unknown field `{path}`"));
            }
            work.insert(id.to_owned(), entity.clone());
            Ok(Command::Put { entity })
        })
        .collect()
}

/// JSON merge patch (RFC 7386): objects merge, null removes, the rest replaces.
fn merge(target: &mut Value, patch: &Value) {
    let Value::Object(patch) = patch else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = json!({});
    }
    if let Value::Object(target) = target {
        for (key, value) in patch {
            if value.is_null() {
                target.remove(key);
            } else {
                merge(target.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
    }
}

/// A field in `patch` that the entity did not keep, so was probably mistyped.
fn ignored(patch: &Value, kept: &Value) -> Option<String> {
    patch.as_object()?.iter().find_map(|(key, value)| {
        if value.is_null() {
            return None;
        }
        match kept.get(key) {
            None => Some(key.clone()),
            Some(kept) => ignored(value, kept).map(|rest| format!("{key}.{rest}")),
        }
    })
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ListAssets {
    doc: u64,
    /// Only paths containing this, ignoring case.
    query: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Document {
    /// Active document ID as returned by inspect_map.
    doc: u64,
}

#[derive(Deserialize, Serialize, JsonSchema)]
struct ListMaterials {
    /// Active document ID as returned by inspect_map.
    doc: u64,
    /// Keep materials whose name, description or tags contain this.
    #[serde(default)]
    query: Option<String>,
    /// Draw the first 24 matches, left to right then down. Default true.
    #[serde(default)]
    thumbnails: Option<bool>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum MapSectionAxis {
    X,
    Y,
    Z,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SectionMap {
    doc: u64,
    /// Normal axis of the cutting plane.
    axis: MapSectionAxis,
    /// Position of the plane along its normal axis, in world meters.
    at_m: f32,
    /// Restrict output to these visible entity IDs. Omit to section the map.
    entity_ids: Option<Vec<String>>,
    /// Include explicit colliders, tagged by shape. Defaults to true.
    include_colliders: Option<bool>,
    /// Start at this segment index. Defaults to zero.
    offset: Option<usize>,
    /// Maximum segments to return (1–4096). Defaults to 1024.
    limit: Option<usize>,
}

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema, Default)]
#[serde(rename_all = "snake_case")]
enum MapGeometryScope {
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
struct MeasureGeometry {
    doc: u64,
    /// First visible entity ID.
    a: String,
    /// Second visible entity ID.
    b: String,
    #[serde(default)]
    scope: MapGeometryScope,
    /// Optional minimum required surface clearance, in meters.
    clearance_m: Option<f32>,
    /// Also measure shared volume and containment for closed solids. Defaults to false.
    #[serde(default)]
    solid_overlap: bool,
}

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum MapView {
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
struct MapCamera {
    /// World position of the eye.
    position: [f32; 3],
    /// World point looked at.
    target: [f32; 3],
    /// Vertical field of view in degrees. Defaults to 60.
    fov_deg: Option<f32>,
    /// Set the eye this far above the terrain or brush under it, replacing
    /// position's height; 1.7 is a standing player's eye level.
    above_ground_m: Option<f32>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ViewMap {
    doc: u64,
    /// Auto-framed orthographic view direction. Give this or camera.
    view: Option<MapView>,
    /// A perspective view from a point in the map.
    camera: Option<MapCamera>,
    /// Light from the map's own sun and sky instead of the fixed diagnostic
    /// light. On by default for camera views.
    map_light: Option<bool>,
    /// Restrict rendering to these visible entity IDs if supplied.
    entity_ids: Option<Vec<String>>,
    /// Defaults to visual geometry.
    scope: Option<MapGeometryScope>,
    /// Width in pixels (64–2048). Defaults to 768.
    width: Option<usize>,
    /// Height in pixels (64–2048). Defaults to 512.
    height: Option<usize>,
    /// Draw Modeler materials and painted terrain with their textures
    /// instead of entity colors.
    #[serde(default)]
    textures: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
enum MapProbe {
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
struct AuditMap {
    doc: u64,
    /// Check BSN export constraints at this destination without writing to it.
    /// Omit to check the constraints for a same-project export.
    output_path: Option<PathBuf>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct InspectGeometry {
    doc: u64,
    /// Restrict the query to these visible entity IDs if supplied.
    entity_ids: Option<Vec<String>>,
    #[serde(default)]
    scope: MapGeometryScope,
    /// Optional ray or nearest-surface query. Bounds are always returned.
    probe: Option<MapProbe>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
enum MapWaypoint {
    Position([f32; 3]),
    Marker(String),
}

impl MapWaypoint {
    fn position(self, project: &Project) -> Result<[f32; 3], String> {
        match self {
            Self::Position(position) => Ok(position),
            Self::Marker(id) => marker_position(project, &id),
        }
    }
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
struct RouteAgent {
    /// Player capsule radius in meters. Defaults to 0.3.
    radius_m: Option<f32>,
    /// Standing height in meters. Defaults to 1.8.
    height_m: Option<f32>,
    /// Tallest allowed step in meters. Defaults to 0.3.
    step_m: Option<f32>,
    /// Steepest walkable slope in degrees. Defaults to 45.
    max_slope_deg: Option<f32>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CheckRoute {
    doc: u64,
    /// Start position or the ID of a visible marker.
    from: MapWaypoint,
    /// End position or the ID of a visible marker.
    to: MapWaypoint,
    /// Optional positions or marker IDs that the route must visit in order.
    #[serde(default)]
    via: Vec<MapWaypoint>,
    #[serde(default)]
    agent: RouteAgent,
    /// Optional navigation sampling resolution in meters.
    cell_m: Option<f32>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CheckSpawns {
    doc: u64,
    /// Stable spawn marker ID. Omit to check all visible spawn markers.
    marker_id: Option<String>,
    /// Required vertical clearance in meters from the floor. Defaults to 1.8.
    standing_height_m: Option<f32>,
    /// Maximum distance to the floor in meters. Defaults to 0.5.
    max_drop_m: Option<f32>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct OpenMap {
    /// Path to a saved Mapper project. Omit to create a blank map.
    path: Option<PathBuf>,
    /// Name for a new blank map.
    name: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SaveMap {
    doc: u64,
    /// Destination file. Omit to save to the current file.
    path: Option<PathBuf>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct JoinMap {
    /// The invite file. It is a credential for editing that map.
    invite: PathBuf,
    /// Name shown to the people in the session.
    #[serde(default)]
    name: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SetWorld {
    doc: u64,
    author: String,
    /// The complete settings, as returned in inspect_map's project.world.
    world: mapper::World,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct EditMap {
    doc: u64,
    author: String,
    description: String,
    /// The entire batch is sent for human review when this is true.
    #[serde(default)]
    suggest: bool,
    /// Commands are {"command":"put","entity":{...}} or {"command":"delete","id":"..."}.
    /// A put carries the complete entity with id, name, transform, and kind.
    /// {"command":"patch","id":"...","set":{...}} changes only the fields in
    /// set, merging objects (null clears an optional field).
    commands: Vec<Value>,
    /// Unique edit identifier. Reuse it when retrying.
    #[schemars(with = "Option<String>")]
    operation_id: Option<Uuid>,
    /// Document heads from inspect_map. Pass these when editing concurrently.
    base_heads: Option<Vec<String>>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ShapeMap {
    doc: u64,
    author: String,
    description: String,
    /// The entire batch is sent for human review when this is true.
    #[serde(default)]
    suggest: bool,
    ops: Vec<mapper::shaping::ShapeOp>,
    #[schemars(with = "Option<String>")]
    operation_id: Option<Uuid>,
    /// Document heads from inspect_map. Pass these when editing concurrently.
    base_heads: Option<Vec<String>>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Selection {
    doc: u64,
    author: String,
    ids: Vec<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct History {
    doc: u64,
    author: String,
    #[serde(default)]
    redo: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Export {
    doc: u64,
    /// Output .bsn path inside the consuming game's assets tree.
    path: PathBuf,
}

#[tool_router]
impl Server {
    pub fn new(session: SharedWorkspace, collaboration: Option<Collaboration>) -> Self {
        Self {
            session,
            tool_router: Self::tool_router(),
            actor: Uuid::new_v4(),
            collaboration: Arc::new(Mutex::new(collaboration)),
            inspected: Arc::new(Mutex::new(None)),
            window: false,
        }
    }

    #[cfg(unix)]
    pub fn in_window(session: SharedWorkspace, collaboration: Option<Collaboration>) -> Self {
        Self {
            window: true,
            ..Self::new(session, collaboration)
        }
    }

    /// The shared session this agent joined, if it is a guest in one.
    fn attached(&self) -> Option<Collaboration> {
        self.collaboration
            .lock()
            .ok()?
            .clone()
            .filter(|collaboration| !collaboration.is_host())
    }

    /// The workspace. A call that panicked while holding it leaves the lock
    /// poisoned; later calls go on rather than failing for good. A call whose
    /// caller already gave up (see [`guarded`]) does not start.
    fn session(&self) -> Result<MutexGuard<'_, Workspace>, ErrorData> {
        check_abandoned()?;
        let session = self.session.lock().unwrap_or_else(PoisonError::into_inner);
        check_abandoned()?;
        Ok(session)
    }

    fn snapshot(&self, doc: u64) -> Result<(Project, Vec<String>, Option<PathBuf>), ErrorData> {
        let mut session = self.session()?;
        session.authorize(doc).map_err(problem)?;
        let root = session.root().ok().map(PathBuf::from);
        Ok((session.editor.project.clone(), session.heads(), root))
    }

    /// Open a saved Mapper project or create a blank map.
    #[tool]
    fn open_map(&self, Parameters(args): Parameters<OpenMap>) -> Result<CallToolResult, ErrorData> {
        if self.attached().is_some() {
            return Err(problem("Only the host can open another shared map".into()));
        }
        let mut session = self.session()?;
        if let Some(path) = args.path {
            session.open(path).map_err(problem)?;
        } else {
            session
                .create(args.name.unwrap_or_else(|| "Untitled".into()))
                .map_err(problem)?;
        }
        Ok(CallToolResult::structured(
            json!({"doc": session.document_id}),
        ))
    }

    /// List edit operations or describe one with an example and its authoritative JSON schema.
    #[tool]
    fn describe_op(
        &self,
        Parameters(args): Parameters<DescribeOp>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(CallToolResult::structured(
            describe_operation(args.kind.as_deref()).map_err(problem)?,
        ))
    }

    /// Inspect the active document and its authored objects. On a large map,
    /// start with summary, then read the entities you need in full by ids,
    /// group, name, kind or area.
    #[tool]
    fn inspect_map(
        &self,
        Parameters(filter): Parameters<Inspect>,
    ) -> Result<CallToolResult, ErrorData> {
        let mut session = self.session()?;
        let heads = session.heads();
        *self
            .inspected
            .lock()
            .map_err(|_| problem("MCP edit state unavailable".into()))? =
            Some((session.document_id, heads.clone()));
        let (project, matched) =
            inspected_project(&session.editor.project, &filter).map_err(problem)?;
        Ok(CallToolResult::structured(json!({
            "doc": session.document_id, "path": session.path, "dirty": session.dirty(),
            "heads": heads, "actor": self.attached().and_then(|guest| guest.actor()).unwrap_or_else(|| self.actor.to_string()), "connected": self.attached().is_none_or(|guest| guest.connected()),
            "project": project, "activity": session.latest_activity,
            "matched": matched, "total": session.editor.project.entities.len(),
            "window": self.window,
        })))
    }

    /// Check authoring, viewport, spatial query, and BSN export readiness without modifying the map.
    #[tool]
    fn audit_map(
        &self,
        Parameters(args): Parameters<AuditMap>,
    ) -> Result<CallToolResult, ErrorData> {
        let (project, heads, root) = self.snapshot(args.doc)?;
        let report = audit_map(&project, root.as_deref(), args.output_path.as_deref());
        Ok(CallToolResult::structured(json!({
            "doc": args.doc,
            "heads": heads,
            "revision": project.revision,
            "audit": report,
        })))
    }

    /// Query world bounds and optionally a ray hit or nearest surface on evaluated map geometry.
    #[tool]
    fn inspect_geometry(
        &self,
        Parameters(args): Parameters<InspectGeometry>,
    ) -> Result<CallToolResult, ErrorData> {
        let (project, heads, root) = self.snapshot(args.doc)?;
        let scope = args.scope.into();
        let geometry =
            Geometry::evaluate(&project, root.as_deref(), scope, args.entity_ids.as_deref())
                .map_err(problem)?;
        let hit = args
            .probe
            .map(|probe| {
                geometry.probe(match probe {
                    MapProbe::Ray {
                        origin,
                        direction,
                        max_distance_m,
                    } => Probe::Ray {
                        origin,
                        direction,
                        max_distance_m,
                    },
                    MapProbe::Nearest {
                        point,
                        max_distance_m,
                    } => Probe::Nearest {
                        point,
                        max_distance_m,
                    },
                })
            })
            .transpose()
            .map_err(problem)?
            .flatten();
        let bounds = geometry
            .bounds()
            .map(|bounds| json!({ "min": bounds.min, "max": bounds.max }));
        Ok(CallToolResult::structured(json!({
            "doc": args.doc,
            "heads": heads,
            "revision": project.revision,
            "bounds": bounds,
            "hit": hit,
            "unavailable": geometry.unavailable,
        })))
    }

    /// Measure nearest surface separation between two visible map entities and return witness points.
    #[tool]
    fn measure_geometry(
        &self,
        Parameters(args): Parameters<MeasureGeometry>,
    ) -> Result<CallToolResult, ErrorData> {
        let (project, heads, root) = self.snapshot(args.doc)?;
        let ids = [args.a, args.b];
        let geometry = Geometry::evaluate(&project, root.as_deref(), args.scope.into(), Some(&ids))
            .map_err(problem)?;
        let pair = measure_pair(
            geometry,
            &ids[0],
            &ids[1],
            args.clearance_m,
            args.solid_overlap,
        )
        .map_err(problem)?;
        Ok(CallToolResult::structured(json!({
            "doc": args.doc,
            "heads": heads,
            "revision": project.revision,
            "a": ids[0],
            "b": ids[1],
            "scope": args.scope,
            "measurement": pair.measurement,
            "solid": pair.solid,
            "solid_unavailable": pair.solid_unavailable,
            "unavailable": pair.unavailable,
        })))
    }

    /// List the tiling materials saved in Modeler's library, as a brush or
    /// terrain `material` value with the meters one repeat covers, what it
    /// was saved as and a picture of each on a sphere. Save a new one with
    /// Modeler's `material_catalog` to make it appear here.
    #[tool]
    fn list_materials(
        &self,
        Parameters(args): Parameters<ListMaterials>,
    ) -> Result<CallToolResult, ErrorData> {
        const MOST: usize = 24;
        let (_, _, root) = self.snapshot(args.doc)?;
        let root = root.unwrap_or_else(|| ".".into());
        let query = args.query.unwrap_or_default().to_lowercase();
        let mut found = mapper::material::library(&root);
        found.retain(|entry| {
            std::iter::once(&entry.name)
                .chain(std::iter::once(&entry.description))
                .chain(&entry.tags)
                .any(|text| text.to_lowercase().contains(&query))
        });
        let materials: Vec<_> = found
            .iter()
            .map(|entry| {
                json!({
                    "material": format!("{}{}", mapper::material::PREFIX, entry.name),
                    "tile_m": entry.tile,
                    "description": entry.description,
                    "tags": entry.tags,
                    "folder": entry.folder,
                })
            })
            .collect();
        let shown: Vec<String> = found
            .iter()
            .take(MOST)
            .map(|entry| entry.name.clone())
            .collect();
        let mut content = Vec::new();
        if args.thumbnails.unwrap_or(true) && !shown.is_empty() {
            let png = mapper::material::sheet(&root, &shown).map_err(problem)?;
            content.push(Content::image(STANDARD.encode(png), "image/png"));
        }
        let pictured = if content.is_empty() { 0 } else { shown.len() };
        let mut result = CallToolResult::success(content);
        result.structured_content = Some(json!({"materials": materials, "pictured": pictured}));
        Ok(result)
    }

    /// Report the road network: each road's length, tightest curve and
    /// steepest grade, intersections, problems, and the blocks the roads
    /// enclose, whose corners can be used as building footprints.
    #[tool]
    fn inspect_roads(
        &self,
        Parameters(args): Parameters<Document>,
    ) -> Result<CallToolResult, ErrorData> {
        let (project, heads, _) = self.snapshot(args.doc)?;
        let network = mapper::city::road::Network::new(&project);
        let roads: Vec<_> = network
            .roads
            .iter()
            .map(|road| {
                json!({
                    "id": road.entity.id,
                    "from": road.from,
                    "to": road.to,
                    "length_m": road.axis.length,
                    "width_m": road.profile.width(),
                    "min_radius_m": road.axis.min_radius.is_finite().then_some(road.axis.min_radius),
                    "max_grade_percent": road.axis.max_grade() * 100.,
                })
            })
            .collect();
        let intersections: Vec<_> = network
            .nodes
            .iter()
            .map(|(id, node)| json!({"id": id, "at": [node.p[0], node.y, node.p[1]], "roads": node.degree()}))
            .collect();
        let (_, warnings) = mapper::city::lower(&project);
        Ok(CallToolResult::structured(json!({
            "heads": heads,
            "roads": roads,
            "intersections": intersections,
            "blocks": mapper::city::edit::blocks(&project),
            "lane_count": network.lanes().len(),
            "warnings": warnings,
        })))
    }

    /// List the glTF models in the map's folder with their size in meters, as
    /// linked_prop `asset` paths. `min` and `max` are relative to the model's
    /// origin, so a prop resting on height h goes at y = h - min[1].
    #[tool]
    fn list_assets(
        &self,
        Parameters(args): Parameters<ListAssets>,
    ) -> Result<CallToolResult, ErrorData> {
        let (_, _, root) = self.snapshot(args.doc)?;
        let root =
            root.ok_or_else(|| problem("save the map first; assets sit beside it".into()))?;
        let (assets, truncated) =
            mapper::diagnostics::list_assets(&root, args.query.as_deref().unwrap_or(""));
        Ok(CallToolResult::structured(
            json!({"assets": assets, "truncated": truncated}),
        ))
    }

    /// Render a PNG of evaluated geometry, either auto-framed from a direction
    /// or in perspective from a camera. Linked models draw in their own colors
    /// with textures or a camera, otherwise in the identifying colors listed
    /// in the result. There are no shadows.
    #[tool]
    fn view_map(&self, Parameters(args): Parameters<ViewMap>) -> Result<CallToolResult, ErrorData> {
        let (project, heads, root) = self.snapshot(args.doc)?;
        let scope = args.scope.unwrap_or(MapGeometryScope::Visual);
        let geometry = Geometry::evaluate(
            &project,
            root.as_deref(),
            scope.into(),
            args.entity_ids.as_deref(),
        )
        .map_err(problem)?;
        let width = args.width.unwrap_or(768);
        let height = args.height.unwrap_or(512);
        let textures = args.textures.then(|| {
            (
                &project,
                root.as_deref().unwrap_or(std::path::Path::new(".")),
            )
        });
        let mut seen_from = args.camera;
        let camera = match (args.view, &mut seen_from) {
            (Some(direction), None) => Camera::Framed(direction.into()),
            (None, Some(camera)) => {
                if let Some(height) = camera.above_ground_m {
                    let [x, _, z] = camera.position;
                    let ground = mapper::diagnostics::ground_height(&project, x, z)
                        .map_err(problem)?
                        .ok_or_else(|| problem("no ground under the camera".into()))?;
                    camera.position[1] = ground + height;
                }
                Camera::Perspective(PerspectiveCamera {
                    position: camera.position,
                    target: camera.target,
                    fov_deg: camera.fov_deg.unwrap_or(60.),
                })
            }
            _ => return Err(problem("give either view or camera".into())),
        };
        let lighting = if args.map_light.unwrap_or(args.camera.is_some()) {
            Lighting::of(&project)
        } else {
            Lighting::default()
        };
        let models = root
            .as_deref()
            .filter(|_| args.textures || args.camera.is_some())
            .map(|root| (&project, root));
        let (png, colors) =
            view(&geometry, camera, lighting, width, height, textures, models).map_err(problem)?;
        let mut result =
            CallToolResult::success(vec![Content::image(STANDARD.encode(png), "image/png")]);
        result.structured_content = Some(json!({
            "doc": args.doc,
            "heads": heads,
            "revision": project.revision,
            "view": args.view,
            "camera": seen_from,
            "scope": scope,
            "width": width,
            "height": height,
            "colors": colors,
            "unavailable": geometry.unavailable,
        }));
        Ok(result)
    }

    /// Intersect evaluated map surfaces and authored colliders with an axis-aligned plane.
    #[tool]
    fn section_map(
        &self,
        Parameters(args): Parameters<SectionMap>,
    ) -> Result<CallToolResult, ErrorData> {
        let (project, heads, root) = self.snapshot(args.doc)?;
        let axis = match args.axis {
            MapSectionAxis::X => SectionAxis::X,
            MapSectionAxis::Y => SectionAxis::Y,
            MapSectionAxis::Z => SectionAxis::Z,
        };
        let report = section_map(
            &project,
            root.as_deref(),
            SectionRequest {
                axis,
                at_m: args.at_m,
                entity_ids: args.entity_ids.as_deref(),
                include_colliders: args.include_colliders.unwrap_or(true),
                offset: args.offset.unwrap_or(0),
                limit: args.limit.unwrap_or(1024),
            },
        )
        .map_err(problem)?;
        Ok(CallToolResult::structured(json!({
            "doc": args.doc,
            "heads": heads,
            "revision": project.revision,
            "axis": args.axis,
            "at_m": args.at_m,
            "coordinates": axis.labels(),
            "section": report,
        })))
    }

    /// Estimate player route reachability using authored map geometry and explicit colliders.
    #[tool]
    fn check_route(
        &self,
        Parameters(args): Parameters<CheckRoute>,
    ) -> Result<CallToolResult, ErrorData> {
        let (project, heads, _) = self.snapshot(args.doc)?;
        let defaults = Agent::default();
        let route = WalkSpec {
            from: args.from.position(&project).map_err(problem)?,
            to: args.to.position(&project).map_err(problem)?,
            via: args
                .via
                .into_iter()
                .map(|point| point.position(&project))
                .collect::<Result<Vec<_>, _>>()
                .map_err(problem)?,
            agent: Some(Agent {
                radius: args.agent.radius_m.unwrap_or(defaults.radius),
                height: args.agent.height_m.unwrap_or(defaults.height),
                step: args.agent.step_m.unwrap_or(defaults.step),
                max_slope: args.agent.max_slope_deg.unwrap_or(defaults.max_slope),
            }),
            cell: args.cell_m,
            max_snap_m: Some(0.5),
        };
        let report = check_route(&project, route).map_err(problem)?;
        Ok(CallToolResult::structured(json!({
            "doc": args.doc,
            "heads": heads,
            "revision": project.revision,
            "route": report,
        })))
    }

    /// Check floor support and vertical clearance at visible spawn markers.
    #[tool]
    fn check_spawns(
        &self,
        Parameters(args): Parameters<CheckSpawns>,
    ) -> Result<CallToolResult, ErrorData> {
        let (project, heads, _) = self.snapshot(args.doc)?;
        let report = mapper::diagnostics::check_spawns(
            &project,
            args.marker_id.as_deref(),
            args.standing_height_m.unwrap_or(1.8),
            args.max_drop_m.unwrap_or(0.5),
        )
        .map_err(problem)?;
        Ok(CallToolResult::structured(json!({
            "doc": args.doc,
            "heads": heads,
            "revision": project.revision,
            "checks": report.checks,
            "unsupported_colliders": report.unsupported_colliders,
        })))
    }

    /// Save the open map atomically.
    #[tool]
    fn save_map(&self, Parameters(args): Parameters<SaveMap>) -> Result<CallToolResult, ErrorData> {
        let mut session = self.session()?;
        session.authorize(args.doc).map_err(problem)?;
        session.save(args.path).map_err(problem)?;
        Ok(CallToolResult::structured(json!({"path": session.path})))
    }

    /// Replace the map-wide settings: clear color and atmosphere (with its air
    /// and sun path, which aims the Sun light). Applies
    /// directly; a joined agent needs the host's direct-edit permission.
    #[tool]
    fn set_world(
        &self,
        Parameters(args): Parameters<SetWorld>,
    ) -> Result<CallToolResult, ErrorData> {
        let mut session = self.session()?;
        session.authorize(args.doc).map_err(problem)?;
        if let Some(guest) = self.attached() {
            let heads = session.heads();
            drop(session);
            let receipt = guest
                .remote_edit_receipt(
                    args.doc,
                    heads,
                    Uuid::new_v4(),
                    RemoteEdit::World {
                        author: args.author,
                        world: args.world.clone(),
                        commands: Vec::new(),
                    },
                )
                .map_err(problem)?;
            return Ok(CallToolResult::structured(
                json!({"world": args.world, "heads": receipt.heads}),
            ));
        }
        // Under this server's actor, so map_history can undo it.
        let heads = session.heads();
        let edit = RemoteEdit::World {
            author: args.author,
            world: args.world,
            commands: Vec::new(),
        };
        session
            .execute_remote(
                &self.actor.to_string(),
                &Uuid::new_v4().to_string(),
                heads,
                edit,
            )
            .map_err(problem)?;
        Ok(CallToolResult::structured(json!({
            "world": session.editor.project.world, "heads": session.heads(),
        })))
    }

    /// Join a map someone is editing, using the invite file they saved from
    /// Mapper's Settings > Invite agent. Edits then appear in their window.
    /// Save or discard changes to this session's own map first.
    #[tool]
    fn join_map(&self, Parameters(args): Parameters<JoinMap>) -> Result<CallToolResult, ErrorData> {
        {
            let mut slot = self
                .collaboration
                .lock()
                .map_err(|_| problem("MCP session unavailable".into()))?;
            if slot.is_some() {
                return Err(problem(
                    "this process is already in a shared session".into(),
                ));
            }
            if self.session()?.dirty() {
                return Err(problem(
                    "the open map has unsaved changes; save_map first".into(),
                ));
            }
            let name = args.name.unwrap_or_else(|| "Agent".into());
            *slot = Some(
                Collaboration::join(&args.invite, name, self.session.clone()).map_err(problem)?,
            );
        }
        let started = std::time::Instant::now();
        while !self.attached().is_some_and(|guest| guest.connected()) {
            if started.elapsed() > std::time::Duration::from_secs(20) {
                return Err(problem(
                    "no answer from the host yet; it keeps retrying, so call inspect_map shortly"
                        .into(),
                ));
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let session = self.session()?;
        Ok(CallToolResult::structured(json!({
            "doc": session.document_id,
            "name": session.editor.project.name,
            "entities": session.editor.project.entities.len(),
        })))
    }

    #[tool]
    fn edit_map(&self, Parameters(args): Parameters<EditMap>) -> Result<CallToolResult, ErrorData> {
        let mut session = self.session()?;
        session.authorize(args.doc).map_err(problem)?;
        let base = self
            .inspected
            .lock()
            .map_err(|_| problem("MCP edit state unavailable".into()))?
            .as_ref()
            .filter(|(doc, _)| *doc == args.doc)
            .map(|(_, base)| base.clone());
        let heads = args.base_heads.or(base).unwrap_or_else(|| session.heads());
        // Only a patch reads the base here. A guest may send heads it has not
        // received yet, which the host resolves.
        let base = if args.commands.iter().any(|c| c["command"] == "patch") {
            session.project_at(&heads).map_err(problem)?
        } else {
            Project::new("")
        };
        let commands = expand_patches(&base, args.commands).map_err(problem)?;
        let operation = args.operation_id.unwrap_or_else(Uuid::new_v4);
        let edit = if args.suggest {
            RemoteEdit::Propose {
                author: args.author,
                description: args.description,
                commands,
            }
        } else {
            RemoteEdit::Edit {
                author: args.author,
                description: args.description,
                commands,
            }
        };
        let (response, revision, heads) = if let Some(remote) = self.attached() {
            drop(session);
            let receipt = remote
                .remote_edit_receipt(args.doc, heads, operation, edit)
                .map_err(problem)?;
            (receipt.result, receipt.revision, receipt.heads)
        } else {
            let result = session
                .execute_remote(&self.actor.to_string(), &operation.to_string(), heads, edit)
                .map_err(problem)?;
            (result, session.editor.project.revision, session.heads())
        };
        Ok(CallToolResult::structured(json!({
            "revision": revision, "heads": heads, "operation_id": operation,
            "proposal": match response { RemoteResponse::Proposal(id) => Some(id), _ => None },
        })))
    }

    /// Sculpt terrain, edit meshes and UVs, drop things onto the ground, and manage groups. The operations
    /// run in order on the current map and are submitted as one edit. After a
    /// timeout, inspect the map before retrying.
    #[tool]
    fn shape_map(
        &self,
        Parameters(args): Parameters<ShapeMap>,
    ) -> Result<CallToolResult, ErrorData> {
        // The commands come from the current map, so that is their base, not
        // whatever was last inspected.
        let (commands, heads) = {
            let mut session = self.session()?;
            session.authorize(args.doc).map_err(problem)?;
            let root = session.root().ok().map(PathBuf::from);
            let commands =
                mapper::shaping::apply_in(&session.editor.project, root.as_deref(), &args.ops)
                    .map_err(problem)?;
            (commands, session.heads())
        };
        let commands = commands
            .into_iter()
            .map(serde_json::to_value)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| problem(error.to_string()))?;
        self.edit_map(Parameters(EditMap {
            doc: args.doc,
            author: args.author,
            description: args.description,
            suggest: args.suggest,
            commands,
            operation_id: args.operation_id,
            base_heads: args.base_heads.or(Some(heads)),
        }))
    }

    /// Show an agent's active selection in the desktop viewport.
    #[tool]
    fn select_objects(
        &self,
        Parameters(args): Parameters<Selection>,
    ) -> Result<CallToolResult, ErrorData> {
        let mut session = self.session()?;
        session.authorize(args.doc).map_err(problem)?;
        if let Some(remote) = self.attached() {
            remote.publish(Presence {
                selected: args.ids.clone(),
                action: Some("Selected objects".into()),
                ..Presence::default()
            });
        }
        session.select(args.author, args.ids).map_err(problem)?;
        Ok(CallToolResult::structured(
            json!({"selection": session.latest_activity}),
        ))
    }

    /// List proposed batches waiting for human review.
    #[tool]
    fn list_proposals(
        &self,
        Parameters(args): Parameters<Document>,
    ) -> Result<CallToolResult, ErrorData> {
        let session = self.session()?;
        session.authorize(args.doc).map_err(problem)?;
        Ok(CallToolResult::structured(
            json!({"proposals": session.proposals()}),
        ))
    }

    /// Undo or redo your own latest change. A step someone else has since
    /// changed is skipped with an error, and the next call reaches the one before.
    #[tool]
    fn map_history(
        &self,
        Parameters(args): Parameters<History>,
    ) -> Result<CallToolResult, ErrorData> {
        let mut session = self.session()?;
        session.authorize(args.doc).map_err(problem)?;
        let edit = RemoteEdit::History {
            author: args.author,
            redo: args.redo,
        };
        let heads = session.heads();
        let operation = Uuid::new_v4();
        let result = if let Some(remote) = self.attached() {
            drop(session);
            remote
                .remote_edit(args.doc, heads, operation, edit)
                .map_err(problem)?
        } else {
            let result = session
                .execute_remote(&self.actor.to_string(), &operation.to_string(), heads, edit)
                .map_err(problem)?;
            drop(session);
            result
        };
        let session = self.session()?;
        Ok(CallToolResult::structured(json!({
            "changed": matches!(result, RemoteResponse::History(true)),
            "revision": session.editor.project.revision,
        })))
    }

    /// Export the current map as a Bevy BSN scene package.
    #[tool]
    fn export_map(
        &self,
        Parameters(args): Parameters<Export>,
    ) -> Result<CallToolResult, ErrorData> {
        let (project, root) = {
            let session = self.session()?;
            session.authorize(args.doc).map_err(problem)?;
            (
                session.editor.project.clone(),
                session.root().map_err(problem)?.to_owned(),
            )
        };
        mapper::export::export_project(&project, &root, &args.path)
            .map_err(|error| problem(error.to_string()))?;
        Ok(CallToolResult::structured(json!({"path": args.path})))
    }
}

/// How long a call may run before it answers that its outcome is unknown.
const CALL_TIMEOUT: Duration = Duration::from_secs(300);

thread_local! {
    /// Set on the worker thread of a call whose caller gave up waiting.
    static ABANDONED: std::cell::RefCell<Option<Arc<AtomicBool>>> = const { std::cell::RefCell::new(None) };
}

fn check_abandoned() -> Result<(), ErrorData> {
    let gone = ABANDONED.with(|a| a.borrow().as_ref().is_some_and(|f| f.load(Ordering::Relaxed)));
    if gone {
        Err(ErrorData::internal_error(
            "not run: the call timed out before it started",
            None,
        ))
    } else {
        Ok(())
    }
}

/// A domain failure as the model should see it: a tool result with the
/// reason as text, flagged as an error, not a protocol error.
fn failure(message: impl Into<String>) -> CallToolResult {
    CallToolResult::structured_error(json!({ "error": message.into() }))
}

/// Runs one tool call off the async workers, so a slow or stuck call cannot
/// hold them, and answers every outcome as a tool result: success, a domain
/// error, a panic (the server carries on), or a timeout (the outcome is then
/// unknown; the call is cancelled only if it has not started).
async fn guarded(
    timeout: Duration,
    work: impl FnOnce() -> Result<CallToolResult, ErrorData> + Send + 'static,
) -> Result<CallToolResult, ErrorData> {
    let abandoned = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&abandoned);
    let task = tokio::task::spawn_blocking(move || {
        ABANDONED.with(|a| *a.borrow_mut() = Some(flag));
        let result = work();
        ABANDONED.with(|a| *a.borrow_mut() = None);
        result
    });
    match tokio::time::timeout(timeout, task).await {
        Ok(Ok(Ok(result))) => Ok(result),
        // Tool-not-found is the protocol's, not a failed call.
        Ok(Ok(Err(error))) if error.message == "tool not found" => Err(error),
        Ok(Ok(Err(error))) => Ok(failure(error.message.to_string())),
        Ok(Err(joined)) => {
            let what = match joined.try_into_panic() {
                Ok(panic) => panic
                    .downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| panic.downcast_ref::<String>().cloned())
                    .unwrap_or_default(),
                Err(_) => "the call was cancelled".into(),
            };
            Ok(failure(format!(
                "internal error (a mapper bug): {what}. The server is still running; check the map with inspect_map before retrying"
            )))
        }
        Err(_) => {
            abandoned.store(true, Ordering::Relaxed);
            Ok(failure(format!(
                "timed out after {} s: the outcome is unknown. A call already running may still finish, so inspect_map before retrying (retrying edit_map with the same operation_id is safe); a call still waiting for its turn is cancelled",
                timeout.as_secs()
            )))
        }
    }
}

#[tool_handler(router = self.tool_router)]
impl rmcp::ServerHandler for Server {
    async fn call_tool(
        &self,
        request: rmcp::model::CallToolRequestParams,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let server = self.clone();
        let handle = tokio::runtime::Handle::current();
        guarded(CALL_TIMEOUT, move || {
            let context = rmcp::handler::server::tool::ToolCallContext::new(&server, request, context);
            handle.block_on(server.tool_router.call(context))
        })
        .await
    }

    fn get_info(&self) -> ServerInfo {
        ServerInfo::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(rmcp::model::Implementation::new("mapper", env!("CARGO_PKG_VERSION")))
            .with_instructions("Call inspect_map for the current doc and heads. Call describe_op before editing for command examples and schemas. Use edit_map for atomic batches and suggest for review. Coordinates use meters and Y up.")
    }
}

fn describe_operation(kind: Option<&str>) -> Result<Value, String> {
    use mapper::{BrushOperation, ColliderShape, Entity, EntityKind};

    let entity_kinds = [
        "brush",
        "mesh_patch",
        "terrain",
        "linked_prop",
        "light",
        "collider",
        "marker",
        "instance",
        "road_node",
        "road",
        "stunt",
        "building",
    ];
    let Some(kind) = kind else {
        return Ok(json!({
            "commands": ["put", "delete"],
            "partial_updates": "{\"command\":\"patch\",\"id\":\"...\",\"set\":{...}} changes only those fields.",
            "entity_kinds": entity_kinds,
            "usage": "Call describe_op with a command or entity kind for a complete example and schema. Pass returned command objects in edit_map.commands.",
        }));
    };
    if kind == "delete" {
        let example = Command::Delete {
            id: "object-1".into(),
        };
        return Ok(json!({
            "kind": kind,
            "description": "Delete an entity by its stable ID in an atomic edit_map batch.",
            "example": example,
            "command_schema": schemars::schema_for!(Command),
        }));
    }
    let (entity_kind, description) = match kind {
        "put" => (
            EntityKind::Brush {
                operation: BrushOperation::Add,
                size: [2., 1., 2.],
                material: None,
                targets: vec![],
                mapping: Default::default(),
                faces: Default::default(),
                shape: Default::default(),
            },
            "Create or update an entity by its stable ID. This example creates a brush; choose an entity kind to see its fields.",
        ),
        "brush" => (
            EntityKind::Brush {
                operation: BrushOperation::Add,
                size: [2., 1., 2.],
                material: None,
                targets: vec![],
                mapping: Default::default(),
                faces: Default::default(),
                shape: Default::default(),
            },
            "Create or update a brush with positive finite dimensions in meters. Rotation is in radians. A subtract brush cuts every additive brush it overlaps unless targets lists the additive brush IDs to cut. material is \"#RRGGBB\", a project-relative image, or \"mat:NAME\" for a tiling material saved in Modeler's library. mapping {tile, offset, rotation} places it (meters, meters, degrees); faces overrides material and mapping per face: top, bottom, front, back, left, right. shape fills size: {type: box} (default), wedge, cylinder {sides}, cone {sides}, sphere {segments} or stairs {steps}; wedges and stairs rise toward -Z. Any shape cuts any other at any angle.",
        ),
        "mesh_patch" => (
            EntityKind::MeshPatch {
                vertices: vec![[0., 0., 0.], [1., 0., 0.], [0., 0., 1.]],
                indices: vec![0, 2, 1],
                uvs: vec![],
                material: None,
                uvs_in_meters: Default::default(),
            },
            "Create or update a triangle mesh patch. Indices refer to the vertex array.",
        ),
        "terrain" => (
            EntityKind::Terrain {
                width: 2,
                depth: 2,
                spacing: 1.,
                heights: vec![0., 0., 0., 0.],
                material: None,
                layers: Default::default(),
            },
            "Create or update a height field with at least 2 by 2 samples, positive finite spacing, and width times depth finite heights. BSN export requires no rotation and equal positive X/Z scale.",
        ),
        "linked_prop" => (
            EntityKind::LinkedProp {
                asset: PathBuf::from("assets/crate.glb"),
                source: None,
            },
            "Reference a glTF or GLB asset by its project-relative path.",
        ),
        "light" => (
            EntityKind::Light {
                light_type: Default::default(),
                color: [1., 0.9, 0.8],
                intensity: 800.,
                range: 8.,
            },
            "Create or update a light. light_type is point (default), spot, directional or rect; all but point shine along local -Z. intensity is lumens, or lux for directional, which ignores range.",
        ),
        "collider" => (
            EntityKind::Collider {
                shape: ColliderShape::Box { size: [1., 2., 1.] },
            },
            "Create or update an explicit collider. Box, sphere, and capsule geometry require positive finite dimensions. A mesh collider without an owning mesh cannot be evaluated or exported.",
        ),
        "marker" => (
            EntityKind::Marker {
                category: "spawn".into(),
            },
            "Create or update a marker. Its category identifies its purpose.",
        ),
        "instance" => (
            EntityKind::Instance {
                prefab: "lamp".into(),
                pivot: Some([0.; 3]),
            },
            "A live copy of every entity in the group named by prefab, moved, turned and evenly scaled by this transform about pivot. Build the master once, group it, then use shape_map prefab_place; editing the master changes every copy. Cuts in a prefab stay inside it. Terrain, roads and buildings inside a prefab are skipped.",
        ),
        "road_node" => (
            EntityKind::RoadNode {
                corner_radius: None,
                control: Default::default(),
                island_radius: None,
            },
            "An intersection or road end at the transform's position. Move it to move the roads that use it. control is none, signals, stop or roundabout (island_radius sets its size). Normally made by shape_map road; set control with road_junction.",
        ),
        "stunt" => (
            EntityKind::Stunt {
                piece: mapper::city::Stunt::Loop {
                    width: 7.,
                    radius: 8.,
                    shift: None,
                    material: "#c8553d".into(),
                    trim: "#3b3d40".into(),
                },
            },
            "A jump (kicker), loop, corkscrew or half_pipe, solid in a game. It starts at the entity's origin heading +Z.",
        ),
        "road" => (
            EntityKind::Road {
                from: "node-a".into(),
                to: "node-b".into(),
                via: vec![[40., 0., 10.]],
                profile: mapper::city::RoadProfile::preset("street").unwrap_or_default(),
                radius: 30.,
                spiral: 12.,
                furniture: vec![],
                merge: None,
            },
            "A road between two road_node entities. Prefer shape_map road, which makes the nodes and splits crossings. via are the points where the straights would meet; each becomes a clothoid, arc, clothoid curve and sets the height there. profile sets lanes (traffic keeps right), parking, bike, median, sidewalk, curb, corner_radius, markings and materials. profile.turn_lane adds turn lanes. merge makes it a one-way ramp into another road's side. furniture repeats a prefab group or glTF along either side. profile.layers and profile.sweeps make any other kind of road; profile.props gives lamps, barriers, piers and the rest their models. inspect_roads reports curves, grades, lanes and the blocks enclosed.",
        ),
        "building" => (
            EntityKind::Building {
                footprint: vec![[-8., -6.], [8., -6.], [8., 6.], [-8., 6.]],
                facade: Default::default(),
            },
            "A building generated from a footprint of local [x, z] corners (any simple polygon) at the transform's height. facade sets floors, floor and ground heights, window bay, window size, sill and recess, shopfront, parapet, materials and window_prefab, a group placed in each upper window. The longest wall gets a door.",
        ),
        _ => {
            return Err(format!(
                "Unknown operation or entity kind `{kind}`. Call describe_op without a kind to list available names."
            ));
        }
    };
    let example = Command::Put {
        entity: Entity::new("object-1", "Example", entity_kind),
    };
    Ok(json!({
        "kind": kind,
        "description": description,
        "example": example,
        "command_schema": schemars::schema_for!(Command),
        "entity_kind_schema": schemars::schema_for!(EntityKind),
        "notes": [
            "Put creates or replaces the authored fields of one entity by stable ID.",
            "For an existing entity, start from inspect_map and preserve fields you do not intend to edit.",
            "Submit command objects in edit_map.commands, using the current doc and base_heads from inspect_map.",
        ],
    }))
}

fn problem(message: String) -> ErrorData {
    ErrorData::invalid_params(message, None)
}

pub fn serve(
    session: SharedWorkspace,
    collaboration: Option<Collaboration>,
) -> Result<(), Box<dyn std::error::Error>> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(async {
            Server::new(session, collaboration)
                .serve(rmcp::transport::stdio())
                .await?
                .waiting()
                .await?;
            Ok(())
        })
}

#[cfg(test)]
mod discovery_tests {
    use super::*;

    #[test]
    fn examples_use_the_authoritative_command_schema() {
        for kind in [
            "put",
            "delete",
            "brush",
            "mesh_patch",
            "terrain",
            "linked_prop",
            "light",
            "collider",
            "marker",
        ] {
            let result = describe_operation(Some(kind)).unwrap_or_else(|error| panic!("{error}"));
            let command: Command = serde_json::from_value(result["example"].clone())
                .unwrap_or_else(|error| panic!("{kind}: {error}"));
            if let Command::Put { entity } = command {
                let mut project = Project::new("example");
                project.entities.insert(entity.id.clone(), entity);
                assert!(project.validate().is_ok(), "invalid {kind} example");
                assert!(result["entity_kind_schema"].is_object());
            }
            assert!(result.get("command_schema").is_some());
        }
        assert!(describe_operation(None).is_ok());
        assert!(describe_operation(Some("unknown")).is_err());
    }
}

#[cfg(test)]
mod patch_tests {
    use super::*;

    fn map() -> Project {
        let mut project = Project::new("t");
        let mut entity = mapper::Entity::new(
            "lamp",
            "Lamp",
            mapper::EntityKind::Marker {
                category: "spawn".into(),
            },
        );
        entity.group = Some("Props".into());
        project.entities.insert(entity.id.clone(), entity);
        project
    }

    #[test]
    fn a_patch_changes_only_what_it_names() {
        let patch = |set: Value| {
            expand_patches(
                &map(),
                vec![json!({"command": "patch", "id": "lamp", "set": set})],
            )
        };
        let commands = patch(json!({"transform": {"translation": [1, 2, 3]}, "group": null}));
        let Command::Put { entity } = &commands.unwrap()[0] else {
            panic!("not a put")
        };
        assert_eq!(entity.transform.translation, [1., 2., 3.]);
        assert_eq!(entity.transform.scale, [1.; 3]);
        assert_eq!((entity.name.as_str(), &entity.group), ("Lamp", &None));
        assert!(patch(json!({"transform": {"translatoin": [1, 2, 3]}})).is_err());
        assert!(patch(json!({"revision": 4})).is_err());
    }

    #[test]
    fn inspect_filters_and_summarizes() {
        let filter = Inspect {
            summary: true,
            name: Some("LAM".into()),
            ..Default::default()
        };
        let (value, matched) = inspected_project(&map(), &filter).unwrap();
        assert_eq!(matched, 1);
        assert_eq!(value["entities"]["lamp"]["kind"], "marker");
        let none = Inspect {
            group: Some("Other".into()),
            ..Default::default()
        };
        assert_eq!(inspected_project(&map(), &none).unwrap().1, 0);
    }
}

#[cfg(test)]
mod contract_tests {
    use super::*;

    fn run<T>(future: impl std::future::Future<Output = T>) -> T {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(future)
    }

    fn text(result: &CallToolResult) -> String {
        result.content.iter().filter_map(|c| c.as_text().map(|t| t.text.clone())).collect()
    }

    #[test]
    fn a_domain_error_is_a_tool_result_the_model_can_read() {
        let result = run(guarded(Duration::from_secs(5), || Err(problem("no such entity `x`".into()))))
            .expect("a result, not a protocol error");
        assert_eq!(result.is_error, Some(true));
        assert!(text(&result).contains("no such entity `x`"), "{}", text(&result));
    }

    #[test]
    fn a_panic_answers_that_call_and_the_next_one_runs() {
        let result = run(async {
            let first = guarded(Duration::from_secs(5), || panic!("boom")).await;
            let second = guarded(Duration::from_secs(5), || Ok(CallToolResult::structured(json!({"ok": true})))).await;
            (first, second)
        });
        let first = result.0.expect("a result");
        assert_eq!(first.is_error, Some(true));
        assert!(text(&first).contains("boom"), "{}", text(&first));
        assert_eq!(result.1.expect("a result").is_error, Some(false));
    }

    #[test]
    fn a_timeout_says_the_outcome_is_unknown_and_cancels_a_call_not_yet_started() {
        let started = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&started);
        let result = run(async move {
            let result = guarded(Duration::from_millis(100), move || {
                std::thread::sleep(Duration::from_millis(400));
                // As a tool does when it finally gets the workspace.
                check_abandoned()?;
                flag.store(true, Ordering::Relaxed);
                Ok(CallToolResult::structured(json!({})))
            })
            .await;
            tokio::time::sleep(Duration::from_millis(600)).await;
            result
        })
        .expect("a result");
        assert_eq!(result.is_error, Some(true));
        assert!(text(&result).contains("outcome is unknown"), "{}", text(&result));
        assert!(!started.load(Ordering::Relaxed), "the call ran after its caller gave up");
    }
}
