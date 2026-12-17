use super::*;
fn marker(id: &str) -> Entity {
    Entity::new(
        id,
        id,
        EntityKind::Marker {
            category: "spawn".into(),
        },
    )
}
fn put(entity: Entity) -> Command {
    Command::Put { entity }
}
#[test]
fn batch_is_atomic() {
    let mut e = Editor::new(Project::new("test")).unwrap();
    assert!(
        e.apply(vec![
            put(marker("a")),
            Command::Delete {
                id: "missing".into()
            }
        ])
        .is_err()
    );
    assert!(e.project.entities.is_empty());
    assert_eq!(e.project.revision, 0);
}
#[test]
fn suggestions_check_only_touched_entities_and_track_deletions() {
    let mut e = Editor::new(Project::new("test")).unwrap();
    let stale = e.suggest(vec![put(marker("a"))]);
    e.apply(vec![put(marker("a"))]).unwrap();
    e.apply(vec![Command::Delete { id: "a".into() }]).unwrap();
    assert!(matches!(e.accept(stale), Err(Error::Conflict(_))));
    let valid = e.suggest(vec![put(marker("a"))]);
    e.apply(vec![put(marker("b"))]).unwrap();
    e.accept(valid).unwrap();
}
#[test]
fn undo_redo_revisions_and_branch() {
    let mut e = Editor::new(Project::new("test")).unwrap();
    e.apply(vec![put(marker("a"))]).unwrap();
    let suggestion = e.suggest(vec![put(marker("a"))]);
    assert!(e.undo());
    assert!(e.project.entities.is_empty());
    assert!(e.redo());
    assert!(matches!(e.accept(suggestion), Err(Error::Conflict(_))));
    assert!(e.undo());
    e.apply(vec![put(marker("b"))]).unwrap();
    assert!(!e.redo());
}
#[test]
fn project_round_trip() {
    let mut e = Editor::new(Project::new("test")).unwrap();
    e.apply(vec![put(Entity::new(
        "prop-1",
        "crate",
        EntityKind::LinkedProp {
            asset: "assets/crate.glb".into(),
            source: None,
            body: Default::default(),
        },
    ))])
    .unwrap();
    let path = std::env::temp_dir().join(format!("mapper-core-test-{}.json", std::process::id()));
    e.project.save_atomic(&path).unwrap();
    assert_eq!(Project::load(&path).unwrap(), e.project);
    fs::remove_file(path).unwrap();
}
#[test]
fn rejects_asset_traversal() {
    let mut e = Editor::new(Project::new("test")).unwrap();
    assert!(
        e.apply(vec![put(Entity::new(
            "bad",
            "bad",
            EntityKind::LinkedProp {
                asset: "../outside.glb".into(),
                source: None,
                body: Default::default(),
            }
        ))])
        .is_err()
    );
}
