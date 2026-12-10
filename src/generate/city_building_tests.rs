//! Buildings of the `city` plugin: pitched roofs and interiors on any
//! footprint, interiors with setbacks, furniture by room use, and garages.
#[allow(unused_imports)]
use super::city_tests::*;
use crate::{
    Command, Detail, Editor, Entity, EntityKind, Project, generate::lower, geometry::evaluate,
};
use serde_json::{Value, json};

/// Materials of the inside of a building (lib/interior/consts.luau).
const FLOOR: &str = "#8a7a66";
const PLASTER: &str = "#d9d5cb";
const STEP: &str = "#77726a";
const WOOD: &str = "#8c6a48";

/// An L, 20 m each way and 10 m deep in each arm.
const L: [[f32; 2]; 6] = [
    [0., 0.],
    [20., 0.],
    [20., 10.],
    [10., 10.],
    [10., 20.],
    [0., 20.],
];

fn put(kind: Value) -> Editor {
    let mut editor = Editor::new(Project::new("b")).unwrap();
    let entity = Entity::new("b", "b", EntityKind::from_value(kind).unwrap());
    editor.apply(vec![Command::Put { entity }]).unwrap();
    editor
}

/// The near (or every-distance) triangles drawn in `material`.
fn triangles(project: &Project, material: &str) -> Vec<[[f32; 3]; 3]> {
    let mut out = Vec::new();
    for e in project.entities.values() {
        if let EntityKind::MeshPatch {
            vertices,
            indices,
            material: Some(m),
            detail,
            ..
        } = &e.kind
        {
            if m != material || *detail == Detail::Far {
                continue;
            }
            for t in indices.chunks(3) {
                out.push([0, 1, 2].map(|k| vertices[t[k] as usize]));
            }
        }
    }
    out
}

