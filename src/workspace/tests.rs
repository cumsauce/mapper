fn put_marker(id: &str, name: &str) -> crate::Command {
    let mut entity = crate::Entity::new(
        id,
        name,
        crate::EntityKind::Marker {
            category: "spawn".into(),
        },
    );
    entity.name = name.into();
    crate::Command::Put { entity }
}

#[test]
fn a_new_edit_ends_redo_and_a_no_op_is_not_a_step() {
    let mut w = super::Workspace::new(None).unwrap();
    let you = || "You".to_string();
    w.edit(you(), "a".into(), vec![put_marker("a", "a")])
        .unwrap();
    assert_eq!(w.history(you(), false), Ok(true));
    w.edit(you(), "b".into(), vec![put_marker("b", "b")])
        .unwrap();
    assert_eq!(w.history(you(), true), Ok(false));
    w.edit(you(), "same".into(), vec![put_marker("b", "b")])
        .unwrap();
    assert_eq!(w.history(you(), false), Ok(true));
    assert!(w.editor.project.entities.is_empty());
}

#[test]
fn someone_elses_later_change_skips_one_step_instead_of_blocking() {
    let mut w = super::Workspace::new(None).unwrap();
    let you = || "You".to_string();
    w.edit(you(), "a".into(), vec![put_marker("a", "a")])
        .unwrap();
    w.edit(you(), "b".into(), vec![put_marker("b", "b")])
        .unwrap();
    w.edit(
        "agent".into(),
        "rename".into(),
        vec![put_marker("b", "theirs")],
    )
    .unwrap();
    assert!(
        w.history(you(), false)
            .unwrap_err()
            .starts_with("Skipped one undo")
    );
    assert_eq!(w.history(you(), false), Ok(true));
    assert_eq!(w.editor.project.entities.keys().collect::<Vec<_>>(), ["b"]);
}

#[test]
fn a_world_change_and_its_entities_are_one_step_and_so_is_accepting() {
    let mut w = super::Workspace::new(None).unwrap();
    let you = || "You".to_string();
    let mut world = w.editor.project.world.clone();
    world.atmosphere = Some(crate::Atmosphere::preset(crate::Planet::Earth));
    w.change_world(you(), world, vec![put_marker("sun", "Sun")])
        .unwrap();
    assert_eq!(w.history(you(), false), Ok(true));
    assert!(w.editor.project.world.atmosphere.is_none());
    assert!(w.editor.project.entities.is_empty());
    assert_eq!(w.history(you(), true), Ok(true));
    assert!(w.editor.project.world.atmosphere.is_some());
    assert_eq!(w.editor.project.entities.len(), 1);

    let id = w
        .propose("agent".into(), "c".into(), vec![put_marker("c", "c")])
        .unwrap();
    w.review(id, true).unwrap();
    assert_eq!(w.history(you(), false), Ok(true));
    assert!(!w.editor.project.entities.contains_key("c"));
}

#[test]
fn undo_survives_awkward_floats() {
    let mut workspace = super::Workspace::new(None).unwrap();
    let mut entity = crate::Entity::new(
        "a",
        "a",
        crate::EntityKind::Marker {
            category: "spawn".into(),
        },
    );
    workspace
        .edit(
            "You".into(),
            "add".into(),
            vec![crate::Command::Put {
                entity: entity.clone(),
            }],
        )
        .unwrap();
    for step in 1..400 {
        entity.transform.translation =
            [step as f32 * 0.1137, (step as f32).sin(), 1. / step as f32];
        workspace
            .edit(
                "You".into(),
                "move".into(),
                vec![crate::Command::Put {
                    entity: entity.clone(),
                }],
            )
            .unwrap();
        assert_eq!(
            workspace.history("You".into(), false),
            Ok(true),
            "undo {step}"
        );
        assert_eq!(
            workspace.history("You".into(), true),
            Ok(true),
            "redo {step}"
        );
    }
}

#[test]
fn a_sun_path_aims_the_sun_light_in_the_same_edit() {
    let mut workspace = super::Workspace::new(None).unwrap();
    let light = crate::Entity::new(
        "sun",
        "Sun",
        crate::EntityKind::Light {
            light_type: crate::LightType::Directional,
            color: [1.; 3],
            intensity: 1.,
            range: 0.,
        },
    );
    workspace
        .edit(
            "You".into(),
            "sun".into(),
            vec![crate::Command::Put { entity: light }],
        )
        .unwrap();
    let mut world = workspace.editor.project.world.clone();
    let mut air = crate::Atmosphere::preset(crate::Planet::Custom);
    // Local noon on the equator at an equinox: straight overhead.
    let path = crate::SunPath {
        rotation_deg: 0.,
        orbit_deg: 0.,
        latitude_deg: 0.,
        ..Default::default()
    };
    assert!((path.elevation_deg() - 90.).abs() < 0.1);
    air.sun = Some(path);
    world.atmosphere = Some(air);
    workspace.set_world("You".into(), world).unwrap();
    let sun = &workspace.editor.project.entities["sun"];
    assert!((sun.transform.rotation[0] + std::f32::consts::FRAC_PI_2).abs() < 1e-3);
    assert!(
        matches!(sun.kind, crate::EntityKind::Light { intensity, .. } if intensity == 130_000.)
    );
}

