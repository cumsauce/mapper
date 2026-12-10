use crate::{
    Command, Editor, Entity, EntityKind, Project,
    generate::{builtin_reports, draw, lower, lower_data},
    geometry::evaluate,
    shaping,
};
use serde::Deserialize;
use serde_json::{Value, json};

/// Runs `body` (the inside of a Luau function) over the city plugin's modules
/// and the project, and returns what it returns.
pub(super) fn luau(project: &Project, body: &str) -> Value {
    let report = &builtin_reports()[0];
    let source = format!("return function() {body} end");
    crate::script::run_report(project, &source, &report.modules, &json!({})).unwrap()
}

#[derive(Deserialize)]
pub(super) struct Station {
    pub(super) p: [f32; 2],
    pub(super) y: f32,
    pub(super) d: [f32; 2],
    pub(super) tilt: f32,
    pub(super) lift: f32,
}

impl Station {
    pub(super) fn point(&self, offset: f32, up: f32) -> [f32; 3] {
        [
            self.p[0] - self.d[1] * offset,
            self.y + self.lift - offset * self.tilt + up,
            self.p[1] + self.d[0] * offset,
        ]
    }
}

#[derive(Deserialize, Clone, Copy)]
struct Slip {
    /// One-based index of the road joined.
    host: usize,
    s: f32,
    side: f32,
    way: f32,
    lane: f32,
    taper: f32,
    exit: bool,
}

#[derive(Deserialize)]
pub(super) struct Way {
    pub(super) id: String,
    pub(super) setback: [f32; 2],
    pub(super) length: f32,
    pub(super) max_grade: f32,
    pub(super) min_radius: Option<f32>,
    pub(super) stations: Vec<Station>,
    pub(super) slip: Option<Slip>,
    pub(super) branch: Option<Slip>,
}

/// The station `s` meters along the `index`th (one-based) road's axis.
pub(super) fn sample(project: &Project, index: usize, s: f32) -> Station {
    let body = format!(
        r#"
        local network = require("road/network")
        local ax = require("road/axis")
        local net = network.new(require("ops/mapctx")())
        local x = ax.sample(net.roads[{index}].axis, {s})
        return {{ p = x.p, y = x.y, d = x.d, tilt = x.tilt, lift = x.lift }}
        "#
    );
    serde_json::from_value(luau(project, &body)).unwrap()
}

#[derive(Deserialize)]
pub(super) struct Net {
    pub(super) roads: Vec<Way>,
    /// The degree of each intersection.
    pub(super) nodes: Vec<usize>,
    pub(super) warnings: Vec<String>,
}

