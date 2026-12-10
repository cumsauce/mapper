//! Tests for the city plugin (data).
#![allow(unused_imports)]
use super::city_tests::*;
use crate::{
    Project,
    generate::{lower, lower_data},
};
use serde_json::{Value, json};

/// A named list the generators publish, or nothing.
fn data(project: &Project, name: &str) -> Vec<Value> {
    lower_data(project)
        .get(name)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn point(v: &Value) -> [f64; 3] {
    let a = v.as_array().unwrap();
    [
        a[0].as_f64().unwrap(),
        a[1].as_f64().unwrap(),
        a[2].as_f64().unwrap(),
    ]
}

/// How many pieces the walks make, joining endpoints within 5 cm.
fn pieces(walks: &[Value]) -> usize {
    let mut ends: Vec<[f64; 3]> = Vec::new();
    let mut parent: Vec<usize> = Vec::new();
    fn find(parent: &mut Vec<usize>, i: usize) -> usize {
        let mut i = i;
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    fn index(p: [f64; 3], ends: &mut Vec<[f64; 3]>, parent: &mut Vec<usize>) -> usize {
        if let Some(i) = ends.iter().position(|q| {
            (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2) < 0.05 * 0.05
        }) {
            return i;
        }
        ends.push(p);
        parent.push(parent.len());
        ends.len() - 1
    }
    for w in walks {
        let a = index(point(&w["a"]), &mut ends, &mut parent);
        let b = index(point(&w["b"]), &mut ends, &mut parent);
        let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
        parent[ra] = rb;
    }
    let mut roots: Vec<usize> = (0..ends.len()).map(|i| find(&mut parent, i)).collect();
    roots.sort();
    roots.dedup();
    roots.len()
}

#[test]
fn two_crossing_roads_walk_as_one_piece_with_signalled_crossings() {
    let editor = roads(json!([
        road("a", json!([[-100, 0, 0], [100, 0, 0]])),
        road("b", json!([[0, 0, -100], [0, 0, 100]])),
        {"op": "road_junction", "at": [0, 0], "control": "signals"},
    ]));
    let walks = data(&editor.project, "walks");
    assert!(!walks.is_empty());
    // A crosswalk over each of the four arms, governed by the signals.
    let crossings: Vec<&Value> = walks
        .iter()
        .filter(|w| w["kind"] == "crossing" && w["signal"].is_string())
        .collect();
    assert_eq!(crossings.len(), 4, "{crossings:?}");
    assert!(walks.iter().all(|w| w["width"].as_f64().unwrap() > 0.));
    // Sidewalks along both sides of every arm, round the corners and over
    // the crosswalks: one piece.
    assert_eq!(pieces(&walks), 1, "{walks:?}");
    // The signals keep their phases and gain timings and walk phases.
    let signals = data(&editor.project, "signals");
    assert_eq!(signals.len(), 1);
    let s = &signals[0];
    assert_eq!(s["phases"].as_array().unwrap().len(), 2);
    let timings = s["timings"].as_array().unwrap();
    assert_eq!(timings.len(), 2);
    let total: f64 = timings
        .iter()
        .map(|t| {
            t["seconds"].as_f64().unwrap()
                + t["amber"].as_f64().unwrap()
                + t["red"].as_f64().unwrap()
        })
        .sum();
    assert!((s["cycle"].as_f64().unwrap() - total).abs() < 1e-6, "{s}");
    let walk = s["walk"].as_array().unwrap();
    assert_eq!(walk.len(), 4, "{s}");
    for w in walk {
        let phase = w["phase"].as_f64().unwrap() as usize;
        let crossing = w["crossing"].as_str().unwrap();
        // People cross a road while its own traffic waits.
        let own = s["phases"][phase].as_array().unwrap();
        assert!(!own.iter().any(|id| id == crossing), "{s}");
        assert!(w["seconds"].as_f64().unwrap() >= 7.);
    }
    let report = roads_report(&editor.project);
    assert_eq!(report["walk_count"].as_f64().unwrap() as usize, walks.len());
    // Those four and one across each of the four dead ends.
    assert_eq!(report["crossing_count"].as_f64(), Some(8.));
}

#[test]
fn a_parking_street_has_bays_off_its_lanes() {
    let editor = roads(json!([
        {"op": "road", "id": "a", "preset": "street", "points": [[-100, 0, 0], [100, 0, 0]]},
    ]));
    let bays = data(&editor.project, "parking");
    assert!(bays.len() > 40, "{}", bays.len());
    for bay in &bays {
        assert_eq!(bay["kind"], "street");
        let at = point(&bay["at"]);
        let access = point(&bay["access"]);
        // In the parking lane (2.2 m inside the 5.4 m curb), reached from
        // the traffic lane beside it.
        assert!((at[2].abs() - (5.4 - 1.1)).abs() < 0.05, "{at:?}");
        assert!((access[2].abs() - 1.6).abs() < 0.05, "{access:?}");
        assert_eq!(at[2].signum(), access[2].signum());
        let h = bay["heading"].as_f64().unwrap();
        assert!((h.abs() - 90.).abs() < 1., "{h}");
    }
    // A street without parking has none.
    let plain = roads(json!([
        {"op": "road", "id": "a", "preset": "avenue", "points": [[-100, 0, 0], [100, 0, 0]]},
    ]));
    assert!(data(&plain.project, "parking").is_empty());
    assert!(roads_report(&editor.project)["bay_count"].as_f64().unwrap() > 40.);
}

#[test]
fn a_bus_line_has_stops_and_a_route_along_its_lanes() {
    let editor = roads(json!([
        {"op": "road", "id": "a", "points": [[-300, 0, 0], [300, 0, 0]], "profile": {"bus_lane": true}},
        {"op": "road", "id": "b", "points": [[300, 0, 0], [300, 0, 400]], "profile": {"bus_lane": true}},
    ]));
    let stops = data(&editor.project, "stops");
    let bus: Vec<&Value> = stops.iter().filter(|s| s["kind"] == "bus").collect();
    assert!(bus.len() >= 4, "{stops:?}");
    for s in &bus {
        assert!(s["platform"].is_array(), "{s}");
        assert_eq!(s["side"].as_f64().unwrap().abs(), 1.);
    }
    let routes = data(&editor.project, "routes");
    let lines: Vec<&Value> = routes.iter().filter(|r| r["kind"] == "bus").collect();
    assert_eq!(lines.len(), 1, "{routes:?}");
    let route = lines[0];
    let ids: Vec<&str> = route["stops"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), bus.len());
    for s in &bus {
        assert!(ids.contains(&s["id"].as_str().unwrap()));
    }
    // Out along both roads and back, through the bend.
    let path: Vec<[f64; 3]> = route["path"]
        .as_array()
        .unwrap()
        .iter()
        .map(point)
        .collect();
    let long: f64 = path
        .windows(2)
        .map(|w| ((w[1][0] - w[0][0]).powi(2) + (w[1][2] - w[0][2]).powi(2)).sqrt())
        .sum();
    assert!(long > 1800., "{long}");
    assert!(path.iter().any(|p| p[2] > 350.));
    // Each stop lies on the route.
    for s in &bus {
        let at = point(&s["at"]);
        assert!(
            path.windows(2).any(|w| {
                let (a, b) = (w[0], w[1]);
                let ab = [b[0] - a[0], b[2] - a[2]];
                let l2 = ab[0] * ab[0] + ab[1] * ab[1];
                let t = (((at[0] - a[0]) * ab[0] + (at[2] - a[2]) * ab[1]) / l2.max(1e-9))
                    .clamp(0., 1.);
                let q = [a[0] + ab[0] * t, a[2] + ab[1] * t];
                ((q[0] - at[0]).powi(2) + (q[1] - at[2]).powi(2)).sqrt() < 0.3
            }),
            "{s}"
        );
    }
    let report = roads_report(&editor.project);
    assert_eq!(report["route_count"].as_f64(), Some(1.));
    assert_eq!(report["stop_count"].as_f64().unwrap() as usize, stops.len());
}

#[test]
fn tram_roads_get_stops_and_a_route() {
    let editor = roads(json!([
        {"op": "road", "id": "t", "preset": "tram", "points": [[-400, 0, 0], [400, 0, 0]]},
        {"op": "road", "id": "s", "preset": "tram", "points": [[-100, 0, 100], [100, 0, 100]],
         "profile": {"tram_stops": 0}},
    ]));
    let stops = data(&editor.project, "stops");
    let trams: Vec<&Value> = stops.iter().filter(|s| s["kind"] == "tram").collect();
    // Two each way along 800 m, none on the road that asks for none.
    assert_eq!(trams.len(), 4, "{stops:?}");
    assert!(
        trams
            .iter()
            .all(|s| s["road"].as_str().unwrap().starts_with('t'))
    );
    let routes = data(&editor.project, "routes");
    assert!(
        routes
            .iter()
            .any(|r| r["kind"] == "tram" && r["stops"].as_array().is_some_and(|s| s.len() == 4))
    );
    // A shelter stands at each.
    let ids: Vec<String> = lower(&editor.project).0.entities.keys().cloned().collect();
    assert!(ids.iter().any(|id| id.contains("#stops#")), "{ids:?}");
}

#[test]
fn a_level_crossing_publishes_barrier_arms_to_turn() {
    let editor = roads(json!([
        {"op": "road", "id": "r", "preset": "rail", "points": [[-80, 0, 0], [80, 0, 0]]},
        road("s", json!([[0, 0, -80], [0, 0, 80]])),
    ]));
    let crossings = data(&editor.project, "crossings");
    assert_eq!(crossings.len(), 1, "{crossings:?}");
    let c = &crossings[0];
    assert!(c["rails"].as_array().unwrap().len() >= 1);
    assert!(c["roads"].as_array().unwrap().len() >= 1);
    let barriers = c["barriers"].as_array().unwrap();
    assert_eq!(barriers.len(), 2, "{c}");
    assert_eq!(c["lights"].as_array().unwrap().len(), 2);
    let ids: Vec<String> = lower(&editor.project).0.entities.keys().cloned().collect();
    for b in barriers {
        let entity = b["entity"].as_str().unwrap();
        assert!(ids.iter().any(|id| id == entity), "{entity} in {ids:?}");
        for piece in b["pieces"].as_array().unwrap() {
            assert!(
                ids.iter().any(|id| id == piece.as_str().unwrap()),
                "{piece}"
            );
        }
        let axis = point(&b["axis"]);
        let n = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
        assert!((n - 1.).abs() < 1e-3);
        // The axis runs along the road (z), the boom swings across it.
        assert!(axis[2].abs() > 0.99, "{axis:?}");
        assert_eq!(b["up_deg"].as_f64(), Some(90.));
        assert_eq!(b["down_deg"].as_f64(), Some(0.));
        assert!(b["length"].as_f64().unwrap() > 3.);
        // The boom stands raised: drawn up from its pivot.
        let pivot = point(&b["pivot"]);
        assert!(pivot[1] > 0.5);
    }
    // People cross the rails beside the road.
    let walks = data(&editor.project, "walks");
    assert!(
        walks
            .iter()
            .any(|w| w["kind"] == "crossing" && w["owner"] == c["node"])
    );
}

#[test]
fn a_dead_end_street_walks_as_one_piece() {
    let editor = roads(json!([road("a", json!([[-100, 0, 0], [100, 0, 0]]))]));
    let walks = data(&editor.project, "walks");
    // Each end joins its two sidewalks across the road.
    let across: Vec<&Value> = walks.iter().filter(|w| w["kind"] == "crossing").collect();
    assert_eq!(across.len(), 2, "{walks:?}");
    for w in across {
        let (a, b) = (point(&w["a"]), point(&w["b"]));
        assert!((a[0] - b[0]).abs() < 0.01 && a[2] * b[2] < 0., "{w}");
    }
    assert_eq!(pieces(&walks), 1, "{walks:?}");
}

#[test]
fn bus_stops_are_where_their_props_stand_and_not_in_a_tunnel() {
    let editor = roads(json!([
        {"op": "terrain_create", "id": "land", "center": [0, 0, 0], "size": [240, 200], "spacing": 4},
        {"op": "terrain_sculpt", "id": "land", "mode": "raise", "at": [0, 0], "radius": 60, "amount": 24},
        {"op": "road", "id": "a", "points": [[-110, 0, 0], [110, 0, 0]],
         "profile": {"props": {"bus_stop": {"spacing": 20, "asset": "stop.glb"}}}},
        {"op": "road_conform", "terrain": "land"},
    ]));
    let stops: Vec<Value> = data(&editor.project, "stops")
        .into_iter()
        .filter(|s| s["kind"] == "bus")
        .collect();
    let (lowered, _) = lower(&editor.project);
    let placed: Vec<[f32; 3]> = lowered
        .entities
        .values()
        .filter(|e| e.id.contains("#bus_stop"))
        .map(|e| e.transform.translation)
        .collect();
    assert!(!placed.is_empty());
    assert_eq!(stops.len(), placed.len(), "{stops:?} {placed:?}");
    for s in &stops {
        let at = point(&s["at"]);
        assert!(
            placed.iter().any(|p| (p[0] as f64 - at[0]).abs() < 0.01),
            "{s} {placed:?}"
        );
        // None under the hill, where the road tunnels.
        assert!(at[0].abs() > 20., "{s}");
    }
}

/// A street `a` along x (5.4 m half width, 2.5 m sidewalks) with a one-lane
/// on-ramp, 2 m sidewalks, from a side street joining it at x = 40 on +z.
/// The editor and the host road's ID.
fn ramp_city() -> (crate::Editor, String) {
    let mut editor = roads(json!([
        {"op": "road", "id": "a", "preset": "street", "points": [[-200, 0, 0], [200, 0, 0]]},
        road("c", json!([[0, 0, 60], [0, 0, 120]])),
    ]));
    let node = editor
        .project
        .entities
        .values()
        .find(|e| {
            matches!(&e.kind, crate::EntityKind::Custom { kind, .. } if kind == "road_node")
                && (e.transform.translation[2] - 60.).abs() < 0.5
        })
        .unwrap()
        .id
        .clone();
    let host = editor
        .project
        .entities
        .values()
        .find(|e| {
            matches!(&e.kind, crate::EntityKind::Custom { kind, .. } if kind == "road")
                && e.id.starts_with('a')
        })
        .unwrap()
        .id
        .clone();
    let ramp: crate::Command = serde_json::from_value(json!({"command": "put", "entity": {
        "id": "ramp", "name": "On ramp", "revision": 0,
        "transform": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
        "kind": {"type": "road", "from": node, "to": host, "radius": 60, "spiral": 20,
            "profile": {"lanes_forward": 1, "lanes_back": 0, "sidewalk": 2},
            "merge": {"at": [40, 0, 7.6], "lane": 30, "taper": 20}}}}))
    .unwrap();
    editor.apply(vec![ramp]).unwrap();
    (editor, host)
}

#[test]
fn a_ramp_sidewalk_joins_its_host_and_the_host_sidewalk_bends_round_the_slip_lane() {
    let (editor, host) = ramp_city();
    let walks = data(&editor.project, "walks");
    // The ramp's sidewalks run on into the host's: one piece in all.
    assert!(walks.iter().any(|w| w["owner"] == "ramp"));
    assert_eq!(pieces(&walks), 1, "{walks:?}");
    // Beside the slip lane the host's sidewalk is pushed out past its usual
    // line (5.4 m half width + 1.25 m).
    assert!(
        walks
            .iter()
            .filter(|w| w["owner"] == host.as_str() && w["kind"] == "sidewalk")
            .any(|w| {
                let a = point(&w["a"]);
                a[2] > 7.5 && a[2] < 10.5
            }),
        "{walks:?}"
    );
}

#[test]
fn a_ramp_sidewalk_keeps_off_the_carriageways_where_it_joins() {
    let (editor, host) = ramp_city();
    let net = network(&editor.project);
    let ramp: Vec<[f64; 2]> = net
        .roads
        .iter()
        .find(|r| r.id == "ramp")
        .unwrap()
        .stations
        .iter()
        .map(|x| [x.p[0] as f64, x.p[1] as f64])
        .collect();
    // Within the ramp's 3.2 m carriageway.
    let on_ramp = |q: [f64; 2]| {
        ramp.windows(2).any(|w| {
            let (a, b) = (w[0], w[1]);
            let ab = [b[0] - a[0], b[1] - a[1]];
            let l2 = (ab[0] * ab[0] + ab[1] * ab[1]).max(1e-9);
            let t = (((q[0] - a[0]) * ab[0] + (q[1] - a[1]) * ab[1]) / l2).clamp(0., 1.);
            let d = ((a[0] + ab[0] * t - q[0]).powi(2) + (a[1] + ab[1] * t - q[1]).powi(2)).sqrt();
            d < 1.55
        })
    };
    // The host's carriageway, and the slip lane beside it: full 3.2 m wide
    // for 30 m from the merge at x = 40, then tapering over 20 m.
    let on_host = |q: [f64; 2]| {
        let slip = if (40.0..90.0).contains(&q[0]) {
            3.2 * (1. - ((q[0] - 70.) / 20.).clamp(0., 1.))
        } else {
            0.
        };
        q[1].abs() < 5.35 || (q[1] > 5.45 && q[1] < 5.4 + slip - 0.05)
    };
    let walks = data(&editor.project, "walks");
    // The ramp's walks, and the host's sidewalk on the ramp's side near it
    // (its crossing over the ramp's mouth aside).
    let ramp_walks: Vec<&Value> = walks
        .iter()
        .filter(|w| {
            w["owner"] == "ramp"
                || (w["owner"] == host.as_str() && w["kind"] == "sidewalk" && {
                    let (a, b) = (point(&w["a"]), point(&w["b"]));
                    a[2] > 0. && (-60.0..100.0).contains(&a[0].min(b[0]))
                })
        })
        .collect();
    assert!(!ramp_walks.is_empty());
    for w in ramp_walks {
        let (a, b) = (point(&w["a"]), point(&w["b"]));
        for k in 0..=20 {
            let t = k as f64 / 20.;
            let q = [a[0] + (b[0] - a[0]) * t, a[2] + (b[2] - a[2]) * t];
            assert!(!on_ramp(q) && !on_host(q), "{q:?} on paving: {w}");
        }
    }
    // And still one piece.
    assert_eq!(pieces(&walks), 1, "{walks:?}");
}

#[test]
fn the_drawn_sidewalk_and_its_walk_stop_together_clear_of_the_ramp() {
    let (editor, host) = ramp_city();
    let net = network(&editor.project);
    let ramp: Vec<[f32; 2]> = net
        .roads
        .iter()
        .find(|r| r.id == "ramp")
        .unwrap()
        .stations
        .iter()
        .map(|x| x.p)
        .collect();
    let on_ramp = |q: [f32; 2]| {
        ramp.windows(2).any(|w| {
            let (a, b) = (w[0], w[1]);
            let ab = [b[0] - a[0], b[1] - a[1]];
            let l2 = (ab[0] * ab[0] + ab[1] * ab[1]).max(1e-9);
            let t = (((q[0] - a[0]) * ab[0] + (q[1] - a[1]) * ab[1]) / l2).clamp(0., 1.);
            ((a[0] + ab[0] * t - q[0]).powi(2) + (a[1] + ab[1] * t - q[1]).powi(2)).sqrt() < 1.55
        })
    };
    let on_slip = |q: [f32; 2]| {
        let slip = if (40.0..90.0).contains(&q[0]) {
            3.2 * (1. - ((q[0] - 70.) / 20.).clamp(0., 1.))
        } else {
            0.
        };
        q[1] > 5.45 && q[1] < 5.4 + slip - 0.05
    };
    let near = |p: &[f32; 3]| p[1] > 0.1 && p[2] > 5.3 && p[2] < 12. && p[0] > -60. && p[0] < 100.;
    let scene = crate::geometry::evaluate(&editor.project).unwrap();
    let prefix = format!("{host}#");
    let mut xs: Vec<f32> = Vec::new();
    for mesh in scene
        .meshes
        .iter()
        .filter(|m| m.entity_id == host || m.entity_id.starts_with(&prefix))
    {
        for t in mesh.indices.chunks(3) {
            let v: Vec<[f32; 3]> = t.iter().map(|&i| mesh.positions[i as usize]).collect();
            if !v.iter().all(|p| near(p)) {
                continue;
            }
            let c = [
                (v[0][0] + v[1][0] + v[2][0]) / 3.,
                (v[0][2] + v[1][2] + v[2][2]) / 3.,
            ];
            // No raised paving of the host's over the ramp or its slip lane.
            assert!(
                !on_ramp(c) && !on_slip(c),
                "{} over paving at {c:?}",
                mesh.entity_id
            );
            xs.extend(v.iter().map(|p| p[0]));
        }
    }
    // The drawn sidewalk's cut: the widest stretch with none of it.
    xs.sort_by(|a, b| a.total_cmp(b));
    let (mut lo, mut hi) = (0f32, 0f32);
    for w in xs.windows(2) {
        if w[1] - w[0] > hi - lo {
            (lo, hi) = (w[0], w[1]);
        }
    }
    assert!(hi - lo > 5., "{lo}..{hi}");
    // The walk's crossing over the ramp's mouth spans the same cut.
    let walks = data(&editor.project, "walks");
    let cut = walks
        .iter()
        .find(|w| w["owner"] == host.as_str() && w["kind"] == "crossing" && point(&w["a"])[2] > 0.)
        .unwrap();
    let (a, b) = (point(&cut["a"])[0] as f32, point(&cut["b"])[0] as f32);
    let (a, b) = (a.min(b), a.max(b));
    assert!(
        (a - lo).abs() < 0.1 && (b - hi).abs() < 0.1,
        "walk {a}..{b}, drawn {lo}..{hi}"
    );
}
