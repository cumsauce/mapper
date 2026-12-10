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
    let crossings: Vec<&Value> = walks.iter().filter(|w| w["kind"] == "crossing").collect();
    assert_eq!(crossings.len(), 4, "{crossings:?}");
    assert!(crossings.iter().all(|w| w["signal"].is_string()));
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
    assert_eq!(report["crossing_count"].as_f64(), Some(4.));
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