fn plan_area(t: &[[f32; 3]; 3]) -> f32 {
    let [a, b, c] = *t;
    ((b[0] - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (b[2] - a[2])).abs() / 2.
}

/// Builds an L with a pitched roof in its own color, and gives the plan
/// area its roof covers and its highest point.
fn l_roof(shape: &str) -> (f32, f32) {
    let editor = put(json!({"type": "building", "footprint": L,
        "facade": {"floors": 2, "roof_shape": shape, "roof": "#123456", "weather": 0}}));
    let (lowered, warnings) = lower(&editor.project);
    assert!(warnings.is_empty(), "{warnings:?}");
    evaluate(&lowered).unwrap();
    let roof = triangles(&lowered, "#123456");
    let area = roof.iter().map(plan_area).sum();
    let top = roof.iter().flatten().map(|p| p[1]).fold(0., f32::max);
    (area, top)
}

#[test]
fn hip_and_gable_roofs_cover_an_l() {
    // Eaves over a 4 m ground floor and one more, the ridge 2 m above.
    for shape in ["hip", "gable"] {
        let (area, top) = l_roof(shape);
        assert!((area - 300.).abs() < 0.5, "{shape}: {area}");
        assert!((top - (4. + 3.2 + 2.)).abs() < 1e-3, "{shape}: {top}");
    }
}

#[test]
fn a_gable_stands_its_ends_up_as_walls() {
    let editor = put(json!({"type": "building", "footprint": L,
        "facade": {"floors": 1, "roof_shape": "gable", "wall": "#654321", "weather": 0}}));
    let (lowered, _) = lower(&editor.project);
    // The two arm ends get a wall triangle peaking 2 m over the eaves.
    let peaks = triangles(&lowered, "#654321")
        .iter()
        .flatten()
        .filter(|p| (p[1] - 6.).abs() < 1e-3)
        .count();
    assert!(peaks >= 2, "{peaks}");
}

#[test]
fn an_l_shaped_building_is_walkable_with_a_stair() {
    let mut editor = put(json!({"type": "building", "footprint": L, "interior": {},
        "facade": {"floors": 3}}));
    let (lowered, warnings) = lower(&editor.project);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(lowered.entities.contains_key("b#lamp2"));
    assert!(!triangles(&lowered, STEP).is_empty(), "no stair");
    evaluate(&lowered).unwrap();
    let count = lowered.entities.len();
    // The layout written out builds the same, without warnings.
    shape(&mut editor, json!([{"op": "building_interior", "id": "b"}]));
    let written = &editor.project.entities["b"];
    let EntityKind::Custom { data, .. } = &written.kind else {
        unreachable!()
    };
    assert_eq!(data["interior"]["plans"].as_array().unwrap().len(), 3);
    let (again, warnings) = lower(&editor.project);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(again.entities.len(), count);
}

#[test]
fn setbacks_and_an_interior_keep_each_floor_inside_its_walls() {
    let editor = put(json!({"type": "building",
        "footprint": [[-8, -7], [8, -7], [8, 7], [-8, 7]],
        "interior": {"furniture": true},
        "facade": {"floors": 4, "shopfront": false, "setbacks": [{"floor": 2, "inset": 2}]}}));
    let (lowered, warnings) = lower(&editor.project);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(lowered.entities.contains_key("b#lamp3"));
    // Above the third floor's slab, everything inside stands within the
    // walls stepped 2 m in.
    let third = 4. + 3.2 + 0.1;
    for material in [FLOOR, PLASTER, STEP, WOOD] {
        for p in triangles(&lowered, material).iter().flatten() {
            if p[1] > third {
                assert!(
                    p[0].abs() <= 6. + 1e-3 && p[2].abs() <= 5. + 1e-3,
                    "{material} at {p:?}"
                );
            }
        }
    }
    // The stair climbs past the step back.
    assert!(
        triangles(&lowered, STEP)
            .iter()
            .flatten()
            .any(|p| p[1] > third)
    );
}

/// A one-storey 16 by 14 m house whose one room has a use.
fn furnished(usage: &str) -> Vec<[[f32; 3]; 3]> {
    let editor = put(json!({"type": "building",
        "footprint": [[-8, -7], [8, -7], [8, 7], [-8, 7]],
        "interior": {"furniture": true, "plans": [{"rooms": [{"at": [8, 7], "use": usage}]}]},
        "facade": {"floors": 1, "shopfront": false}}));
    let (lowered, warnings) = lower(&editor.project);
    assert!(warnings.is_empty(), "{warnings:?}");
    triangles(&lowered, WOOD)
}

#[test]
fn a_bedroom_gets_a_bed() {
    // The bed is the only box 0.55 m high: 2 by 1.6 m.
    let bed_top = |boxes: &[[[f32; 3]; 3]]| {
        let top: Vec<[f32; 3]> = boxes
            .iter()
            .flatten()
            .filter(|p| (p[1] - 0.57).abs() < 1e-3)
            .copied()
            .collect();
        if top.is_empty() {
            return None;
        }
        let span = |k: usize| {
            let (lo, hi) = top.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| {
                (lo.min(p[k]), hi.max(p[k]))
            });
            hi - lo
        };
        let mut size = [span(0), span(2)];
        size.sort_by(f32::total_cmp);
        Some(size)
    };
    let size = bed_top(&furnished("bedroom")).expect("no bed");
    assert!(
        (size[0] - 1.6).abs() < 0.01 && (size[1] - 2.).abs() < 0.01,
        "{size:?}"
    );
    assert!(bed_top(&furnished("office")).is_none());
    // A bare point keeps the choice by size.
    let editor = put(json!({"type": "building",
        "footprint": [[-8, -7], [8, -7], [8, 7], [-8, 7]],
        "interior": {"furniture": true, "plans": [{"rooms": [[8, 7]]}]},
        "facade": {"floors": 1, "shopfront": false}}));
    let (lowered, warnings) = lower(&editor.project);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(!triangles(&lowered, WOOD).is_empty());
}

/// A three-level garage on `footprint` with ramps laid out as `ramps`:
/// no warnings, decks at `decks`, and a route in at the entry, at `from`,
/// up the ramps and out onto the roof at `to`.
fn garage_climbs(footprint: Value, ramps: &str, decks: &[f32], from: [f32; 3], to: [f32; 3]) {
    let editor = put(json!({"type": "building", "footprint": footprint,
        "garage": {"ramps": ramps}, "facade": {"floors": 3}}));
    let (lowered, warnings) = lower(&editor.project);
    assert!(warnings.is_empty(), "{ramps}: {warnings:?}");
    let scene = evaluate(&lowered).unwrap();
    for &y in decks {
        assert!(
            scene
                .meshes
                .iter()
                .any(|m| m.positions.iter().any(|p| (p[1] - y).abs() < 1e-3)),
            "{ramps}: no deck at {y}"
        );
    }
    let route = scene_queries::walk::WalkSpec {
        from,
        to,
        via: Vec::new(),
        agent: None,
        cell: Some(0.25),
        max_snap_m: Some(0.5),
    };
    let check = crate::diagnostics::routes::check_route(&editor.project, route).unwrap();
    assert!(check.computed_reachable, "{ramps}: {}", check.message);
}