#[test]
fn atmosphere_can_be_added_removed_and_added_again() {
    let mut workspace = super::Workspace::new(None).unwrap();
    for planet in [
        Some(crate::Planet::Mars),
        None,
        Some(crate::Planet::Earth),
        None,
    ] {
        let mut world = workspace.editor.project.world.clone();
        world.atmosphere = planet.map(crate::Atmosphere::preset);
        workspace.set_world("test".into(), world.clone()).unwrap();
        assert_eq!(workspace.editor.project.world, world);
    }
}
use super::*;
use crate::{Entity, EntityKind};
fn marker() -> Entity {
    Entity::new(
        "one",
        "one",
        EntityKind::Marker {
            category: "spawn".into(),
        },
    )
}
#[test]
fn proposal_save_reopen_review_and_history() {
    let file = std::env::temp_dir().join(format!("mapper-collab-{}.map", Uuid::new_v4()));
    let mut w = Workspace::new(None).unwrap();
    w.edit(
        "alice".into(),
        "add".into(),
        vec![Command::Put { entity: marker() }],
    )
    .unwrap();
    let mut entity = w.editor.project.entities["one"].clone();
    entity.hidden = true;
    let id = w
        .propose("alice".into(), "hide".into(), vec![Command::Put { entity }])
        .unwrap();
    w.save(Some(file.clone())).unwrap();
    let mut restored = Workspace::new(Some(file.clone())).unwrap();
    assert_eq!(restored.proposals().len(), 1);
    restored.review(id, true).unwrap();
    assert!(restored.editor.project.entities["one"].hidden);
    assert!(restored.history("You".into(), false).unwrap());
    assert!(!restored.editor.project.entities["one"].hidden);
    assert!(restored.history("You".into(), true).unwrap());
    assert!(restored.editor.project.entities["one"].hidden);
    std::fs::remove_file(file).unwrap();
}
#[test]
fn edit_from_drag_start_merges_independent_changes_and_reports_conflicts() {
    let mut workspace = Workspace::new(None).unwrap();
    workspace
        .edit(
            "host".into(),
            "add".into(),
            vec![Command::Put { entity: marker() }],
        )
        .unwrap();
    let base = workspace.edit_base();
    let mut moving = workspace.editor.project.entities["one"].clone();
    let mut renamed = moving.clone();
    renamed.name = "Spawn point".into();
    workspace
        .edit(
            "collaborator".into(),
            "rename".into(),
            vec![Command::Put { entity: renamed }],
        )
        .unwrap();
    moving.transform.translation[0] = 2.;
    workspace
        .edit_at(
            base,
            "host".into(),
            "move".into(),
            vec![Command::Put { entity: moving }],
        )
        .unwrap();

    let base = workspace.edit_base();
    let entity = workspace.editor.project.entities["one"].clone();
    assert_eq!(entity.name, "Spawn point");
    assert!((entity.transform.translation[0] - 2.).abs() < 1e-5);
    let mut first = entity.clone();
    first.transform.translation[0] = 3.;
    workspace
        .edit(
            "collaborator".into(),
            "move".into(),
            vec![Command::Put { entity: first }],
        )
        .unwrap();
    let mut second = entity;
    second.transform.translation[0] = 4.;
    let result = workspace.edit_at(
        base,
        "host".into(),
        "move".into(),
        vec![Command::Put { entity: second }],
    );
    assert!(result.is_err_and(|error| error.contains("field conflict")));
    assert!(
        (workspace.editor.project.entities["one"]
            .transform
            .translation[0]
            - 3.)
            .abs()
            < 1e-5
    );
}

#[test]
fn remote_retry_is_idempotent() {
    let mut w = Workspace::new(None).unwrap();
    let actor = Uuid::new_v4().to_string();
    let op = Uuid::new_v4().to_string();
    let heads = w.heads();
    let action = RemoteEdit::Edit {
        author: "guest".into(),
        description: "add".into(),
        commands: vec![Command::Put { entity: marker() }],
    };
    w.execute_remote(&actor, &op, heads.clone(), action.clone())
        .unwrap();
    let after = w.heads();
    w.execute_remote(&actor, &op, heads, action).unwrap();
    assert_eq!(w.heads(), after);
}
#[test]
fn proposal_retry_after_review_is_stable() {
    let mut w = Workspace::new(None).unwrap();
    let actor = Uuid::new_v4().to_string();
    let op = Uuid::new_v4().to_string();
    let heads = w.heads();
    let action = RemoteEdit::Propose {
        author: "guest".into(),
        description: "add".into(),
        commands: vec![Command::Put { entity: marker() }],
    };
    let id = match w
        .execute_remote(&actor, &op, heads.clone(), action.clone())
        .unwrap()
    {
        RemoteResponse::Proposal(id) => id,
        _ => panic!("expected proposal"),
    };
    w.review(id, true).unwrap();
    assert!(
        matches!(w.execute_remote(&actor,&op,heads.clone(),action).unwrap(),RemoteResponse::Proposal(value) if value==id)
    );
    let direct = RemoteEdit::Edit {
        author: "guest".into(),
        description: "add".into(),
        commands: vec![Command::Put { entity: marker() }],
    };
    assert!(w.execute_remote(&actor, &op, heads, direct).is_err());
}
#[test]
fn guest_cannot_replace_or_save_replica() {
    let mut w = Workspace::new(None).unwrap();
    w.set_remote(Some(Arc::new(|_, _| Err("offline".into()))));
    assert!(
        w.create("other".into())
            .unwrap_err()
            .contains("shared session")
    );
    assert!(
        w.open("missing.map".into())
            .unwrap_err()
            .contains("shared session")
    );
    assert!(
        w.save(Some("copy.map".into()))
            .unwrap_err()
            .contains("host")
    );
}