/// The road network as the Luau generators see it.
pub(super) fn network(project: &Project) -> Net {
    serde_json::from_value(luau(
        project,
        r#"
        local network = require("road/network")
        local ax = require("road/axis")
        local util = require("road/util")
        local net = network.new(require("ops/mapctx")())
        local roads, nodes = {}, {}
        for _, road in net.roads do
            local radius = road.axis.min_radius
            local stations = {}
            for _, x in road.axis.stations do
                table.insert(stations, { p = x.p, y = x.y, d = x.d, tilt = x.tilt, lift = x.lift })
            end
            table.insert(roads, {
                id = road.id, setback = road.setback, length = road.axis.length,
                max_grade = ax.max_grade(road.axis),
                min_radius = if radius < math.huge then radius else nil,
                stations = stations, slip = road.slip, branch = road.branch,
            })
        end
        for _, id in net.order do table.insert(nodes, #net.nodes[id].legs) end
        return { roads = util.array(roads), nodes = util.array(nodes), warnings = util.array(net.warnings) }
        "#,
    ))
    .unwrap()
}

pub(super) fn shape(editor: &mut Editor, ops: Value) {
    let ops: Vec<shaping::ShapeOp> = serde_json::from_value(ops).unwrap();
    let commands = shaping::apply(&editor.project, &ops).unwrap();
    editor.apply(commands).unwrap();
}

pub(super) fn roads(ops: Value) -> Editor {
    let mut editor = Editor::new(Project::new("city")).unwrap();
    shape(&mut editor, ops);
    editor
}

/// A lane from the `lanes` the road generator publishes.
#[derive(serde::Deserialize)]
pub(super) struct Lane {
    pub(super) on: String,
    pub(super) points: Vec<[f32; 3]>,
    pub(super) next: Vec<usize>,
    pub(super) turn: Option<String>,
    pub(super) beside: Option<usize>,
    pub(super) leaves: Option<usize>,
}

pub(super) fn lanes(project: &Project) -> Vec<Lane> {
    let data = lower_data(project);
    serde_json::from_value(data.get("lanes").cloned().unwrap_or(json!([]))).unwrap()
}

pub(super) fn road(id: &str, points: Value) -> Value {
    json!({"op": "road", "id": id, "points": points})
}

#[test]
fn a_curve_eases_between_its_straights() {
    let made = luau(
        &Project::new("empty"),
        r#"
        local c = curve.new({ { 0, 0 }, { 100, 0 }, { 100, 100 } }, 30, 15)
        return { stations = c.stations, min_radius = c.min_radius }
        "#,
    );
    #[derive(Deserialize)]
    struct Curve {
        stations: Vec<Station>,
        min_radius: f32,
    }
    let axis: Curve = serde_json::from_value(made).unwrap();
    let end = axis.stations.last().unwrap();
    assert!((end.p[0] - 100.).abs() < 0.05 && (end.p[1] - 100.).abs() < 0.05);
    assert!(end.d[1] > 0.999);
    assert_eq!(axis.min_radius, 30.);
    // The clothoid corner meets the outgoing straight without a jog.
    assert!(
        axis.stations
            .iter()
            .filter(|s| s.p[1] > 50.)
            .all(|s| (s.p[0] - 100.).abs() < 0.05)
    );
    // Heading changes gradually everywhere.
    for w in axis.stations.windows(2) {
        let turn = draw::cross(w[0].d, w[1].d).abs();
        assert!(turn < 0.2, "{turn}");
    }
}

#[test]
fn crossing_roads_share_an_intersection() {
    let editor = roads(json!([
        road("a", json!([[-50, 0, 0], [50, 0, 0]])),
        road("b", json!([[0, 0, -50], [0, 0, 50]])),
    ]));
    let network = network(&editor.project);
    assert_eq!(network.roads.len(), 4);
    assert_eq!(network.nodes.len(), 5);
    assert!(network.nodes.iter().any(|&degree| degree == 4));
    assert!(network.warnings.is_empty(), "{:?}", network.warnings);
    // Street half width 5.4 plus a 5 m curb return.
    for r in &network.roads {
        let cut = r.setback[0].max(r.setback[1]);
        assert!((cut - 10.4).abs() < 0.01, "{cut}");
    }
    // Every way in turns three ways out.
    let lanes = lanes(&editor.project);
    assert_eq!(lanes.iter().filter(|l| l.next.len() == 3).count(), 4);
    assert!(!evaluate(&editor.project).unwrap().meshes.is_empty());
}

#[test]
fn a_high_road_passes_over() {
    let editor = roads(json!([
        road("a", json!([[-50, 0, 0], [50, 0, 0]])),
        road("b", json!([[0, 6, -50], [0, 6, 50]])),
    ]));
    assert_eq!(network(&editor.project).roads.len(), 2);
}

#[test]
fn roads_enclose_blocks() {
    let editor = roads(json!([
        road("n", json!([[-60, 0, -40], [60, 0, -40]])),
        road("s", json!([[-60, 0, 40], [60, 0, 40]])),
        road("w", json!([[-40, 0, -60], [-40, 0, 60]])),
        road("e", json!([[40, 0, -60], [40, 0, 60]])),
    ]));
    let blocks = luau(&editor.project, r#"return require("ops/net").blocks()"#);
    let blocks = blocks.as_array().unwrap();
    assert_eq!(blocks.len(), 1);
    // 80 m square less the half width and sidewalk of each side.
    let side = 80. - 2. * (5.4 + 2.5);
    assert!((blocks[0]["area_m2"].as_f64().unwrap() as f32 - side * side).abs() < 1.);
}

#[test]
fn a_building_has_floors_and_a_roof() {
    let mut editor = Editor::new(Project::new("b")).unwrap();
    let building = Entity::new(
        "tower",
        "tower",
        EntityKind::from_value(json!({"type": "building",
            "footprint": [[0, 0], [12, 0], [12, 6], [6, 6], [6, 12], [0, 12]],
            "facade": {"floors": 3}}))
        .unwrap(),
    );
    editor
        .apply(vec![Command::Put { entity: building }])
        .unwrap();
    let scene = evaluate(&editor.project).unwrap();
    assert!(scene.meshes.iter().all(|m| m.entity_id == "tower"));
    let top = scene
        .meshes
        .iter()
        .flat_map(|m| &m.positions)
        .map(|p| p[1])
        .fold(0., f32::max);
    assert!((top - (4. + 2. * 3.2 + 0.8)).abs() < 1e-3);
}

#[test]
fn a_roundabout_turns_traffic_one_way() {
    let editor = roads(json!([
        road("a", json!([[-60, 0, 0], [60, 0, 0]])),
        road("b", json!([[0, 0, -60], [0, 0, 60]])),
        {"op": "road_junction", "at": [0, 0], "control": "roundabout"},
    ]));
    let network = network(&editor.project);
    assert!(network.warnings.is_empty(), "{:?}", network.warnings);
    // Every path across turns the same way round the island.
    for lane in lanes(&editor.project).iter().filter(|l| l.turn.is_some()) {
        let inner = &lane.points[1..lane.points.len() - 1];
        for w in inner.windows(2) {
            assert!(
                w[0][0] * w[1][2] - w[0][2] * w[1][0] < 0.,
                "{:?}",
                lane.points
            );
        }
    }
    assert!(evaluate(&editor.project).is_ok());
}

#[test]
fn a_wide_roundabout_keeps_each_lane_on_its_circle_until_its_exit() {
    let editor = roads(json!([
        {"op": "road", "id": "a", "preset": "avenue", "points": [[-90, 0, 0], [90, 0, 0]]},
        {"op": "road", "id": "b", "preset": "avenue", "points": [[0, 0, -90], [0, 0, 90]]},
        {"op": "road_junction", "at": [0, 0], "control": "roundabout"},
    ]));
    let lanes = lanes(&editor.project);
    let radius = |p: &[f32; 3]| (p[0] * p[0] + p[2] * p[2]).sqrt();
    let heading = |a: &[f32; 3], b: &[f32; 3]| (b[2] - a[2]).atan2(b[0] - a[0]);
    let mut circles = std::collections::BTreeSet::new();
    let mut checked = 0;
    for lane in lanes
        .iter()
        .filter(|l| l.turn.is_some() && radius(&l.points[0]) < 30.)
    {
        let r: Vec<f32> = lane.points.iter().map(radius).collect();
        // The circle: the longest run of points at one radius.
        let (mut best, mut at, mut run) = (0, 0, 0);
        for i in 1..r.len() {
            run = if (r[i] - r[i - 1]).abs() < 1e-3 {
                run + 1
            } else {
                0
            };
            if run > best {
                (best, at) = (run, i);
            }
        }
        let (first, last) = (at - best, at);
        assert!(best >= 2, "no circle: {r:?}");
        circles.insert((r[first] * 10.).round() as i32);
        // Straight in to the circle, nowhere else at that radius, then out.
        assert!(
            r[..=first].windows(2).all(|w| w[1] <= w[0] + 1e-3),
            "in: {r:?}"
        );
        assert!(
            r[last..].windows(2).all(|w| w[1] >= w[0] - 1e-3),
            "out: {r:?}"
        );
        // A smooth way: no corner sharper than 25 degrees between steps.
        for w in lane.points.windows(3) {
            let turn = (heading(&w[1], &w[2]) - heading(&w[0], &w[1]) + std::f32::consts::PI)
                .rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            assert!(turn.abs() < 0.44, "corner of {turn} in {:?}", lane.points);
        }
        checked += 1;
    }
    assert!(checked >= 12, "{checked}");
    assert!(circles.len() >= 2, "one circle: {circles:?}");
}

#[test]
fn turn_lanes_take_the_turns() {
    let editor = roads(json!([
        {"op": "road", "id": "a", "preset": "boulevard", "points": [[-120, 0, 0], [120, 0, 0]]},
        {"op": "road", "id": "b", "preset": "boulevard", "points": [[0, 0, -120], [0, 0, 120]]},
        {"op": "road_junction", "at": [0, 0], "control": "signals"},
    ]));
    let lanes = lanes(&editor.project);
    let pockets: Vec<_> = lanes
        .iter()
        .filter(|l| l.turn.as_deref() == Some("left") && l.beside.is_some())
        .collect();
    assert_eq!(pockets.len(), 4);
    for pocket in pockets {
        assert!(!pocket.next.is_empty());
        assert!(
            pocket
                .next
                .iter()
                .all(|&n| lanes[n].turn.as_deref() == Some("left"))
        );
    }
    let data = lower_data(&editor.project);
    let signals = data["signals"].as_array().unwrap();
    assert_eq!(signals.len(), 1);
    let phases = signals[0]["phases"].as_array().unwrap();
    assert_eq!(
        [
            phases[0].as_array().unwrap().len(),
            phases[1].as_array().unwrap().len()
        ],
        [2, 2]
    );
}

#[test]
fn a_diamond_interchange_has_four_ramps() {
    let editor = roads(json!([
        {"op": "road", "id": "hw", "preset": "highway", "points": [[-300, 0, 0], [300, 0, 0]]},
        {"op": "road", "id": "over", "points": [[0, 7, -150], [0, 7, 150]]},
        {"op": "road_interchange", "id": "x", "highway": "hw-1", "cross": "over-1"},
        {"op": "terrain_create", "id": "land", "center": [0, -0.4, 0], "size": [600, 300], "spacing": 4},
        {"op": "road_conform", "terrain": "land"},
    ]));
    let network = network(&editor.project);
    assert!(network.warnings.is_empty(), "{:?}", network.warnings);
    let ramps: Vec<_> = network.roads.iter().filter(|r| r.slip.is_some()).collect();
    assert_eq!(ramps.len(), 4);
    assert_eq!(ramps.iter().filter(|r| r.slip.unwrap().exit).count(), 2);
    for ramp in ramps {
        // Down from the bridge to the highway.
        assert!((ramp.stations[0].y - 7.).abs() < 0.2);
        assert!(ramp.stations.last().unwrap().y.abs() < 0.2);
        assert!(ramp.max_grade < 0.12, "{}", ramp.max_grade);
    }
    assert!(
        lanes(&editor.project)
            .iter()
            .any(|l| l.on.starts_with('x') && l.beside.is_some())
    );
    assert!(evaluate(&editor.project).is_ok());
}

/// What each exit ramp's signs read, by ramp ID.
pub(super) fn destinations(project: &Project) -> std::collections::BTreeMap<String, String> {
    serde_json::from_value(luau(
        project,
        r#"
        local network = require("road/network")
        local dress = require("road/dress")
        local net = network.new(require("ops/mapctx")())
        local out = {}
        for _, road in net.roads do
            if road.branch or (road.slip and road.slip.exit) then
                out[road.id] = dress.destination(net, road)
            end
        end
        return out
        "#,
    ))
    .unwrap()
}

#[test]
fn exit_signs_name_where_the_exit_goes() {
    let mut editor = roads(json!([
        {"op": "road", "id": "hw", "preset": "highway", "points": [[-300, 0, 0], [300, 0, 0]]},
        {"op": "road", "id": "over", "name": "Mill Lane", "points": [[0, 7, -150], [0, 7, 150]]},
        {"op": "road_interchange", "id": "x", "highway": "hw-1", "cross": "over-1"},
    ]));
    let named = destinations(&editor.project);
    assert_eq!(named.len(), 2, "{named:?}");
    assert!(named.values().all(|d| d == "Mill Lane"), "{named:?}");
    assert!(evaluate(&editor.project).is_ok());
    // A ramp may say what it likes.
    let ramp = named.keys().next().unwrap().clone();
    let mut entity = editor.project.entities[&ramp].clone();
    let EntityKind::Custom { data, .. } = &mut entity.kind else {
        panic!("{ramp} is not a plugin kind");
    };
    data.get_mut("merge").unwrap()["sign"] = json!("Town Centre");
    editor.apply(vec![Command::Put { entity }]).unwrap();
    assert_eq!(destinations(&editor.project)[&ramp], "Town Centre");
    // Unnamed highways read their IDs.
    let editor = roads(json!([
        {"op": "road", "id": "a", "preset": "highway", "points": [[-450, 0, 0], [450, 0, 0]]},
        {"op": "road", "id": "b", "preset": "highway", "points": [[0, 7, -450], [0, 7, 450]]},
        {"op": "road_interchange", "id": "x", "kind": "cloverleaf", "highway": "a-1", "cross": "b-1"},
    ]));
    let named = destinations(&editor.project);
    assert_eq!(named.len(), 8);
    assert_eq!(named.values().filter(|d| *d == "a").count(), 4, "{named:?}");
    assert_eq!(named.values().filter(|d| *d == "b").count(), 4, "{named:?}");
}

#[test]
fn a_route_goes_round_a_hill() {
    let editor = roads(json!([
        {"op": "terrain_create", "id": "land", "center": [0, 0, 0], "size": [200, 200], "spacing": 4},
        {"op": "terrain_sculpt", "id": "land", "mode": "raise", "at": [0, 0], "radius": 50, "amount": 25},
        {"op": "road_route", "id": "pass", "terrain": "land", "from": [-90, 0], "to": [90, 0], "max_grade": 0.08},
    ]));
    let network = network(&editor.project);
    let road = &network.roads[0];
    assert!(road.length > 185., "{}", road.length);
    assert!(road.max_grade < 0.1, "{}", road.max_grade);
}

#[test]
fn markings_are_textures_not_geometry() {
    let editor = roads(json!([
        road("a", json!([[-60, 0, 0], [60, 0, 0]])),
        road("b", json!([[0, 0, -60], [0, 0, 60]])),
    ]));
    let meshes = evaluate(&editor.project).unwrap().meshes;
    // Nothing floats over the asphalt. Kerb chips stop well above this.
    for mesh in &meshes {
        for p in &mesh.positions {
            assert!(!(0.001..0.03).contains(&p[1]), "{p:?}");
        }
    }
    assert!(meshes.iter().any(|m| {
        m.material
            .as_deref()
            .is_some_and(|m| m.starts_with("surface:") && m.contains("\"marks\":[{"))
    }));
}

#[test]
fn a_banked_curve_raises_its_outside() {
    let editor = roads(json!([
        {"op": "road", "id": "race", "points": [[-80, 0, 0], [0, 0, 0], [0, 0, 80]],
         "profile": {"bank": 25, "sidewalk": 0}},
    ]));
    let length = network(&editor.project).roads[0].length;
    let middle = sample(&editor.project, 1, length / 2.);
    // This curve turns right, so the left edge is the high one.
    assert!(middle.point(-4., 0.)[1] > middle.point(4., 0.)[1] + 1.);
    assert!(middle.point(4., 0.)[1] > -0.5);
    assert!(sample(&editor.project, 1, 0.).tilt == 0.);
}

#[test]
fn stunts_and_dirt_roads_build() {
    let mut editor = roads(json!([
        {"op": "road", "id": "d", "preset": "dirt", "points": [[0, 0, 0], [60, 0, 0]]},
    ]));
    let pieces = [
        json!({"shape": "kicker", "width": 6, "length": 10, "height": 3}),
        json!({"shape": "loop", "width": 6, "radius": 8}),
        json!({"shape": "corkscrew", "width": 6, "length": 40, "radius": 5, "turns": 1}),
        json!({"shape": "half_pipe", "length": 20, "radius": 4, "flat": 6}),
    ];
    for (i, piece) in pieces.into_iter().enumerate() {
        let id = format!("s{i}");
        let entity = crate::Entity::new(
            id.clone(),
            "Stunt",
            EntityKind::from_value(json!({"type": "stunt", "piece": piece})).unwrap(),
        );
        editor.project.entities.insert(id, entity);
    }
    let meshes = evaluate(&editor.project).unwrap().meshes;
    for i in 0..4 {
        assert!(meshes.iter().any(|m| m.entity_id == format!("s{i}")));
    }
    let top = meshes
        .iter()
        .filter(|m| m.entity_id == "s1")
        .flat_map(|m| &m.positions)
        .map(|p| p[1])
        .fold(0., f32::max);
    assert!((top - 16.3).abs() < 0.5, "{top}");
}

#[test]
fn any_road_is_a_recipe_over_shared_materials() {
    let editor = roads(json!([
        {"op": "road", "id": "a", "preset": "boulevard", "points": [[-150, 0, 0], [150, 0, 0]]},
        {"op": "road", "id": "b", "preset": "cobble", "points": [[0, 0, -150], [0, 0, 150]]},
        {"op": "road", "id": "r", "preset": "rail", "points": [[-150, 0, 80], [-20, 0, 80]]},
        {"op": "road", "id": "x", "points": [[20, 0, 90], [150, 0, 90]], "profile": {"layers": [
            {"across": [-2, 2], "along": [10, 30], "every_across": [1, 0.3], "slant": 1,
             "color": "#ffcc00"},
            {"shape": "ellipse", "across": [-0.4, 0.4], "along": [-6, -5.2], "material": "#222222",
             "metallic": 1, "height": -0.01},
        ], "sweeps": [{"across": 6, "height": 1}]}},
    ]));
    let meshes = evaluate(&editor.project).unwrap().meshes;
    let mut pixels = std::collections::HashSet::new();
    let mut custom = false;
    for mesh in &meshes {
        let surface = crate::material::surface(&editor.project, mesh, std::path::Path::new("."));
        let Ok(Some(crate::material::Surface::Procedural(road))) = surface else {
            continue;
        };
        for slot in &road.slots {
            pixels.insert(slot.base.clone());
        }
        custom |= mesh.entity_id.starts_with('x') && road.slots.len() == 2;
        let p = road.sample([0.3, 12.]);
        assert!(p.color.iter().all(|c| c.is_finite() && *c >= 0.));
        assert!((p.normal.iter().map(|v| v * v).sum::<f32>() - 1.).abs() < 1e-3);
    }
    assert!(custom);
    // Only the materials' own few texels, however many roads.
    assert!(pixels.iter().map(Vec::len).sum::<usize>() < 4096);
}

#[test]
fn a_cloverleaf_joins_two_highways() {
    let editor = roads(json!([
        {"op": "road", "id": "a", "preset": "highway", "points": [[-450, 0, 0], [450, 0, 0]]},
        {"op": "road", "id": "b", "preset": "highway", "points": [[0, 7, -450], [0, 7, 450]]},
        {"op": "road_interchange", "id": "x", "kind": "cloverleaf", "highway": "a-1", "cross": "b-1"},
    ]));
    let network = network(&editor.project);
    assert!(network.warnings.is_empty(), "{:?}", network.warnings);
    let ramps: Vec<_> = network
        .roads
        .iter()
        .filter(|r| r.branch.is_some())
        .collect();
    assert_eq!(ramps.len(), 8);
    for ramp in ramps {
        let (off, on) = (ramp.branch.unwrap(), ramp.slip.unwrap());
        assert_ne!(off.host, on.host);
        assert!(ramp.max_grade < 0.12, "{}", ramp.max_grade);
    }
    let lanes = lanes(&editor.project);
    assert_eq!(
        lanes
            .iter()
            .filter(|l| l.leaves.is_some() && l.beside.is_some())
            .count(),
        8
    );
    assert!(evaluate(&editor.project).is_ok());
}

/// Whether segments `a`-`b` and `c`-`d` cross in plan.
pub(super) fn crosses(a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]) -> bool {
    let side = |p: [f32; 3], q: [f32; 3], r: [f32; 3]| {
        (q[0] - p[0]) * (r[2] - p[2]) - (q[2] - p[2]) * (r[0] - p[0])
    };
    side(a, b, c) * side(a, b, d) < 0. && side(c, d, a) * side(c, d, b) < 0.
}

#[test]
fn a_cloverleaf_loop_weaves_into_the_next_loops_exit() {
    let editor = roads(json!([
        {"op": "road", "id": "a", "preset": "highway", "points": [[-450, 0, 0], [450, 0, 0]]},
        {"op": "road", "id": "b", "preset": "highway", "points": [[0, 7, -450], [0, 7, 450]]},
        {"op": "road_interchange", "id": "x", "kind": "cloverleaf", "highway": "a-1", "cross": "b-1"},
    ]));
    let net = network(&editor.project);
    let lanes = lanes(&editor.project);
    let lane_of = |id: &str| lanes.iter().find(|l| l.on == id).unwrap();
    let ramps: Vec<_> = net.roads.iter().filter(|r| r.branch.is_some()).collect();
    let offset = |host: usize, s: f32, p: [f32; 3]| {
        let x = sample(&editor.project, host, s);
        (p[0] - x.p[0]) * -x.d[1] + (p[2] - x.p[1]) * x.d[0]
    };
    let mut weaves = 0;
    for joins in &ramps {
        let m = joins.slip.unwrap();
        // The next exit downstream on the same side of the same road.
        let Some(leaves) = ramps
            .iter()
            .filter(|r| {
                let b = r.branch.unwrap();
                b.host == m.host && b.side == m.side && (b.s - m.s) * m.side > 0.
            })
            .min_by(|a, b| {
                let d = |r: &&&Way| (r.branch.unwrap().s - m.s).abs();
                d(a).total_cmp(&d(b))
            })
        else {
            continue;
        };
        let b = leaves.branch.unwrap();
        let length = (b.s - m.s).abs();
        // Clear of the crossing road, and long enough to change lanes in.
        assert!(length > 100., "{}: weave of {length} m", joins.id);
        // One lane all the way: never narrower than a full lane, and the two
        // ramps' lanes overlap for no more than a taper.
        let width = |u: f32, lane: f32, taper: f32| 1. - ((u - lane) / taper).clamp(0., 1.);
        let mut overlap = 0.;
        for k in 0..=200 {
            let u = length * k as f32 / 200.;
            let (a, c) = (
                width(u, m.lane, m.taper),
                width(length - u, b.lane, b.taper),
            );
            assert!(
                a.max(c) > 0.999,
                "{}: lane narrows to {} at {u} m",
                joins.id,
                a.max(c)
            );
            if a > 1e-3 && c > 1e-3 {
                overlap += length / 200.;
            }
        }
        assert!(overlap <= 2., "{}: lanes overlap for {overlap} m", joins.id);
        // The loop's lane ends and the exit's starts the same way out.
        let into = lane_of(&joins.id);
        let out = lane_of(&leaves.id);
        let (end, start) = (*into.points.last().unwrap(), out.points[0]);
        let (o1, o2) = (offset(m.host, m.s, end), offset(b.host, b.s, start));
        assert!(
            (o1 - o2).abs() < 0.05,
            "{}: offsets {o1} and {o2}",
            joins.id
        );
        assert!(o1 * m.side > 12., "{}: {o1} m out", joins.id);
        // Neither ramp's lane crosses the other's, or the road's at its height.
        let host = &net.roads[m.host - 1];
        let near = |u: &[[f32; 3]], v: &[[f32; 3]]| (u[0][1] - v[0][1]).abs() < 1.;
        for (name, ramp) in [(&joins.id, into), (&leaves.id, out)] {
            for u in ramp.points.windows(2) {
                let mut others = lanes.iter().filter(|l| l.on == host.id).chain([into, out]);
                assert!(
                    !others.any(|l| !std::ptr::eq(l, ramp)
                        && l.points
                            .windows(2)
                            .any(|v| near(u, v) && crosses(u[0], u[1], v[0], v[1]))),
                    "{name}'s lane crosses another"
                );
            }
        }
        weaves += 1;
    }
    assert_eq!(weaves, 4);
}

#[test]
fn short_stubs_and_wide_roundabouts_hold_together() {
    let editor = roads(json!([
        {"op": "road", "id": "a", "preset": "avenue", "points": [[-80, 0, 0], [80, 0, 0]]},
        {"op": "road", "id": "b", "points": [[0, 0, -4], [0, 0, 80]]},
        {"op": "road", "id": "c", "preset": "avenue", "points": [[-80, 0, 200], [80, 0, 200]]},
        {"op": "road", "id": "d", "preset": "avenue", "points": [[0, 0, 120], [0, 0, 280]]},
        {"op": "road_junction", "at": [0, 200], "control": "roundabout"},
    ]));
    let scene = evaluate(&editor.project).unwrap();
    assert!(
        scene
            .meshes
            .iter()
            .all(|m| m.positions.iter().flatten().all(|v| v.is_finite()))
    );
    let radii: std::collections::BTreeSet<i32> = lanes(&editor.project)
        .iter()
        .filter(|l| l.turn.is_some() && l.points.len() > 4)
        .map(|l| {
            let p = l.points[l.points.len() / 2];
            (p[0].hypot(p[2] - 200.) * 2.).round() as i32
        })
        .filter(|r| *r < 80)
        .collect();
    assert!(radii.len() >= 2, "{radii:?}");
}

#[test]
fn a_ramp_pushes_the_sidewalk_aside() {
    let editor = roads(json!([
        {"op": "road", "id": "a", "preset": "street", "points": [[-250, 0, 0], [250, 0, 0]]},
        {"op": "road", "id": "b", "points": [[0, 6, -150], [0, 6, 150]]},
        {"op": "road_interchange", "id": "x", "highway": "a-1", "cross": "b-1"},
    ]));
    let network = network(&editor.project);
    assert!(network.warnings.is_empty(), "{:?}", network.warnings);
    let host = network.roads.iter().position(|r| r.id == "a-1").unwrap();
    let slip = network
        .roads
        .iter()
        .filter_map(|r| r.slip)
        .find(|s| s.host == host + 1)
        .unwrap();
    // Alongside the lane, no raised paving lies where cars now drive.
    let along = sample(&editor.project, host + 1, slip.s + slip.way * 30.);
    let lane = along.point(slip.side * (5.4 + 2.), 0.);
    let scene = evaluate(&editor.project).unwrap();
    for mesh in scene
        .meshes
        .iter()
        .filter(|m| m.entity_id.starts_with("a-1"))
    {
        for p in &mesh.positions {
            let near = (p[0] - lane[0]).abs() < 1.5 && (p[2] - lane[2]).abs() < 1.;
            assert!(!(near && p[1] > 0.05), "{p:?}");
        }
    }
}

#[test]
fn raised_roads_get_barriers_and_piers_clear_of_roads_below() {
    let editor = roads(json!([
        {"op": "road", "id": "low", "points": [[-100, 0, 0], [100, 0, 0]]},
        {"op": "road", "id": "high", "preset": "highway", "points": [[0, 8, -100], [0, 8, 100]]},
    ]));
    let (lowered, warnings) = lower(&editor.project);
    // The built-in barrier, piers and lamps are defaults, not stand-ins.
    assert!(warnings.is_empty(), "{warnings:?}");
    // Concrete reaching near the ground from the high road stays off the low one.
    let scene = evaluate(&editor.project).unwrap();
    assert!(lowered.entities.keys().any(|id| id.starts_with("high-1#")));
    for mesh in scene
        .meshes
        .iter()
        .filter(|m| m.entity_id.starts_with("high"))
    {
        for p in &mesh.positions {
            assert!(!(p[1] < 5. && p[2].abs() < 7. && p[0].abs() < 8.), "{p:?}");
        }
    }
}

#[test]
fn a_prop_takes_a_model_or_is_left_out() {
    let off = json!({"off": true});
    let editor = roads(json!([
        {"op": "road", "id": "a", "points": [[-80, 0, 0], [80, 0, 0]], "profile": {"props": {
            "lamp": {"prefab": "post"}, "bin": off, "hydrant": off, "speed_sign": off}}},
    ]));
    let (_, warnings) = lower(&editor.project);
    // The named group does not exist yet, and nothing stands in for the rest.
    assert!(
        warnings.iter().any(|w| w.contains("no group named `post`")),
        "{warnings:?}"
    );
    assert!(
        !warnings.iter().any(|w| w.starts_with("placeholder")),
        "{warnings:?}"
    );
}

#[test]
fn roads_light_drop_their_curbs_and_take_listed_props() {
    let editor = roads(json!([
        {"op": "road", "id": "a", "preset": "avenue", "points": [[-90, 0, 0], [90, 0, 0]], "profile": {
            "props": {"parked_car": {}, "cone": {"along": [10, 30]}}}},
        {"op": "road", "id": "b", "points": [[0, 0, -90], [0, 0, 90]]},
        {"op": "road", "id": "d", "preset": "dirt", "points": [[-90, 0, 200], [90, 0, 200]]},
    ]));
    let (lowered, warnings) = lower(&editor.project);
    assert!(warnings.is_empty(), "{warnings:?}");
    let lights = lowered
        .entities
        .values()
        .filter(|e| matches!(e.kind, EntityKind::Light { .. }))
        .count();
    assert!(lights > 8, "{lights}");
    // A curb corner sits low where a crosswalk meets it.
    let scene = evaluate(&editor.project).unwrap();
    assert!(scene.meshes.iter().any(|m| {
        m.entity_id.starts_with("b-1") && m.positions.iter().any(|p| (0.035..0.08).contains(&p[1]))
    }));
    let dark = roads(json!([
        {"op": "road", "id": "a", "points": [[-90, 0, 0], [90, 0, 0]], "profile": {"lamp_light": 0}},
    ]));
    assert!(
        !lower(&dark.project)
            .0
            .entities
            .values()
            .any(|e| matches!(e.kind, EntityKind::Light { .. }))
    );
}

#[test]
fn a_lit_and_furnished_city_exports() {
    let editor = roads(json!([
        {"op": "road", "id": "a", "points": [[-90, 0, 0], [90, 0, 0]]},
        {"op": "road", "id": "b", "points": [[0, 0, -90], [0, 0, 90]]},
    ]));
    let dir = std::env::temp_dir().join(format!("mapper-city-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let result = crate::export::export_project(&editor.project, &dir, &dir.join("city.bsn"));
    std::fs::remove_dir_all(&dir).unwrap();
    result.unwrap();
}

#[test]
fn a_draped_road_can_hold_a_gentle_grade() {
    let points = json!([[-90, 0, 0], [-30, 0, 0], [0, 0, 5], [30, 0, 0], [90, 0, 0]]);
    let grade = |limit: Value| {
        let editor = roads(json!([
            {"op": "terrain_create", "id": "land", "center": [0, 0, 0], "size": [200, 200], "spacing": 4},
            {"op": "terrain_sculpt", "id": "land", "mode": "raise", "at": [0, 0], "radius": 60, "amount": 20},
            {"op": "road", "id": "a", "drape": true, "max_grade": limit, "points": points},
        ]));
        network(&editor.project).roads[0].max_grade
    };
    assert!(grade(Value::Null) > 0.2);
    assert!(grade(json!(0.08)) < 0.1, "{}", grade(json!(0.08)));
}

#[test]
fn districts_fill_blocks_and_refill_replaces_them() {
    let grid: Vec<Value> = [-50, 50]
        .iter()
        .flat_map(|&v| {
            [
                json!({"op": "road", "id": format!("x{v}"), "points": [[-80, 0, v], [80, 0, v]]}),
                json!({"op": "road", "id": format!("z{v}"), "points": [[v, 0, -80], [v, 0, 80]]}),
            ]
        })
        .collect();
    let mut editor = roads(Value::Array(grid));
    for district in [
        "downtown",
        "midtown",
        "houses",
        "industrial",
        "park",
        "parking",
    ] {
        let commands = crate::shaping::apply(
            &editor.project,
            &serde_json::from_value::<Vec<_>>(json!([
                {"op": "city_fill", "id": "d", "district": district, "lit": 0.4, "seed": 3}
            ]))
            .unwrap(),
        )
        .unwrap();
        editor.apply(commands).unwrap();
        let buildings: Vec<_> = editor
            .project
            .entities
            .values()
            .filter(|e| crate::generate::tag(&e.kind) == "building")
            .collect();
        assert_eq!(
            buildings.is_empty(),
            district.starts_with("park"),
            "{district}"
        );
        let (lowered, warnings) = lower(&editor.project);
        assert!(warnings.is_empty(), "{district}: {warnings:?}");
        crate::geometry::evaluate(&lowered).unwrap();
    }
}

#[test]
fn a_deep_road_tunnels_and_a_river_is_cut_and_bridged() {
    let editor = roads(json!([
        {"op": "terrain_create", "id": "land", "center": [0, 0, 0], "size": [240, 200], "spacing": 4},
        {"op": "terrain_sculpt", "id": "land", "mode": "raise", "at": [0, 0], "radius": 60, "amount": 24},
        {"op": "river", "id": "water", "terrain": "land", "width": 14, "depth": 3,
            "points": [[80, -1, -95], [80, -1, 95]]},
        {"op": "road", "id": "a", "points": [[-110, 0, 0], [60, 0, 0], [80, 4, 0], [100, 4, 0]]},
        {"op": "road_conform", "terrain": "land"},
    ]));
    let crate::EntityKind::Terrain { holes, heights, .. } = &editor.project.entities["land"].kind
    else {
        panic!("not a terrain");
    };
    assert!(!holes.is_empty(), "no mouths");
    assert!(heights.iter().any(|h| *h < -2.), "no river bed");
    // The hill over the middle of the tunnel is untouched.
    assert!(heights.iter().any(|h| *h > 20.));
    let (lowered, warnings) = lower(&editor.project);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(lowered.entities.values().any(|e| matches!(
        &e.kind,
        crate::EntityKind::MeshPatch { material: Some(m), .. } if m == "glow:#ffdca0"
    )));
    crate::geometry::evaluate(&lowered).unwrap();
}

#[test]
fn an_interior_is_walkable_and_a_blocked_room_is_reported() {
    let mut editor = Editor::new(Project::new("t")).unwrap();
    let house = |interior: Value| {
        serde_json::from_value::<crate::Command>(json!({"command": "put", "entity": {
            "id": "h", "name": "h", "revision": 0,
            "transform": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
            "kind": {"type": "building", "interior": interior,
                "footprint": [[-8, -7], [8, -7], [8, 7], [-8, 7]],
                "facade": {"floors": 3, "shopfront": false}}}}))
        .unwrap()
    };
    editor.apply(vec![house(json!({}))]).unwrap();
    let (lowered, warnings) = lower(&editor.project);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(lowered.entities.contains_key("h#lamp2"));
    crate::geometry::evaluate(&lowered).unwrap();
    // The written-out plan builds the same and can be edited.
    let ops = serde_json::from_value::<Vec<_>>(json!([{"op": "building_interior", "id": "h"}]));
    let commands = crate::shaping::apply(&editor.project, &ops.unwrap()).unwrap();
    editor.apply(commands).unwrap();
    assert!(lower(&editor.project).1.is_empty());
    // A wall with no door cuts the back off.
    editor
        .apply(vec![house(json!({"plans": [{
            "walls": [{"from": [0.25, 5], "to": [15.75, 5]}],
            "rooms": [[8, 2], [8, 9]]}]}))])
        .unwrap();
    let warnings = lower(&editor.project).1;
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("[8.0, 9.0] cannot be walked to")),
        "{warnings:?}"
    );
    assert!(warnings.iter().any(|w| w.contains("no stair")));
}

#[test]
fn setbacks_bands_slots_and_mansards_shape_a_building() {
    let mut editor = Editor::new(Project::new("t")).unwrap();
    let put = |value: Value| {
        serde_json::from_value::<crate::Command>(json!({"command": "put", "entity": value}))
            .unwrap()
    };
    let unit = json!({"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]});
    editor
        .apply(vec![
            put(
                json!({"id": "rail", "name": "rail", "revision": 0, "group": "rail",
                "transform": unit.clone(),
                "kind": {"type": "brush", "operation": "add", "size": [1, 1, 0.5]}}),
            ),
            put(
                json!({"id": "t", "name": "t", "revision": 0, "transform": unit,
                "kind": {"type": "building",
                    // An L, which gable and hip cannot cover.
                    "footprint": [[0, 0], [20, 0], [20, 10], [10, 10], [10, 20], [0, 20]],
                    "facade": {"floors": 8, "roof_shape": "mansard", "pilasters": 0.3,
                        "setbacks": [{"floor": 5, "inset": 2}],
                        "bands": [{"from": 7, "wall": "#102030"}],
                        "slots": {"balcony": {"prefab": "rail", "every": 2, "floors": [1, 2]},
                            "door": {"prefab": "rail"}}}}}),
            ),
        ])
        .unwrap();
    let (lowered, warnings) = lower(&editor.project);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(lowered.entities.contains_key("t#door/rail"));
    assert!(lowered.entities.keys().any(|id| id.starts_with("t#b0-")));
    let top =
        |m: &crate::geometry::EvaluatedMesh| m.positions.iter().map(|p| p[1]).fold(0., f32::max);
    let scene = crate::geometry::evaluate(&lowered).unwrap();
    // Four metres of ground floor, seven more floors, and the roof.
    let highest = scene.meshes.iter().map(top).fold(0., f32::max);
    assert!((highest - (4. + 7. * 3.2 + 2.)).abs() < 0.1, "{highest}");
}

#[test]
fn a_script_builds_with_the_same_primitives_and_is_boxed_in() {
    let mut editor = Editor::new(Project::new("t")).unwrap();
    let terrace = "for i = 1, args.count do
        map.put({id = `{args.id}-{i}`, transform = {translation = {i * 9, 0, 0}},
                 kind = {type = 'building', footprint = {{0, 0}, {8, 0}, {8, 8}, {0, 8}}}})
    end";
    let apply = |project: &Project, source: &str| {
        let ops = serde_json::from_value::<Vec<_>>(json!([
            {"op": "script", "source": source, "args": {"id": "row", "count": 3}, "seed": 4}
        ]))
        .unwrap();
        crate::shaping::apply(project, &ops)
    };
    let commands = apply(&editor.project, terrace).unwrap();
    assert_eq!(commands.len(), 3);
    editor.apply(commands).unwrap();
    assert!(
        lower(&editor.project).1.is_empty(),
        "{:?}",
        lower(&editor.project).1
    );
    // Running it again changes nothing, and it can take things away.
    assert!(apply(&editor.project, terrace).unwrap().is_empty());
    let removed = apply(&editor.project, "map.delete(map.list('building')[1].id)").unwrap();
    assert!(matches!(removed[..], [crate::Command::Delete { .. }]));
    let ops = "map.shape({op = 'road', id = 'r', points = {{0, 0, -20}, {40, 0, -20}}})";
    assert!(!apply(&editor.project, ops).unwrap().is_empty());
    for escape in [
        "io.open('/etc/passwd')",
        "os.execute('true')",
        "require('x')",
        "while true do end",
        "map.shape({op = 'script', source = ''})",
    ] {
        assert!(apply(&editor.project, escape).is_err(), "{escape}");
    }
}

/// The `city` plugin's schemas and `validate.luau` refuse what the old typed
/// kinds refused, and reading fills in their defaults.
#[test]
fn plugin_kinds_are_checked_and_filled_in() {
    let put = |kind: Value| {
        let mut editor = Editor::new(Project::new("v")).unwrap();
        let entity = Entity::new("e", "e", EntityKind::from_value(kind)?);
        editor
            .apply(vec![Command::Put { entity }])
            .map_err(|e| serde_json::Error::io(std::io::Error::other(e.to_string())))
    };
    let road = |profile: Value, extra: Value| {
        let mut kind =
            json!({"type": "road", "from": "a", "to": "b", "radius": 30, "profile": profile});
        kind.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        kind
    };
    let good = [
        road(json!({}), json!({})),
        json!({"type": "road_node", "control": "roundabout", "island_radius": 10}),
        json!({"type": "building", "footprint": [[0, 0], [9, 0], [9, 9]], "interior": {}}),
        json!({"type": "ground", "outline": [[0, 0, 0], [9, 0, 0], [9, 0, 9]], "trees": 0}),
        json!({"type": "stunt", "piece": {"shape": "corkscrew", "width": 6, "length": 40, "radius": 5, "turns": -1}}),
    ];
    for kind in good {
        assert!(put(kind.clone()).is_ok(), "{kind}");
    }
    let bad = [
        road(json!({"lane_width": 20}), json!({})),
        road(json!({"lanes_forward": 7, "lanes_back": 6}), json!({})),
        road(json!({"lanes_forward": 0, "lanes_back": 0}), json!({})),
        road(json!({"props": {"spaceship": {}}}), json!({})),
        road(json!({"unknown": 1}), json!({})),
        road(json!({"layers": [{"shape": "triangle"}]}), json!({})),
        road(json!({"layers": [{"every_along": [2, 3]}]}), json!({})),
        road(
            json!({"sweeps": [{"height": 0.2, "bottom": 0.5}]}),
            json!({}),
        ),
        road(json!({}), json!({"radius": 0.1})),
        road(json!({}), json!({"spiral": null})),
        road(json!({}), json!({"furniture": [{"spacing": 5}]})),
        road(
            json!({}),
            json!({"furniture": [{"spacing": 0.1, "prefab": "lamp"}]}),
        ),
        road(
            json!({}),
            json!({"merge": {"at": [0, 0, 0], "lane": 10, "taper": 0}}),
        ),
        json!({"type": "road", "from": "a", "to": "b", "radius": 30}),
        json!({"type": "road_node", "island_radius": 1}),
        json!({"type": "road_node", "control": "lights"}),
        json!({"type": "building", "footprint": [[0, 0], [9, 0]]}),
        json!({"type": "building", "footprint": [[0, 0], [9, 0], [9, 9]], "facade": {"floors": 0}}),
        json!({"type": "building", "footprint": [[0, 0], [9, 0], [9, 9]], "facade": {"slots": {"attic": {}}}}),
        json!({"type": "building", "footprint": [[0, 0], [9, 0], [9, 9]],
               "interior": {"plans": [{"rooms": [[20000, 0]]}]}}),
        json!({"type": "ground", "outline": [[0, 0, 0], [9, 0, 0], [9, 0, 9]], "trees": 1}),
        json!({"type": "ground", "outline": [[0, 0, 0], [9, 0, 0], [9, 0, 9]], "cars": 2}),
        json!({"type": "stunt", "piece": {"shape": "loop", "width": 6, "radius": 0.1}}),
        json!({"type": "stunt", "piece": {"shape": "corkscrew", "width": 6, "length": 40, "radius": 5, "turns": 0.1}}),
        json!({"type": "stunt", "piece": {"shape": "kicker", "width": 6}}),
        json!({"type": "stunt", "piece": {"shape": "ramp", "width": 6}}),
    ];
    for kind in bad {
        assert!(put(kind.clone()).is_err(), "{kind}");
    }
    let EntityKind::Custom { data, .. } =
        EntityKind::from_value(json!({"type": "building", "footprint": [[0, 0], [9, 0], [9, 9]]}))
            .unwrap()
    else {
        unreachable!()
    };
    assert_eq!(data["facade"]["floors"], 4);
    assert_eq!(data["facade"]["slots"], json!({}));
    assert!(data.get("interior").is_none());
    let EntityKind::Custom { data, .. } = EntityKind::from_value(
        json!({"type": "stunt", "piece": {"shape": "loop", "width": 6, "radius": 8}}),
    )
    .unwrap() else {
        unreachable!()
    };
    assert_eq!(data["piece"]["material"], "#c8553d");
    assert!(data["piece"]["shift"].is_null());
}

/// A 240 m hilly terrain and four sloping roads round one block.
pub(super) fn hill_block() -> Editor {
    let y = |x: f64, z: f64| 0.04 * x + 0.02 * z;
    let line = |id: &str, from: [f64; 2], to: [f64; 2]| {
        json!({"op": "road", "id": id, "points": [
            [from[0], y(from[0], from[1]), from[1]], [to[0], y(to[0], to[1]), to[1]]]})
    };
    roads(json!([
        {"op": "terrain_create", "id": "land", "center": [0, 0, 0], "size": [240, 240], "spacing": 4},
        {"op": "terrain_noise", "id": "land", "amount": 9, "feature": 70, "seed": 3},
        line("n", [-100., -50.], [100., -50.]),
        line("s", [-100., 50.], [100., 50.]),
        line("w", [-50., -100.], [-50., 100.]),
        line("e", [50., -100.], [50., 100.]),
        {"op": "road_conform", "terrain": "land"},
    ]))
}

#[test]
fn city_fill_sinks_the_terrain_and_seats_buildings_on_the_lowest_ground() {
    let mut editor = hill_block();
    shape(
        &mut editor,
        json!([{"op": "city_fill", "id": "m", "district": "houses", "seed": 4}]),
    );
    let checked = luau(
        &editor.project,
        r#"
        local function surface(o, x, z)
            local a = o[1]
            for i = 2, #o - 1 do
                local b, c = o[i], o[i + 1]
                local det = (b[3] - c[3]) * (a[1] - c[1]) + (c[1] - b[1]) * (a[3] - c[3])
                local u = ((b[3] - c[3]) * (x - c[1]) + (c[1] - b[1]) * (z - c[3])) / det
                local w = ((c[3] - a[3]) * (x - c[1]) + (a[1] - c[1]) * (z - c[3])) / det
                local t = 1 - u - w
                if u >= -1e-4 and w >= -1e-4 and t >= -1e-4 then return u * a[2] + w * b[2] + t * c[2] end
            end
        end
        local worst, floating, buildings, grounds = -1e9, -1e9, 0, 0
        local block = map.get("m-1").kind.outline
        for _, e in map.list("ground") do
            grounds += 1
            for _, p in e.kind.outline do
                worst = math.max(worst, terrain.ground(p[1], p[3]) - surface(e.kind.outline, p[1], p[3]))
            end
        end
        for _, e in map.list("building") do
            buildings += 1
            for _, p in e.kind.footprint do
                local at = surface(block, p[1], p[2])
                if at then floating = math.max(floating, e.transform.translation[2] - at) end
            end
        end
        return { worst = worst, floating = floating, buildings = buildings, grounds = grounds }
        "#,
    );
    assert!(checked["buildings"].as_u64().unwrap() > 3, "{checked}");
    // Terrain sits at least 0.3 m under every ground, and no building hovers.
    assert!(checked["worst"].as_f64().unwrap() < -0.3, "{checked}");
    assert!(checked["floating"].as_f64().unwrap() < 0.05, "{checked}");
    // Without sinking, the same hills poke through the ground.
    let mut raw = hill_block();
    shape(
        &mut raw,
        json!([{"op": "city_fill", "id": "m", "district": "houses", "seed": 4, "level": false}]),
    );
    let poke = luau(
        &raw.project,
        r#"
        local worst = -1e9
        for _, e in map.list("ground") do
            for _, p in e.kind.outline do worst = math.max(worst, terrain.ground(p[1], p[3]) - p[2]) end
        end
        return worst
        "#,
    );
    assert!(poke.as_f64().unwrap() > 0.3, "{poke}");
}

/// The `roads` report the way `plugin_report` runs it.
pub(super) fn roads_report(project: &Project) -> Value {
    let report = builtin_reports()
        .iter()
        .find(|r| r.decl.id == "roads")
        .unwrap();
    crate::script::run_report(project, &report.source, &report.modules, &json!({})).unwrap()
}

pub(super) fn warnings_of(report: &Value) -> Vec<String> {
    report["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w.as_str().unwrap().to_string())
        .collect()
}

#[test]
fn a_low_crossing_is_reported_but_bridges_and_junctions_are_not() {
    let crossing = |gap: f64| {
        roads(json!([
            road("a", json!([[-80, 0, 0], [80, 0, 0]])),
            road("b", json!([[0, gap, -80], [0, gap, 80]])),
        ]))
    };
    let low = warnings_of(&roads_report(&crossing(4.).project));
    assert!(
        low.iter().any(|w| w.contains("pass over each other")),
        "{low:?}"
    );
    for gap in [0., 9.] {
        let other = warnings_of(&roads_report(&crossing(gap).project));
        assert!(
            !other.iter().any(|w| w.contains("pass over each other")),
            "{gap}: {other:?}"
        );
    }
}

#[test]
fn a_road_grid_follows_the_hills_and_makes_one_network() {
    let mut editor = Editor::new(Project::new("grid")).unwrap();
    shape(
        &mut editor,
        json!([
            {"op": "terrain_create", "id": "land", "center": [0, 0, 0], "size": [520, 520], "spacing": 4},
            {"op": "terrain_noise", "id": "land", "amount": 18, "feature": 150, "seed": 11},
            {"op": "road_grid", "id": "g", "lines": [4, 4], "spacing": 90, "terrain": "land",
             "max_grade": 0.08, "main_x": [-45], "junction": "signals"},
        ]),
    );
    let report = roads_report(&editor.project);
    // Three blocks each way, every crossing an intersection, and nothing
    // steeper than asked.
    assert_eq!(report["blocks"].as_array().unwrap().len(), 9, "{report}");
    let steepest = report["roads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["max_grade_percent"].as_f64().unwrap())
        .fold(0., f64::max);
    assert!(steepest <= 8.0, "{steepest}% on {report}");
    let controlled = luau(
        &editor.project,
        r#"local n = 0 for _, e in map.list("road_node") do if e.kind.control == "signals" then n += 1 end end return n"#,
    );
    let controlled = controlled.as_u64().unwrap();
    assert_eq!(controlled, 4, "interior crossings only");
    assert!(
        warnings_of(&report).is_empty(),
        "{:?}",
        warnings_of(&report)
    );
}

#[test]
fn a_diamond_interchange_fits_its_roads_without_being_told() {
    let editor = roads(json!([
        {"op": "road", "id": "hw", "preset": "highway", "points": [[-300, 8, 0], [300, 8, 0]]},
        {"op": "road", "id": "over", "points": [[0, 0, -70], [0, 0, 70]]},
        {"op": "road_interchange", "id": "ic", "highway": "hw-1", "cross": "over-1"},
    ]));
    let report = roads_report(&editor.project);
    assert_eq!(warnings_of(&report), Vec::<String>::new(), "{report}");
    let ramps = luau(
        &editor.project,
        r#"local n = 0 for _, e in map.list("road") do if e.id:find("^ic") then n += 1 end end return n"#,
    );
    assert_eq!(ramps.as_u64().unwrap(), 4);
    // Too little cross road is refused, with what to do about it.
    let short = roads(json!([
        {"op": "road", "id": "hw", "preset": "highway", "points": [[-300, 8, 0], [300, 8, 0]]},
        {"op": "road", "id": "over", "points": [[0, 0, -30], [0, 0, 30]]},
    ]));
    let commands = shaping::apply(
        &short.project,
        &serde_json::from_value::<Vec<shaping::ShapeOp>>(json!([
            {"op": "road_interchange", "id": "ic", "highway": "hw-1", "cross": "over-1"}
        ]))
        .unwrap(),
    );
    assert!(commands.unwrap_err().to_string().contains("extend it"));
}

#[test]
fn a_city_grid_builds_a_whole_hilly_town_in_one_op() {
    let mut editor = Editor::new(Project::new("town")).unwrap();
    shape(
        &mut editor,
        json!([
            {"op": "terrain_create", "id": "land", "center": [0, 0, 0], "size": [440, 440], "spacing": 4},
            {"op": "terrain_noise", "id": "land", "amount": 16, "feature": 140, "seed": 5},
            {"op": "city_grid", "id": "town", "terrain": "land", "lines": [4, 4], "spacing": 80,
             "max_grade": 0.08, "main_x": [-40], "junction": "signals", "seed": 2, "lit": 0.4},
        ]),
    );
    let report = roads_report(&editor.project);
    assert_eq!(report["blocks"].as_array().unwrap().len(), 9);
    assert!(
        warnings_of(&report).is_empty(),
        "{:?}",
        warnings_of(&report)
    );
    let built = luau(
        &editor.project,
        r#"
        local groups, buildings = {}, 0
        for _, e in map.list("building") do buildings += 1 groups[e.group] = true end
        local n = 0 for _ in groups do n += 1 end
        local worst = -1e9
        for _, e in map.list("ground") do
            for _, p in e.kind.outline do worst = math.max(worst, terrain.ground(p[1], p[3]) - p[2]) end
        end
        return { buildings = buildings, groups = n, worst = worst }
        "#,
    );
    assert!(built["buildings"].as_u64().unwrap() > 40, "{built}");
    assert!(built["groups"].as_u64().unwrap() >= 5, "{built}");
    // Not one ground has the terrain showing through it.
    assert!(built["worst"].as_f64().unwrap() < 0., "{built}");
}