#[test]
fn a_garage_climbs_by_ramps_from_its_entry_to_its_roof() {
    // In at the entry in the middle of a long side (z = 30, the last of the
    // longest), up the ramps and out onto the middle of the roof.
    for ramps in ["straight", "switchback", "helix", "auto"] {
        garage_climbs(
            json!([[0, 0], [40, 0], [40, 30], [0, 30]]),
            ramps,
            &[0.02, 3., 6., 9.],
            [20., 0.1, 28.],
            [20., 9.1, 15.],
        );
    }
}

#[test]
fn a_split_level_garage_climbs_half_a_storey_at_a_time() {
    // The front half (z near 40) at 0, 3, 6 and 9; the back half between.
    garage_climbs(
        json!([[0, 0], [60, 0], [60, 40], [0, 40]]),
        "split",
        &[0.02, 1.5, 3., 4.5, 6., 7.5, 9.],
        [30., 0.1, 38.],
        [30., 9.1, 33.],
    );
}

#[test]
fn a_helix_outside_a_narrow_garage_still_climbs() {
    // 40 by 16: no corner holds the tower, so it stands against an end.
    garage_climbs(
        json!([[0, 0], [40, 0], [40, 16], [0, 16]]),
        "helix",
        &[0.02, 3., 6., 9.],
        [20., 0.1, 14.],
        [20., 9.1, 8.],
    );
}

#[test]
fn a_garage_too_small_for_a_ramp_is_warned_about() {
    let editor = put(json!({"type": "building",
        "footprint": [[0, 0], [12, 0], [12, 10], [0, 10]],
        "garage": {}, "facade": {"floors": 3}}));
    let (_, warnings) = lower(&editor.project);
    assert!(
        warnings.iter().any(|w| w.contains("no room for a")),
        "{warnings:?}"
    );
}

#[test]
fn a_ramp_layout_that_does_not_fit_is_warned_about() {
    for (footprint, ramps, says) in [
        (
            json!([[0, 0], [40, 0], [40, 30], [0, 30]]),
            "split",
            "split level",
        ),
        (
            json!([[0, 0], [12, 0], [12, 10], [0, 10]]),
            "switchback",
            "switchback",
        ),
        (
            json!([[0, 0], [12, 0], [12, 10], [0, 10]]),
            "auto",
            "any ramp layout",
        ),
    ] {
        let editor = put(json!({"type": "building", "footprint": footprint,
            "garage": {"ramps": ramps}, "facade": {"floors": 3}}));
        let (_, warnings) = lower(&editor.project);
        assert!(
            warnings.iter().any(|w| w.contains(says)),
            "{ramps}: {warnings:?}"
        );
    }
}

/// The game data the generators publish for a map: (buildings, walks, parking).
fn game_data(project: &Project) -> (Vec<Value>, Vec<Value>, Vec<Value>) {
    let data = crate::generate::lower_data(project);
    let list = |name: &str| {
        data.get(name)
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
    };
    (list("buildings"), list("walks"), list("parking"))
}

fn xyz(p: &Value) -> [f64; 3] {
    [0, 1, 2].map(|k| p[k].as_f64().unwrap())
}

/// Whether walking the segments from `from`, joined where ends meet within
/// 5 cm, reaches one that `goal` accepts.
fn reaches(walks: &[Value], from: [f64; 3], goal: impl Fn(&Value) -> bool) -> bool {
    let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 0.05);
    let mut seen = vec![false; walks.len()];
    let mut front = vec![from];
    while let Some(q) = front.pop() {
        for (i, w) in walks.iter().enumerate() {
            if seen[i] {
                continue;
            }
            let (a, b) = (xyz(&w["a"]), xyz(&w["b"]));
            if near(a, q) || near(b, q) {
                seen[i] = true;
                if goal(w) {
                    return true;
                }
                front.push(a);
                front.push(b);
            }
        }
    }
    false
}

/// Where the building's door segment ends outside.
fn outside(walks: &[Value]) -> [f64; 3] {
    let door = walks
        .iter()
        .find(|w| w["kind"] == "door")
        .expect("no door walk");
    xyz(&door["b"])
}

