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
