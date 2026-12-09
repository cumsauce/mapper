//! The shipped Luau compiles and runs on an empty map.
use super::*;
use crate::EntityKind;

#[test]
fn shipped_scripts_compile() {
    for (name, text) in embedded::FILES.iter().filter(|(n, _)| n.ends_with(".luau")) {
        let lua = Lua::new();
        lua.load(*text)
            .set_name(*name)
            .into_function()
            .unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

#[test]
fn shipped_generators_load_and_run_on_nothing() {
    let project = Project::new("empty");
    for generator in shipped() {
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
    let started = Instant::now();
    let (cold_runs, cold) = lowered(&project);
    let cold_time = started.elapsed();
    // One road run, one per building.
    assert_eq!(cold_runs, 5);
    let started = Instant::now();
    let (warm_runs, warm) = lowered(&project);
    let warm_time = started.elapsed();
    assert_eq!(warm_runs, 0);
    assert_eq!(cold, warm);
    assert!(warm_time * 4 < cold_time, "{warm_time:?} vs {cold_time:?}");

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
    for generator in shipped() {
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
    for generator in shipped() {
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

/// The sign font lays words out in columns of five pixels and a gap.
#[test]
fn words_are_laid_out_in_columns() {
    let generator = Generator {
        plugin: "test".into(),
        kinds: vec!["stunt".into()],
        entry: r#"return function(ctx)
            local font = require("font")
            local width, rows = font.runs("EXIT")
            local _, empty = font.runs("")
            local blank = true
            for _, row in empty do
                if #row > 0 then blank = false end
            end
            ctx.out.data("exit", {width = width, rows = rows, blank = blank})
        end"#
            .into(),
        modules: shipped()[0].modules.clone(),
        per_entity: false,
        docs: Default::default(),
        validator: None,
        exports: Vec::new(),
    };
    let made = run(&Project::new("t"), &generator).unwrap();
    let got = &made.data["exit"];
    assert_eq!(got["width"], 23);
    let rows = got["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 7);
    // The top bar of the E, and the T's bar at its own column.
    assert_eq!(rows[0][0], serde_json::json!([0, 5]));
    assert!(
        rows[0]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!([18, 5]))
    );
    assert_eq!(got["blank"], true);
}