#[test]
fn a_building_with_an_interior_publishes_doors_rooms_and_a_walk_to_the_top() {
    let editor = put(json!({"type": "building",
        "footprint": [[-8, -7], [8, -7], [8, 7], [-8, 7]],
        "interior": {}, "address": {"street": "Main Street", "number": 12},
        "facade": {"floors": 3}}));
    let (lowered, warnings) = lower(&editor.project);
    assert!(warnings.is_empty(), "{warnings:?}");
    evaluate(&lowered).unwrap();
    let (buildings, walks, parking) = game_data(&editor.project);
    assert!(parking.is_empty());
    assert_eq!(buildings.len(), 1);
    let b = &buildings[0];
    assert_eq!(b["id"], "b");
    assert_eq!(b["floors"], 3);
    assert_eq!(b["address"], json!({"street": "Main Street", "number": 12}));
    assert_eq!(b["footprint"].as_array().unwrap().len(), 4);
    assert!((b["height"].as_f64().unwrap() - (4. + 2. * 3.2)).abs() < 1e-3);
    // The front door and a service door at the back or a side.
    let doors = b["doors"].as_array().unwrap();
    assert_eq!(doors.len(), 2, "{doors:?}");
    assert!(doors[0]["width"].as_f64().unwrap() > 1.);
    assert_eq!(doors[1]["kind"], "service");
    let rooms = b["rooms"].as_array().unwrap();
    for floor in 0..3 {
        assert!(
            rooms.iter().any(|r| r["floor"] == floor),
            "no rooms on floor {floor}"
        );
    }
    for r in rooms {
        assert!(r["area"].as_f64().unwrap() > 1., "{r}");
        assert!(r["outline"].as_array().unwrap().len() >= 4);
        assert!(r["use"].is_string());
    }
    // From the pavement through the door, up the stairs to a room on top.
    let start = outside(&walks);
    assert!(start[1].abs() < 1e-3);
    assert!(reaches(&walks, start, |w| w["kind"] == "stair" && w["level"] == 1));
    assert!(reaches(&walks, start, |w| w["kind"] == "room" && w["level"] == 2));
    assert!(walks.iter().all(|w| w["owner"] == "b"));
    // In at the service door too, and up to the top.
    let service = walks
        .iter()
        .filter(|w| w["kind"] == "door")
        .nth(1)
        .expect("no service door walk");
    assert!(reaches(&walks, xyz(&service["b"]), |w| w["kind"] == "room"
        && w["level"] == 2));
}

#[test]
fn a_building_without_an_interior_publishes_its_door_and_no_address() {
    let editor = put(json!({"type": "building",
        "footprint": [[0, 0], [12, 0], [12, 8], [0, 8]], "facade": {"floors": 2}}));
    let (buildings, walks, _) = game_data(&editor.project);
    assert_eq!(buildings.len(), 1);
    assert!(buildings[0].get("address").is_none());
    assert!(buildings[0].get("rooms").is_none());
    assert_eq!(walks.len(), 1);
    assert_eq!(walks[0]["kind"], "door");
    // The door is in the longest wall, its outer end 1.5 m out.
    let at = xyz(&buildings[0]["doors"][0]["at"]);
    let out = xyz(&walks[0]["b"]);
    let away = ((at[0] - out[0]).powi(2) + (at[2] - out[2]).powi(2)).sqrt();
    assert!((away - 1.5).abs() < 1e-2, "{away}");
}

