//! The shipped Luau compiles and runs on an empty map.
use super::*;
use crate::EntityKind;

#[test]
fn shipped_scripts_compile() {
    let plugins = crate::plugin::registry::preinstalled();
    let files = plugins.iter().flat_map(|p| p.files.iter());
    for (name, text) in files.filter(|(n, _)| n.ends_with(".luau")) {
        let lua = Lua::new();
        lua.load(text.as_str())
            .set_name(name.as_str())
            .into_function()
            .unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

#[test]
fn shipped_generators_load_and_run_on_nothing() {
    let project = Project::new("empty");
    for generator in
        crate::plugin::registry::Active::new(crate::plugin::registry::preinstalled().to_vec())
            .generators()
            .map(|(g, _)| g.clone())
            .collect::<Vec<_>>()
            .iter()
    {
        let made = run(&project, generator).unwrap_or_else(|e| panic!("{}: {e}", generator.plugin));
        assert!(made.entities.is_empty());
    }
}

fn town(prefix: &str, buildings: u8) -> Project {
    use crate::{Editor, shaping};
    let ops = serde_json::json!([
        {"op": "road", "id": format!("{prefix}r"), "points": [[0, 0, -10], [200, 0, -10]]},
    ]);
    let ops: Vec<shaping::ShapeOp> = serde_json::from_value(ops).unwrap();
    let mut editor = Editor::new(Project::new("cache")).unwrap();
    let commands = shaping::apply(&editor.project, &ops).unwrap();
    editor.apply(commands).unwrap();
    let mut project = editor.project;
    for i in 0..buildings {
        let (x, z) = (f32::from(i) * 40., 10.);
        let kind = EntityKind::from_value(serde_json::json!({"type": "building",
            "footprint": [[x, z], [x + 30., z], [x + 30., z + 30.], [x, z + 30.]]}))
        .unwrap();
        let id = format!("{prefix}b{i}");
        project
            .entities
            .insert(id.clone(), Entity::new(id, "b", kind));
    }
    project
}

fn lowered(project: &Project) -> (usize, serde_json::Value) {
    let before = RUNS.get();
    let (lowered, warnings) = crate::generate::lower(project);
    let value = serde_json::to_value((&lowered.entities, warnings)).unwrap();
    (RUNS.get() - before, value)
}

#[test]
fn repeat_lowering_comes_from_the_cache() {
    let mut project = town("cache_test_", 4);
    let (cold_runs, cold) = lowered(&project);
    // The roads as their shards, and one run per building.
    assert_eq!(cold_runs, crate::generate::SHARDS as usize + 4);
    // A repeat runs no generator (a count, not a timing, so load cannot
    // fail it) and gives the same result.
    let (warm_runs, warm) = lowered(&project);
    assert_eq!(warm_runs, 0);
    assert_eq!(cold, warm);

    // Moving one building re-runs only it, and matches an uncached run.
    let moved = project.entities.get_mut("cache_test_b2").unwrap();
    let EntityKind::Custom { data, .. } = &mut moved.kind else {
        unreachable!()
    };
    let x = &mut data["footprint"][0][0];
    *x = (x.as_f64().unwrap() - 3.).into();
    let (runs, edited) = lowered(&project);
    assert_eq!(runs, 1);
    assert_ne!(edited, warm);
    let fresh = &project;
    let mut uncached = Vec::new();
    for generator in
        crate::plugin::registry::Active::new(crate::plugin::registry::preinstalled().to_vec())
            .generators()
            .map(|(g, _)| g.clone())
            .collect::<Vec<_>>()
            .iter()
    {
        if fresh
            .entities
            .values()
            .any(|e| generator.kinds.iter().any(|k| k == cache::tag(&e.kind)))
        {
            uncached.extend(run(fresh, generator).unwrap().entities);
        }
    }
    let cached = generate(fresh).entities;
    assert_eq!(
        serde_json::to_value(&cached).unwrap(),
        serde_json::to_value(&uncached).unwrap()
    );
}

/// `cargo test --release --lib generate::tests::speed -- --ignored --nocapture`
#[test]
#[ignore]
fn speed() {
    use crate::{Editor, shaping};
    let mut ops = Vec::new();
    for i in 0..10 {
        let at = f64::from(i) * 80.;
        ops.push(serde_json::json!({"op": "road", "id": format!("h{i}"),
            "points": [[0, 0, at], [800, 0, at]]}));
        ops.push(serde_json::json!({"op": "road", "id": format!("v{i}"),
            "points": [[at, 0, 0], [at, 0, 800]]}));
    }
    ops.push(serde_json::json!({"op": "road_junction", "at": [320, 320], "control": "signals"}));
    let ops: Vec<shaping::ShapeOp> = serde_json::from_value(ops.into()).unwrap();
    let mut editor = Editor::new(Project::new("bench")).unwrap();
    let commands = shaping::apply(&editor.project, &ops).unwrap();
    editor.apply(commands).unwrap();
    for i in 0..40_u8 {
        let (x, z) = (f32::from(i % 8) * 80. + 20., f32::from(i / 8) * 80. + 20.);
        let kind = EntityKind::from_value(serde_json::json!({"type": "building",
            "footprint": [[x, z], [x + 30., z], [x + 30., z + 30.], [x, z + 30.]]}))
        .unwrap();
        let id = format!("b{i}");
        editor
            .project
            .entities
            .insert(id.clone(), Entity::new(id, "b", kind));
    }
    let time = || {
        let started = Instant::now();
        let n = crate::generate::lower(&editor.project).0.entities.len();
        (started.elapsed(), n)
    };
    println!("cold  {:?}", time());
    println!("warm  {:?}", time());
    for generator in
        crate::plugin::registry::Active::new(crate::plugin::registry::preinstalled().to_vec())
            .generators()
            .map(|(g, _)| g.clone())
            .collect::<Vec<_>>()
            .iter()
    {
        let started = Instant::now();
        let made = run(&editor.project, generator).map(|m| m.entities.len());
        println!(
            "  {} {:?} {:?}",
            generator.entry.lines().next().unwrap_or(""),
            started.elapsed(),
            made
        );
    }
}

#[test]
fn a_planting_reruns_for_a_road_near_it_not_one_far_off() {
    use crate::{Editor, shaping};
    let ops = serde_json::json!([
        {"op": "road", "id": "near_r", "points": [[0, 0, -10], [200, 0, -10]]},
        {"op": "road", "id": "far_r", "points": [[3000, 0, 0], [3200, 0, 0]]},
    ]);
    let ops: Vec<shaping::ShapeOp> = serde_json::from_value(ops).unwrap();
    let mut editor = Editor::new(Project::new("near")).unwrap();
    let commands = shaping::apply(&editor.project, &ops).unwrap();
    editor.apply(commands).unwrap();
    let mut project = editor.project;
    let kind = EntityKind::from_value(serde_json::json!({"type": "planting",
        "outline": [[20, 0, 0], [60, 0, 0], [60, 0, 30], [20, 0, 30]],
        "species": [{"style": "round", "weight": 1, "spacing": 6}]}))
    .unwrap();
    project
        .entities
        .insert("near_p".into(), Entity::new("near_p", "p", kind));
    let _ = lowered(&project);
    // The road's nodes, by the road's `from`.
    let node_of = |project: &Project, road: &str| {
        project
            .entities
            .values()
            .find(|e| {
                matches!(&e.kind, EntityKind::Custom { data, .. }
                    if e.id.starts_with(road) && data.get("from").is_some())
            })
            .and_then(|e| match &e.kind {
                EntityKind::Custom { data, .. } => data["from"].as_str().map(str::to_owned),
                _ => None,
            })
            .unwrap()
    };
    let far = node_of(&project, "far_r");
    project
        .entities
        .get_mut(&far)
        .unwrap()
        .transform
        .translation[0] += 5.;
    let (far_runs, _) = lowered(&project);
    let near = node_of(&project, "near_r");
    project
        .entities
        .get_mut(&near)
        .unwrap()
        .transform
        .translation[2] += 5.;
    let (near_runs, _) = lowered(&project);
    // Both re-run the roads; only the near node re-runs the planting.
    assert_eq!(near_runs, far_runs + 1, "far {far_runs}, near {near_runs}");
}
