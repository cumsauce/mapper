//! Road features of the city plugin: bus lanes, trams (rails, poles and
//! wires, at junctions and round roundabouts), speed bumps, level crossings,
//! turnarounds, footpaths and the kerbs' far level.
use super::city_tests::*;
use crate::{
    EntityKind, Project,
    generate::{lower, lower_data},
    geometry::evaluate,
};
use serde_json::{Value, json};

/// The `lanes` the road generator publishes, as plain JSON.
fn raw_lanes(project: &Project) -> Vec<Value> {
    lower_data(project)
        .get("lanes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn flagged(lanes: &[Value], flag: &str) -> usize {
    lanes.iter().filter(|l| l[flag] == true).count()
}

/// The IDs of everything the generators made.
fn lowered_ids(project: &Project) -> Vec<String> {
    lower(project).0.entities.keys().cloned().collect()
}

#[test]
fn bus_lanes_are_marked_in_the_lanes() {
    let editor = roads(json!([
        {"op": "road", "id": "a", "points": [[-100, 0, 0], [100, 0, 0]],
         "profile": {"bus_lane": true}},
    ]));
    let lanes = raw_lanes(&editor.project);
    // The one lane each way of a street is its bus lane.
    assert_eq!(flagged(&lanes, "bus"), 2, "{lanes:?}");
    // A width adds a lane that wide each way, outside the traffic lanes.
    let added = roads(json!([
        {"op": "road", "id": "a", "points": [[-100, 0, 0], [100, 0, 0]],
         "profile": {"bus_lane": 3.5}},
    ]));
    let lanes = raw_lanes(&added.project);
    let bus: Vec<&Value> = lanes.iter().filter(|l| l["bus"] == true).collect();
    assert_eq!(bus.len(), 2);
    // Street: 6.4 m of lanes, 2.2 m parking each side, plus 3.5 m each side.
    let report = roads_report(&added.project);
    let width = report["roads"][0]["width_m"].as_f64().unwrap();
    assert!((width - 17.8).abs() < 0.01, "{width}");
    for lane in bus {
        let z = lane["points"][0][2].as_f64().unwrap().abs();
        assert!((z - (8.9 - 2.2 - 1.75)).abs() < 0.05, "{z}");
    }
    // Two traffic lanes and two bus lanes along the road; the rest are the
    // turns back at its dead ends.
    assert_eq!(lanes.iter().filter(|l| l["turn"].is_null()).count(), 4);
}

#[test]
fn a_tram_road_has_tram_lanes_and_wires() {
    let editor = roads(json!([
        {"op": "road", "id": "t", "preset": "tram", "points": [[-100, 0, 0], [100, 0, 0]]},
        {"op": "road", "id": "s", "points": [[-100, 0, 60], [100, 0, 60]],
         "profile": {"tram": true}},
    ]));
    let lanes = raw_lanes(&editor.project);
    // The innermost lane each way of both roads.
    assert!(flagged(&lanes, "tram") >= 4, "{lanes:?}");
    // Span wires cross over the middle of each road between its poles.
    let meshes = evaluate(&editor.project).unwrap().meshes;
    for (road, z) in [("t-", 0f32), ("s-", 60.)] {
        assert!(
            meshes
                .iter()
                .filter(|m| m.entity_id.starts_with(road))
                .flat_map(|m| &m.positions)
                .any(|p| (p[2] - z).abs() < 2. && (6.2..6.4).contains(&p[1])),
            "{road}"
        );
    }
    // A road without trams has none.
    let plain = roads(json!([road("a", json!([[-100, 0, 0], [100, 0, 0]]))]));
    assert_eq!(flagged(&raw_lanes(&plain.project), "tram"), 0);
}

#[test]
fn speed_bumps_rise_between_intersections_but_not_near_them() {
    let editor = roads(json!([
        {"op": "road", "id": "a", "points": [[-100, 0, 0], [100, 0, 0]],
         "profile": {"speed_bumps": 40}},
    ]));
    let meshes = evaluate(&editor.project).unwrap().meshes;
    // The humps' tops are shader surfaces spanning curb to curb (5.4 m out),
    // so their corners stand at the curbs; the kerbs are plain colors.
    let raised = |meshes: &[crate::geometry::EvaluatedMesh]| -> Vec<[f32; 3]> {
        meshes
            .iter()
            .filter(|m| m.entity_id.starts_with("a-"))
            .filter(|m| {
                m.material
                    .as_deref()
                    .is_some_and(|m| m.starts_with("surface:"))
            })
            .flat_map(|m| m.positions.iter().copied())
            .filter(|p| p[2].abs() < 5.5 && (0.05..0.085).contains(&p[1]))
            .collect()
    };
    let humps = raised(&meshes);
    assert!(!humps.is_empty());
    assert!(humps.iter().all(|p| p[0].abs() < 100. - 14.), "{humps:?}");
    // Several of them, about 40 m apart.
    let mut middles: Vec<i32> = humps.iter().map(|p| (p[0] / 10.).round() as i32).collect();
    middles.sort();
    middles.dedup();
    assert!(middles.len() >= 4, "{middles:?}");
    // Off by default.
    let plain = roads(json!([road("a", json!([[-100, 0, 0], [100, 0, 0]]))]));
    assert!(raised(&evaluate(&plain.project).unwrap().meshes).is_empty());
}

#[test]
fn a_railway_crosses_a_road_on_the_level() {
    let editor = roads(json!([
        {"op": "road", "id": "r", "preset": "rail", "points": [[-80, 0, 0], [80, 0, 0]]},
        // Models of their own, so that each stands as an entity to count.
        {"op": "road", "id": "s", "points": [[0, 0, -80], [0, 0, 80]], "profile": {"props": {
            "crossbuck": {"asset": "crossbuck.glb"}, "rail_barrier": {"asset": "barrier.glb"}}}},
    ]));
    let net = network(&editor.project);
    assert!(net.nodes.iter().any(|&d| d == 4));
    let ids = lowered_ids(&editor.project);
    let count = |what: &str| ids.iter().filter(|id| id.contains(what)).count();
    // A crossbuck and a half barrier on each road approach, none for trains.
    assert_eq!(count("#crossbuck"), 2, "{ids:?}");
    assert_eq!(count("#rail_barrier"), 2);
    // Road lanes go on across; tracks only to tracks.
    let lanes = raw_lanes(&editor.project);
    for lane in &lanes {
        for next in lane["next"].as_array().unwrap() {
            let to = &lanes[next.as_u64().unwrap() as usize];
            assert_eq!(lane["rail"] == true, to["rail"] == true, "{lane} -> {to}");
        }
    }
    assert!(
        lanes
            .iter()
            .any(|l| l["rail"] != true && l["turn"] == "through")
    );
    assert!(lanes.iter().any(|l| l["rail"] == true));
    let report = roads_report(&editor.project);
    assert!(
        report["intersections"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["level_crossing"] == true)
    );
}

#[test]
fn a_turnaround_loops_its_lanes_round_a_bulb() {
    let editor = roads(json!([
        road("a", json!([[0, 0, 0], [80, 0, 0]])),
        {"op": "road_junction", "at": [80, 0], "control": "turnaround"},
    ]));
    let net = network(&editor.project);
    assert!(net.warnings.is_empty(), "{:?}", net.warnings);
    // The lane back round the bulb reaches well past the node.
    let lanes = lanes(&editor.project);
    let far = lanes
        .iter()
        .filter(|l| l.turn.as_deref() == Some("u_turn"))
        .flat_map(|l| &l.points)
        .map(|p| p[0])
        .fold(f32::MIN, f32::max);
    assert!(far > 86., "{far}");
    // The bulb is wider than the road and its sidewalks.
    let meshes = evaluate(&editor.project).unwrap().meshes;
    assert!(
        meshes
            .iter()
            .flat_map(|m| &m.positions)
            .any(|p| p[0] > 75. && p[2].abs() > 10.)
    );
    // A turnaround where roads go on is drawn as an intersection, and said so.
    let crossing = roads(json!([
        road("a", json!([[-80, 0, 0], [80, 0, 0]])),
        road("b", json!([[0, 0, -80], [0, 0, 80]])),
        {"op": "road_junction", "at": [0, 0], "control": "turnaround"},
    ]));
    let warnings = network(&crossing.project).warnings;
    assert!(
        warnings.iter().any(|w| w.contains("turnaround")),
        "{warnings:?}"
    );
}

#[test]
fn footpaths_and_pedestrian_streets_carry_no_traffic() {
    let editor = roads(json!([
        {"op": "road", "id": "f", "preset": "footpath", "points": [[-60, 0, 0], [60, 0, 0]]},
        {"op": "road", "id": "p", "preset": "pedestrian", "points": [[-60, 0, 50], [60, 0, 50]]},
    ]));
    assert!(raw_lanes(&editor.project).is_empty());
    let report = roads_report(&editor.project);
    let width = |i: usize| report["roads"][i]["width_m"].as_f64().unwrap();
    let widths = [width(0), width(1)];
    assert!(widths.iter().any(|w| (w - 2.5).abs() < 0.01), "{widths:?}");
    // Bollards (0.9 m) across its ends keep cars off the pedestrian street;
    // the footpath is too narrow for a car and has none.
    let meshes = evaluate(&editor.project).unwrap().meshes;
    let posts = |road: &str, z: f32, reach: f32| {
        meshes
            .iter()
            .filter(|m| m.entity_id.starts_with(road))
            .flat_map(|m| &m.positions)
            .any(|p| (p[2] - z).abs() < reach && (p[1] - 0.9).abs() < 0.02)
    };
    assert!(posts("p-", 50., 2.5));
    assert!(!posts("f-", 0., 1.2));
    // A footpath meeting a street leaves the street's lanes as they were.
    let crossing = roads(json!([
        road("s", json!([[-80, 0, 0], [80, 0, 0]])),
        {"op": "road", "id": "f", "preset": "footpath", "points": [[0, 0, -60], [0, 0, 60]]},
    ]));
    let lanes = raw_lanes(&crossing.project);
    assert!(!lanes.is_empty());
    assert!(lanes.iter().all(|l| {
        let on = l["on"].as_str().unwrap();
        !on.starts_with("f-") || on.contains("node")
    }));
}

#[test]
fn kerbs_have_a_plain_far_level() {
    let editor = roads(json!([
        road("a", json!([[-80, 0, 0], [80, 0, 0]])),
        road("b", json!([[0, 0, -80], [0, 0, 80]])),
    ]));
    let (lowered, _) = lower(&editor.project);
    let patches = |detail: crate::Detail| -> Vec<(&String, usize)> {
        lowered
            .entities
            .iter()
            .filter_map(|(id, e)| match &e.kind {
                EntityKind::MeshPatch {
                    indices, detail: d, ..
                } if *d == detail => Some((id, indices.len() / 3)),
                _ => None,
            })
            .collect()
    };
    let near = patches(crate::Detail::Near);
    let far = patches(crate::Detail::Far);
    assert!(
        near.iter()
            .any(|(id, _)| id.starts_with("a-") && id.contains("#kerb#"))
    );
    assert!(
        far.iter()
            .any(|(id, _)| id.starts_with("a-") && id.contains("#far-"))
    );
    // The stand-in is much lighter than the stones.
    let sum = |list: &[(&String, usize)]| list.iter().map(|(_, n)| n).sum::<usize>();
    assert!(
        sum(&far) * 4 < sum(&near),
        "far {} near {}",
        sum(&far),
        sum(&near)
    );
    // Close up the stones are drawn and the stand-in is not.
    let meshes = evaluate(&editor.project).unwrap().meshes;
    assert!(meshes.iter().all(|m| m.detail != crate::Detail::Far));
}

/// The triangle marks painted into a node's pavement (entities named
/// `…-node…`), each its three corners in world `[x, z]`.
fn junction_marks(project: &Project) -> Vec<[[f64; 2]; 3]> {
    let mut out = Vec::new();
    for mesh in evaluate(project).unwrap().meshes {
        let Some(material) = mesh.material.as_deref() else {
            continue;
        };
        let Some(json) = material.strip_prefix("surface:") else {
            continue;
        };
        if !mesh.entity_id.contains("node") {
            continue;
        }
        let sheet: Value = serde_json::from_str(json).unwrap();
        for mark in sheet["recipe"]["marks"].as_array().into_iter().flatten() {
            if mark["kind"] != 2 {
                continue;
            }
            let n = |v: &Value| v.as_f64().unwrap();
            let (r, q) = (&mark["rect"], &mark["repeat"]);
            out.push([
                [n(&r[0]), n(&r[1])],
                [n(&r[2]), n(&r[3])],
                [n(&q[0]), n(&q[1])],
            ]);
        }
    }
    out
}

#[test]
fn tram_rails_run_on_across_a_junction_of_tram_roads() {
    let editor = roads(json!([
        {"op": "road", "id": "a", "preset": "tram", "points": [[-80, 0, 0], [80, 0, 0]]},
        {"op": "road", "id": "b", "preset": "tram", "points": [[0, 0, -80], [0, 0, 80]]},
    ]));
    let marks = junction_marks(&editor.project);
    // Tracks 1.75 m either side of each road's middle, so rails from 1.03
    // to 2.47 m out, straight through the middle of the junction both ways.
    let rail = |v: f64| (0.95..2.55).contains(&v.abs());
    // A mark reaching across the middle along axis `k`, at a rail's offset.
    let across = |k: usize| {
        marks.iter().any(|t| {
            let lo = t.iter().map(|p| p[k]).fold(f64::MAX, f64::min);
            let hi = t.iter().map(|p| p[k]).fold(f64::MIN, f64::max);
            lo < -1. && hi > 1. && t.iter().all(|p| rail(p[1 - k]))
        })
    };
    assert!(across(0), "{marks:?}");
    assert!(across(1));
    // The contact wire runs on over the junction too, drawn with it.
    let meshes = evaluate(&editor.project).unwrap().meshes;
    assert!(meshes.iter().any(|m| {
        m.entity_id.contains("node") && m.positions.iter().any(|p| (5.7..5.9).contains(&p[1]))
    }));
    // A tram street ending at a street without trams keeps its rails out.
    let tee = roads(json!([
        {"op": "road", "id": "t", "preset": "tram", "points": [[-80, 0, 0], [0, 0, 0]]},
        road("s", json!([[0, 0, -80], [0, 0, 80]])),
    ]));
    assert!(junction_marks(&tee.project).is_empty());
}

/// Every vertex of the meshes drawn for road nodes.
fn node_vertices(project: &Project) -> Vec<[f32; 3]> {
    evaluate(project)
        .unwrap()
        .meshes
        .into_iter()
        .filter(|m| m.entity_id.contains("node"))
        .flat_map(|m| m.positions)
        .collect()
}

#[test]
fn tram_poles_stand_on_the_corners_of_a_tram_junction() {
    let editor = roads(json!([
        {"op": "road", "id": "a", "preset": "tram", "points": [[-80, 0, 0], [80, 0, 0]]},
        {"op": "road", "id": "b", "preset": "tram", "points": [[0, 0, -80], [0, 0, 80]]},
    ]));
    let vertices = node_vertices(&editor.project);
    // Pole tops (7 m over the curb), one on each corner, off both roads.
    let tops: Vec<_> = vertices
        .iter()
        .filter(|p| (6.9..7.4).contains(&p[1]))
        .collect();
    assert!(!tops.is_empty());
    assert!(
        tops.iter().all(|p| p[0].abs() > 3. && p[2].abs() > 3.),
        "{tops:?}"
    );
    let quadrants: std::collections::BTreeSet<_> =
        tops.iter().map(|p| (p[0] > 0., p[2] > 0.)).collect();
    assert_eq!(quadrants.len(), 4);
    // Span wires between them over the junction.
    assert!(vertices.iter().any(|p| (6.2..6.4).contains(&p[1])));
    // A street without trams has none at its junctions.
    let plain = roads(json!([
        road("a", json!([[-80, 0, 0], [80, 0, 0]])),
        road("b", json!([[0, 0, -80], [0, 0, 80]])),
    ]));
    assert!(
        node_vertices(&plain.project)
            .iter()
            .all(|p| !(6.9..7.4).contains(&p[1]))
    );
}

#[test]
fn tram_rails_go_round_a_roundabout_of_tram_roads() {
    let editor = roads(json!([
        {"op": "road", "id": "a", "preset": "tram", "points": [[-90, 0, 0], [90, 0, 0]]},
        {"op": "road", "id": "b", "preset": "tram", "points": [[0, 0, -90], [0, 0, 90]]},
        {"op": "road_junction", "at": [0, 0], "control": "roundabout"},
    ]));
    let net = network(&editor.project);
    assert!(
        net.warnings.iter().all(|w| !w.contains("tram")),
        "{:?}",
        net.warnings
    );
    // The island is 8 m and the ring 13 m, so the tram lanes' circle is
    // 10.5 m round: rails on it all the way round.
    let marks = junction_marks(&editor.project);
    let radius = |p: &[f64; 2]| (p[0] * p[0] + p[1] * p[1]).sqrt();
    let bins: std::collections::BTreeSet<_> = marks
        .iter()
        .filter(|t| t.iter().all(|p| (radius(p) - 10.5).abs() < 0.9))
        .map(|t| (t[0][1].atan2(t[0][0]).to_degrees() / 10.).floor() as i32)
        .collect();
    assert!(bins.len() >= 34, "{bins:?}");
    // Rails run in from the legs too, outside the ring.
    assert!(marks.iter().any(|t| t.iter().all(|p| radius(p) > 14.)));
    // Wires over them, and poles on the island holding them.
    let vertices = node_vertices(&editor.project);
    assert!(vertices.iter().any(|p| (5.7..5.9).contains(&p[1])));
    assert!(
        vertices
            .iter()
            .any(|p| { (6.9..7.4).contains(&p[1]) && (p[0] * p[0] + p[2] * p[2]).sqrt() < 8. })
    );
}