/// A three-level garage's game data: bays on every one of its `decks` and a
/// walk from the entry up the ramps onto the roof deck, and a stair core
/// joining each storey to the next.
fn garage_data(footprint: Value, ramps: &str, decks: i32) -> Value {
    let editor = put(json!({"type": "building", "footprint": footprint,
        "garage": {"ramps": ramps}, "facade": {"floors": 3}}));
    let (_, warnings) = lower(&editor.project);
    assert!(warnings.is_empty(), "{ramps}: {warnings:?}");
    let (buildings, walks, parking) = game_data(&editor.project);
    assert_eq!(buildings.len(), 1);
    let b = &buildings[0];
    assert_eq!(b["use"], "garage", "{ramps}");
    assert_eq!(b["garage"]["levels"], decks, "{ramps}");
    assert_eq!(
        b["garage"]["bays"].as_u64().unwrap() as usize,
        parking.len(),
        "{ramps}"
    );
    assert_eq!(b["doors"][0]["kind"], "garage");
    for level in 0..decks {
        assert!(
            parking
                .iter()
                .any(|p| p["level"] == level && p["kind"] == "garage"),
            "{ramps}: no bays on deck {level}"
        );
    }
    assert!(parking.iter().all(|p| p["access"].is_array()));
    let start = outside(&walks);
    assert!(reaches(&walks, start, |w| w["kind"] == "ramp"), "{ramps}");
    assert!(
        reaches(&walks, start, |w| w["kind"] == "deck"
            && w["level"] == decks - 1),
        "{ramps}: the roof deck cannot be walked to"
    );
    // A stair core: a door from the street, and flights joining every deck
    // to the next, up to the roof.
    assert!(
        b["doors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["kind"] == "service"),
        "{ramps}: no stair core door"
    );
    let core = walks
        .iter()
        .find(|w| w["kind"] == "door" && (w["width"].as_f64().unwrap() - 1.2).abs() < 1e-3)
        .unwrap_or_else(|| panic!("{ramps}: no stair core door walk"));
    // Storeys are every deck, or every other in a split level.
    for storey in 0..3 {
        let level = storey * (decks - 1) / 3;
        assert!(
            reaches(&walks, xyz(&core["b"]), |w| w["kind"] == "stair"
                && w["level"] == level),
            "{ramps}: no stair from deck {level}"
        );
    }
    let top = 9.;
    assert!(
        walks
            .iter()
            .any(|w| w["kind"] == "stair" && (xyz(&w["b"])[1] - top).abs() < 1e-2),
        "{ramps}: the stair does not reach the roof deck"
    );
    b.clone()
}

#[test]
fn a_garage_publishes_bays_and_a_walk_up_every_ramp_layout() {
    for ramps in ["straight", "switchback", "helix"] {
        let b = garage_data(json!([[0, 0], [40, 0], [40, 30], [0, 30]]), ramps, 4);
        assert!(b["garage"].get("tower").is_none(), "{ramps}");
    }
    garage_data(json!([[0, 0], [60, 0], [60, 40], [0, 40]]), "split", 7);
    // The helix outside a narrow garage gives its tower's outline.
    let b = garage_data(json!([[0, 0], [40, 0], [40, 16], [0, 16]]), "helix", 4);
    assert_eq!(b["garage"]["tower"].as_array().unwrap().len(), 4);
}

#[test]
fn a_helix_tower_over_a_neighbour_is_warned_about() {
    let mut editor = put(json!({"type": "building",
        "footprint": [[0, 0], [40, 0], [40, 16], [0, 16]],
        "garage": {"ramps": "helix"}, "facade": {"floors": 3}}));
    // A house against each end: the tower stands on one of them.
    for (id, x) in [("west", -10.), ("east", 42.)] {
        let entity = Entity::new(
            id,
            id,
            EntityKind::from_value(json!({"type": "building",
                "footprint": [[x, 4.], [x + 8., 4.], [x + 8., 12.], [x, 12.]],
                "facade": {"floors": 1}}))
            .unwrap(),
        );
        editor.apply(vec![Command::Put { entity }]).unwrap();
    }
    let (_, warnings) = lower(&editor.project);
    assert!(
        warnings
            .iter()
            .any(|w| w.starts_with("b:") && w.contains("helix tower") && w.contains("overlaps")),
        "{warnings:?}"
    );
}

/// Upright faces drawn in `material` (near detail): their plan segment and
/// the heights they span.
fn upright(project: &Project, material: &str) -> Vec<([f64; 2], [f64; 2], f64, f64)> {
    let mut out = Vec::new();
    for t in triangles(project, material) {
        let e = [0, 1, 2].map(|k| f64::from(t[1][k] - t[0][k]));
        let f = [0, 1, 2].map(|k| f64::from(t[2][k] - t[0][k]));
        let n = [
            e[1] * f[2] - e[2] * f[1],
            e[2] * f[0] - e[0] * f[2],
            e[0] * f[1] - e[1] * f[0],
        ];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if len < 1e-9 || n[1].abs() > 0.1 * len {
            continue;
        }
        // The two corners farthest apart in plan span the face.
        let p = t.map(|q| [f64::from(q[0]), f64::from(q[2])]);
        let mut best = (0., 0, 1);
        for (i, j) in [(0, 1), (1, 2), (0, 2)] {
            let d = (p[i][0] - p[j][0]).hypot(p[i][1] - p[j][1]);
            if d > best.0 {
                best = (d, i, j);
            }
        }
        let ys = t.map(|q| f64::from(q[1]));
        let lo = ys.iter().copied().fold(f64::MAX, f64::min);
        let hi = ys.iter().copied().fold(f64::MIN, f64::max);
        out.push((p[best.1], p[best.2], lo, hi));
    }
    out
}

fn off(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 1e-12 {
        (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0., 1.)
    } else {
        0.
    };
    (p[0] - a[0] - d[0] * t).hypot(p[1] - a[1] - d[1] * t)
}

/// Every corridor, room and door walk of a building keeps clear of the
/// inside walls at waist height.
fn walks_clear_of_walls(kind: Value) {
    let editor = put(kind);
    let (lowered, warnings) = lower(&editor.project);
    assert!(warnings.is_empty(), "{warnings:?}");
    let walls = upright(&lowered, PLASTER);
    assert!(!walls.is_empty());
    let (_, walks, _) = game_data(&editor.project);
    let mut checked = 0;
    for w in &walks {
        if !["corridor", "room", "door"].contains(&w["kind"].as_str().unwrap()) {
            continue;
        }
        let (a, b) = (xyz(&w["a"]), xyz(&w["b"]));
        let waist = a[1].max(b[1]) + 1.;
        let n = ((b[0] - a[0]).hypot(b[2] - a[2]) / 0.1).ceil().max(1.) as usize;
        for i in 0..=n {
            let t = i as f64 / n as f64;
            let p = [a[0] + (b[0] - a[0]) * t, a[2] + (b[2] - a[2]) * t];
            for &(c, d, lo, hi) in &walls {
                if lo <= waist && hi >= waist {
                    assert!(
                        off(p, c, d) > 0.08,
                        "{w} passes {p:?} by a wall {c:?}-{d:?}"
                    );
                }
            }
            checked += 1;
        }
    }
    assert!(checked > 100, "{checked}");
}

#[test]
fn interior_walks_never_cut_a_wall() {
    walks_clear_of_walls(json!({"type": "building",
        "footprint": [[-8, -7], [8, -7], [8, 7], [-8, 7]],
        "interior": {}, "facade": {"floors": 3}}));
    walks_clear_of_walls(json!({"type": "building", "footprint": L,
        "interior": {}, "facade": {"floors": 3}}));
    walks_clear_of_walls(json!({"type": "building",
        "footprint": [[-8, -7], [8, -7], [8, 7], [-8, 7]],
        "interior": {"plans": [{"walls": [
            {"from": [11, 0], "to": [11, 7]}, {"from": [11, 7], "to": [16, 7]},
            {"from": [0, 10], "to": [6, 10], "doors": [3]}],
            "rooms": [[4, 5], [3, 12]]}]},
        "facade": {"floors": 1, "shopfront": false}}));
}

#[test]
fn an_l_shaped_room_is_outlined_as_an_l() {
    // A wall boxes off the front right corner, leaving the one room an L.
    let editor = put(json!({"type": "building",
        "footprint": [[-8, -7], [8, -7], [8, 7], [-8, 7]],
        "interior": {"plans": [{"walls": [
            {"from": [11, 0], "to": [11, 7]}, {"from": [11, 7], "to": [16, 7]}],
            "rooms": [{"at": [4, 10], "use": "office"}]}]},
        "facade": {"floors": 1, "shopfront": false}}));
    let (_, warnings) = lower(&editor.project);
    assert!(warnings.is_empty(), "{warnings:?}");
    let (buildings, _, _) = game_data(&editor.project);
    let rooms = buildings[0]["rooms"].as_array().unwrap();
    assert_eq!(rooms.len(), 1);
    let outline = rooms[0]["outline"].as_array().unwrap();
    assert!(outline.len() >= 6, "{outline:?}");
    // 15.5 by 13.5 inside, less the 5 by 7 corner.
    let area = rooms[0]["area"].as_f64().unwrap();
    assert!(area > 160. && area < 195., "{area}");
    assert_eq!(rooms[0]["use"], "office");
}

#[test]
fn a_service_door_is_asked_for_or_comes_with_an_interior() {
    const DOOR: &str = "#4a3328";
    let plain = json!({"type": "building",
        "footprint": [[0, 0], [12, 0], [12, 8], [0, 8]], "facade": {"floors": 2}});
    let mut asked = plain.clone();
    asked["service_door"] = json!(true);
    let count = |kind: &Value| {
        let editor = put(kind.clone());
        let (lowered, warnings) = lower(&editor.project);
        assert!(warnings.is_empty(), "{warnings:?}");
        let (buildings, walks, _) = game_data(&editor.project);
        let doors = buildings[0]["doors"].as_array().unwrap().clone();
        let door_walks = walks.iter().filter(|w| w["kind"] == "door").count();
        (doors, door_walks, triangles(&lowered, DOOR).len())
    };
    let (doors, walks, drawn) = count(&plain);
    assert_eq!((doors.len(), walks), (1, 1));
    let (more, more_walks, more_drawn) = count(&asked);
    assert_eq!((more.len(), more_walks), (2, 2));
    assert_eq!(more[1]["kind"], "service");
    // A plain door drawn in the facade, not on the front.
    assert_eq!(more_drawn, drawn + 2);
    assert_ne!(more[1]["facing"], more[0]["facing"]);
    // An interior opts out with false.
    let editor = put(json!({"type": "building",
        "footprint": [[-8, -7], [8, -7], [8, 7], [-8, 7]],
        "interior": {}, "service_door": false, "facade": {"floors": 2}}));
    let (buildings, _, _) = game_data(&editor.project);
    assert_eq!(buildings[0]["doors"].as_array().unwrap().len(), 1);
}

#[test]
fn interior_floors_wear_along_their_walks() {
    let floor_sheets = |weather: f64| {
        let editor = put(json!({"type": "building",
            "footprint": [[-8, -7], [8, -7], [8, 7], [-8, 7]],
            "interior": {}, "facade": {"floors": 2, "weather": weather}}));
        let (lowered, warnings) = lower(&editor.project);
        assert!(warnings.is_empty(), "{warnings:?}");
        let mut sheets = Vec::new();
        for e in lowered.entities.values() {
            if let EntityKind::MeshPatch {
                material: Some(m), ..
            } = &e.kind
            {
                if let Some(json) = m.strip_prefix("surface:") {
                    let sheet: Value = serde_json::from_str(json).unwrap();
                    if sheet["materials"][0] == FLOOR && !sheets.contains(&sheet) {
                        sheets.push(sheet);
                    }
                }
            }
        }
        (sheets, triangles(&lowered, FLOOR).len())
    };
    // A floor sheet a storey, each worn along its corridor and doorways.
    let (sheets, _) = floor_sheets(0.5);
    assert_eq!(sheets.len(), 2, "{sheets:?}");
    for sheet in &sheets {
        let paths = sheet["recipe"]["paths"].as_array().unwrap();
        assert!(paths.len() >= 3 && paths.len() <= 32, "{}", paths.len());
        // The floor stays plain; its paths are as worn as the weather.
        assert_eq!(sheet["recipe"]["age"].as_f64().unwrap_or(0.), 0.);
        let grime = paths[0]["grime"].as_f64().unwrap();
        assert!((grime - 2. * 0.5 * 0.3).abs() < 1e-6, "{grime}");
    }
    // New, the floor is its plain colour.
    let (sheets, plain) = floor_sheets(0.);
    assert!(sheets.is_empty());
    assert!(plain > 0);
}

#[test]
fn a_helix_tower_over_a_road_or_off_its_ground_is_warned_about() {
    // Roads past both ends: the tower stands on one of them.
    let mut editor = roads(json!([
        road("west", json!([[-8, 0, -30], [-8, 0, 50]])),
        road("east", json!([[48, 0, -30], [48, 0, 50]])),
    ]));
    for (id, kind) in [
        (
            "b",
            json!({"type": "building", "footprint": [[0, 0], [40, 0], [40, 16], [0, 16]],
                "garage": {"ramps": "helix"}, "facade": {"floors": 3}}),
        ),
        (
            "lot",
            json!({"type": "ground", "outline": [[-1, 0, -1], [41, 0, -1], [41, 0, 17], [-1, 0, 17]]}),
        ),
    ] {
        let entity = Entity::new(id, id, EntityKind::from_value(kind).unwrap());
        editor.apply(vec![Command::Put { entity }]).unwrap();
    }
    let (_, warnings) = lower(&editor.project);
    let says = |text: &str| {
        warnings
            .iter()
            .any(|w| w.starts_with("b:") && w.contains(text))
    };
    assert!(says("overlaps road"), "{warnings:?}");
    assert!(says("partly off its ground lot"), "{warnings:?}");
}

#[test]
fn a_split_level_stair_reaches_the_back_half_decks() {
    let editor = put(json!({"type": "building",
        "footprint": [[0, 0], [60, 0], [60, 40], [0, 40]],
        "garage": {"ramps": "split"}, "facade": {"floors": 3}}));
    let (_, warnings) = lower(&editor.project);
    assert!(warnings.is_empty(), "{warnings:?}");
    let (_, walks, _) = game_data(&editor.project);
    // Without the ramps, only stairs lead from the ground to the back half's
    // decks (levels 1, 3 and 5, half a storey up).
    let on_foot: Vec<Value> = walks
        .iter()
        .filter(|w| w["kind"] != "ramp")
        .cloned()
        .collect();
    let start = outside(&on_foot);
    for level in [1, 3, 5] {
        assert!(
            reaches(&on_foot, start, |w| w["kind"] == "deck"
                && w["level"] == level),
            "the back half-deck {level} cannot be climbed to"
        );
    }
    assert!(reaches(&on_foot, start, |w| w["kind"] == "deck" && w["level"] == 6));
}

#[test]
fn a_garage_with_no_room_for_a_stair_core_is_warned_about() {
    // Five meters deep: no 6 m core fits anywhere.
    let editor = put(json!({"type": "building",
        "footprint": [[0, 0], [40, 0], [40, 5], [0, 5]],
        "garage": {}, "facade": {"floors": 2}}));
    let (_, warnings) = lower(&editor.project);
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("no room for a stair core: people walk the ramps")),
        "{warnings:?}"
    );
}

