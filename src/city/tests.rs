use super::{edit, road::Axis, road::Network, *};
use crate::{BrushOperation, Command, Editor, geometry::evaluate, shaping};
use serde_json::{Value, json};

fn shape(editor: &mut Editor, ops: Value) {
    let ops: Vec<shaping::ShapeOp> = serde_json::from_value(ops).unwrap();
    let commands = shaping::apply(&editor.project, &ops).unwrap();
    editor.apply(commands).unwrap();
}

fn roads(ops: Value) -> Editor {
    let mut editor = Editor::new(Project::new("city")).unwrap();
    shape(&mut editor, ops);
    editor
}

fn road(id: &str, points: Value) -> Value {
    json!({"op": "road", "id": id, "points": points})
}

#[test]
fn a_curve_eases_between_its_straights() {
    let axis = Axis::new(&[[0., 0.], [100., 0.], [100., 100.]], 30., 15.);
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
    let network = Network::new(&editor.project);
    assert_eq!(network.roads.len(), 4);
    assert_eq!(network.nodes.len(), 5);
    assert!(network.nodes.values().any(|n| n.degree() == 4));
    assert!(network.warnings.is_empty(), "{:?}", network.warnings);
    // Street half width 5.4 plus a 5 m curb return.
    for r in &network.roads {
        let cut = r.setback[0].max(r.setback[1]);
        assert!((cut - 10.4).abs() < 0.01, "{cut}");
    }
    // Every way in turns three ways out.
    let lanes = network.lanes();
    assert_eq!(lanes.iter().filter(|l| l.next.len() == 3).count(), 4);
    assert!(!evaluate(&editor.project).unwrap().meshes.is_empty());
}

#[test]
fn a_high_road_passes_over() {
    let editor = roads(json!([
        road("a", json!([[-50, 0, 0], [50, 0, 0]])),
        road("b", json!([[0, 6, -50], [0, 6, 50]])),
    ]));
    assert_eq!(Network::new(&editor.project).roads.len(), 2);
}

#[test]
fn roads_enclose_blocks() {
    let editor = roads(json!([
        road("n", json!([[-60, 0, -40], [60, 0, -40]])),
        road("s", json!([[-60, 0, 40], [60, 0, 40]])),
        road("w", json!([[-40, 0, -60], [-40, 0, 60]])),
        road("e", json!([[40, 0, -60], [40, 0, 60]])),
    ]));
    let blocks = edit::blocks(&editor.project);
    assert_eq!(blocks.len(), 1);
    // 80 m square less the half width and sidewalk of each side.
    let side = 80. - 2. * (5.4 + 2.5);
    assert!((blocks[0].area_m2 - side * side).abs() < 1.);
}

#[test]
fn prefab_copies_follow_their_master() {
    let mut editor = Editor::new(Project::new("p")).unwrap();
    let mut master = Entity::new(
        "box",
        "box",
        EntityKind::Brush {
            operation: BrushOperation::Add,
            size: [2., 1., 1.],
            material: None,
            targets: vec![],
            mapping: Default::default(),
            faces: Default::default(),
            shape: Default::default(),
        },
    );
    master.group = Some("kit".into());
    master.transform.translation = [10., 0.5, 0.];
    editor
        .apply(vec![Command::Put {
            entity: master.clone(),
        }])
        .unwrap();
    shape(
        &mut editor,
        json!([{"op": "prefab_place", "id": "copy", "prefab": "kit", "at": [0, 0, 20],
                "yaw": std::f32::consts::FRAC_PI_2}]),
    );
    let extent = |editor: &Editor| {
        let scene = evaluate(&editor.project).unwrap();
        let mesh = scene.meshes.iter().find(|m| m.entity_id == "copy").unwrap();
        std::array::from_fn::<_, 3, _>(|i| {
            let axis = mesh.positions.iter().map(|p| p[i]);
            axis.clone().fold(f32::MIN, f32::max) - axis.fold(f32::MAX, f32::min)
        })
    };
    let turned = extent(&editor);
    assert!((turned[0] - 1.).abs() < 1e-3 && (turned[2] - 2.).abs() < 1e-3);
    if let EntityKind::Brush { size, .. } = &mut master.kind {
        size[1] = 3.;
    }
    master.revision = editor.project.entities["box"].revision;
    editor.apply(vec![Command::Put { entity: master }]).unwrap();
    assert!((extent(&editor)[1] - 3.).abs() < 1e-3);
}

#[test]
fn composed_turns_match_turning_twice() {
    let outer = Transform {
        translation: [1., 2., 3.],
        rotation: [0.4, 0.9, -0.3],
        scale: [2.; 3],
    };
    let child = Transform {
        translation: [0.5, 0., 1.],
        rotation: [-0.7, 0.2, 1.1],
        scale: [1.; 3],
    };
    let both = compose(&outer, [0.; 3], &child);
    let p = [0.3, -0.8, 0.6];
    let once = transformed(p, &both);
    let twice = transformed(transformed(p, &child), &outer);
    for i in 0..3 {
        assert!((once[i] - twice[i]).abs() < 1e-4, "{once:?} {twice:?}");
    }
}