#[test]
fn a_helix_tower_under_the_bulge_of_a_curved_road_is_warned_about() {
    let garage = json!({"type": "building", "footprint": [[0, 0], [40, 0], [40, 16], [0, 16]],
        "garage": {"ramps": "helix"}, "facade": {"floors": 3}});
    // Where the tower stands, from the garage alone.
    let (buildings, _, _) = game_data(&put(garage.clone()).project);
    let tower: Vec<[f64; 2]> = buildings[0]["garage"]["tower"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()])
        .collect();
    let (x0, x1) = tower.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| {
        (lo.min(p[0]), hi.max(p[0]))
    });
    let z1 = tower.iter().map(|p| p[1]).fold(f64::MIN, f64::max);
    // A road turning a right angle 8 m clear of the tower's outer top
    // corner each way: its straights miss the tower, the 40 m curve
    // between them cuts across it.
    let east = x0 > 20.;
    let (cx, sx) = if east { (x1 + 8., 1.) } else { (x0 - 8., -1.) };
    let cz = z1 + 8.;
    let mut editor = roads(
        json!([{"op": "road", "id": "bend", "radius": 40, "points": [
        [cx, 0, cz - 90.], [cx, 0, cz], [cx - sx * 90., 0, cz]]}]),
    );
    let entity = Entity::new("b", "b", EntityKind::from_value(garage).unwrap());
    editor.apply(vec![Command::Put { entity }]).unwrap();
    let (_, warnings) = lower(&editor.project);
    assert!(
        warnings
            .iter()
            .any(|w| w.starts_with("b:") && w.contains("overlaps road")),
        "{warnings:?}"
    );
}