#[test]
fn a_building_has_floors_and_a_roof() {
    let mut editor = Editor::new(Project::new("b")).unwrap();
    let building = Entity::new(
        "tower",
        "tower",
        EntityKind::Building {
            footprint: vec![
                [0., 0.],
                [12., 0.],
                [12., 6.],
                [6., 6.],
                [6., 12.],
                [0., 12.],
            ],
            facade: Facade {
                floors: 3,
                ..Default::default()
            },
        },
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
    let network = Network::new(&editor.project);
    assert!(network.warnings.is_empty(), "{:?}", network.warnings);
    // Every path across turns the same way round the island.
    for lane in network.lanes().iter().filter(|l| l.turn.is_some()) {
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
fn turn_lanes_take_the_turns() {
    let editor = roads(json!([
        {"op": "road", "id": "a", "preset": "boulevard", "points": [[-120, 0, 0], [120, 0, 0]]},
        {"op": "road", "id": "b", "preset": "boulevard", "points": [[0, 0, -120], [0, 0, 120]]},
        {"op": "road_junction", "at": [0, 0], "control": "signals"},
    ]));
    let network = Network::new(&editor.project);
    let lanes = network.lanes();
    let pockets: Vec<_> = lanes
        .iter()
        .filter(|l| l.turn == Some("left") && l.beside.is_some())
        .collect();
    assert_eq!(pockets.len(), 4);
    for pocket in pockets {
        assert!(!pocket.next.is_empty());
        assert!(pocket.next.iter().all(|&n| lanes[n].turn == Some("left")));
    }
    let signals = network.signals();
    assert_eq!(signals.len(), 1);
    assert_eq!(
        [signals[0].phases[0].len(), signals[0].phases[1].len()],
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
    let network = Network::new(&editor.project);
    assert!(network.warnings.is_empty(), "{:?}", network.warnings);
    let ramps: Vec<_> = network.roads.iter().filter(|r| r.slip.is_some()).collect();
    assert_eq!(ramps.len(), 4);
    assert_eq!(ramps.iter().filter(|r| r.slip.unwrap().exit).count(), 2);
    for ramp in ramps {
        // Down from the bridge to the highway.
        assert!((ramp.axis.stations[0].y - 7.).abs() < 0.2);
        assert!(ramp.axis.stations.last().unwrap().y.abs() < 0.2);
        assert!(ramp.axis.max_grade() < 0.12, "{}", ramp.axis.max_grade());
    }
    assert!(
        network
            .lanes()
            .iter()
            .any(|l| l.on.starts_with('x') && l.beside.is_some())
    );
    assert!(evaluate(&editor.project).is_ok());
}

#[test]
fn a_route_goes_round_a_hill() {
    let editor = roads(json!([
        {"op": "terrain_create", "id": "land", "center": [0, 0, 0], "size": [200, 200], "spacing": 4},
        {"op": "terrain_sculpt", "id": "land", "mode": "raise", "at": [0, 0], "radius": 50, "amount": 25},
        {"op": "road_route", "id": "pass", "terrain": "land", "from": [-90, 0], "to": [90, 0], "max_grade": 0.08},
    ]));
    let network = Network::new(&editor.project);
    let road = &network.roads[0];
    assert!(road.axis.length > 185., "{}", road.axis.length);
    assert!(road.axis.max_grade() < 0.1, "{}", road.axis.max_grade());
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
            .is_some_and(|m| m.starts_with("road:") && m.contains("\"marks\":[{"))
    }));
}

#[test]
fn a_banked_curve_raises_its_outside() {
    let editor = roads(json!([
        {"op": "road", "id": "race", "points": [[-80, 0, 0], [0, 0, 0], [0, 0, 80]],
         "profile": {"bank": 25, "sidewalk": 0}},
    ]));
    let network = Network::new(&editor.project);
    let axis = &network.roads[0].axis;
    let middle = axis.sample(axis.length / 2.);
    // This curve turns right, so the left edge is the high one.
    assert!(middle.point(-4., 0.)[1] > middle.point(4., 0.)[1] + 1.);
    assert!(middle.point(4., 0.)[1] > -0.5);
    assert!(axis.sample(0.).tilt == 0.);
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
            crate::EntityKind::Stunt {
                piece: serde_json::from_value(piece).unwrap(),
            },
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
        let Ok(Some(crate::material::Surface::Road(road))) = surface else {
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
    let network = Network::new(&editor.project);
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
        assert!(ramp.axis.max_grade() < 0.12, "{}", ramp.axis.max_grade());
    }
    let lanes = network.lanes();
    assert_eq!(
        lanes
            .iter()
            .filter(|l| l.leaves.is_some() && l.beside.is_some())
            .count(),
        8
    );
    assert!(evaluate(&editor.project).is_ok());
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
    let radii: std::collections::BTreeSet<i32> = Network::new(&editor.project)
        .lanes()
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
    let network = Network::new(&editor.project);
    assert!(network.warnings.is_empty(), "{:?}", network.warnings);
    let host = network
        .roads
        .iter()
        .position(|r| r.entity.id == "a-1")
        .unwrap();
    let slip = network
        .roads
        .iter()
        .filter_map(|r| r.slip)
        .find(|s| s.host == host)
        .unwrap();
    // Alongside the lane, no raised paving lies where cars now drive.
    let along = network.roads[host].axis.sample(slip.s + slip.way * 30.);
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
    let used = warnings
        .iter()
        .find(|w| w.starts_with("placeholder"))
        .unwrap();
    for kind in ["barrier", "pier_column", "pier_cap", "lamp"] {
        assert!(used.contains(kind), "{used}");
    }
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
    let used = warnings
        .iter()
        .find(|w| w.starts_with("placeholder"))
        .unwrap();
    for kind in ["parked_car", "cone", "utility_pole"] {
        assert!(used.contains(kind), "{used}");
    }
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
        Network::new(&editor.project).roads[0].axis.max_grade()
    };
    assert!(grade(Value::Null) > 0.2);
    assert!(grade(json!(0.08)) < 0.1, "{}", grade(json!(0.08)));
}