/// Whether plan point `p` lies inside `ring`.
fn inside_ring(p: [f64; 2], ring: &[[f64; 2]]) -> bool {
    let mut inside = false;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        {
            inside = !inside;
        }
    }
    inside
}

#[test]
fn every_stair_core_is_walked_into_from_outside() {
    let wide = json!([[0, 0], [40, 0], [40, 30], [0, 30]]);
    // Slanted sides: a core at the back or by a side has no face on the
    // outline, so it is walked to across the ground deck.
    let slanted = json!([[0, 0], [44, 0], [38, 32], [6, 32]]);
    let cases = [
        (wide.clone(), "straight", "auto"),
        (wide.clone(), "switchback", "auto"),
        (wide.clone(), "helix", "auto"),
        (json!([[0, 0], [40, 0], [40, 16], [0, 16]]), "helix", "auto"),
        (json!([[0, 0], [60, 0], [60, 40], [0, 40]]), "split", "auto"),
        (wide.clone(), "straight", "back"),
        (wide.clone(), "straight", "side"),
        (wide.clone(), "switchback", "back"),
        (wide.clone(), "switchback", "side"),
        (wide.clone(), "helix", "back"),
        (wide.clone(), "helix", "side"),
        (slanted.clone(), "straight", "back"),
        (slanted.clone(), "straight", "side"),
        (slanted.clone(), "switchback", "back"),
        (slanted.clone(), "switchback", "side"),
        (slanted.clone(), "helix", "back"),
        (slanted.clone(), "helix", "side"),
    ];
    for (footprint, ramps, core) in cases {
        let ring: Vec<[f64; 2]> = footprint
            .as_array()
            .unwrap()
            .iter()
            .map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()])
            .collect();
        let editor = put(json!({"type": "building", "footprint": footprint,
            "garage": {"ramps": ramps, "stair_core": core}, "facade": {"floors": 3}}));
        let (_, warnings) = lower(&editor.project);
        assert!(warnings.is_empty(), "{ramps} {core}: {warnings:?}");
        let (buildings, walks, _) = game_data(&editor.project);
        let top = buildings[0]["garage"]["levels"].as_i64().unwrap() - 1;
        let on_foot: Vec<Value> = walks
            .iter()
            .filter(|w| w["kind"] != "ramp")
            .cloned()
            .collect();
        // People's doors, not the vehicle entry, ending outside.
        let starts: Vec<[f64; 3]> = on_foot
            .iter()
            .filter(|w| w["kind"] == "door" && (w["width"].as_f64().unwrap() - 1.2).abs() < 1e-3)
            .map(|w| xyz(&w["b"]))
            .filter(|p| !inside_ring([p[0], p[2]], &ring))
            .collect();
        assert!(!starts.is_empty(), "{ramps} {core}: no door from outside");
        for start in &starts {
            assert!(
                reaches(&on_foot, *start, |w| w["kind"] == "stair"),
                "{ramps} {core}: a door at {start:?} leads to no stair"
            );
        }
        assert!(
            starts
                .iter()
                .any(|s| reaches(&on_foot, *s, |w| w["kind"] == "deck" && w["level"] == top)),
            "{ramps} {core}: the roof deck is not climbed to without ramps"
        );
    }
}
