use super::codec::{fields, split_chunk};
use super::*;
use crate::{Command, Entity, EntityKind};
fn initial() -> Project {
    let mut p = Project::new("test");
    let e = Entity::new(
        "one",
        "one",
        EntityKind::Marker {
            category: "spawn".into(),
        },
    );
    p.entities.insert(e.id.clone(), e);
    p
}
#[test]
fn disjoint_merge_and_roundtrip() {
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    let mut first = CollabDocument::new(&initial(), a).unwrap();
    let mut second = CollabDocument::load(&first.save()).unwrap();
    let base = first.heads();
    let mut one = first.project().unwrap().entities["one"].clone();
    one.name = "new".into();
    let tx = first
        .commands(
            a,
            Uuid::new_v4(),
            base.clone(),
            vec![Command::Put { entity: one }],
        )
        .unwrap();
    first.apply(tx.clone()).unwrap();
    assert!(!first.apply(tx).unwrap());
    let mut two = second.project().unwrap().entities["one"].clone();
    two.hidden = true;
    let tx = second
        .commands(b, Uuid::new_v4(), base, vec![Command::Put { entity: two }])
        .unwrap();
    second.apply(tx).unwrap();
    first.merge(&second.save()).unwrap();
    let p = first.project().unwrap();
    assert_eq!(p.entities["one"].name, "new");
    assert!(p.entities["one"].hidden);
    let mut reopened = CollabDocument::load(&first.save()).unwrap();
    assert_eq!(reopened.project().unwrap(), p);
}
#[test]
fn conflicts_and_authored_undo() {
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    let mut d = CollabDocument::new(&initial(), a).unwrap();
    let base = d.heads();
    let mut e = d.project().unwrap().entities["one"].clone();
    e.name = "a".into();
    let a_tx = d
        .commands(
            a,
            Uuid::new_v4(),
            base.clone(),
            vec![Command::Put { entity: e.clone() }],
        )
        .unwrap();
    e.name = "b".into();
    let stale = d
        .commands(b, Uuid::new_v4(), base, vec![Command::Put { entity: e }])
        .unwrap();
    d.apply(a_tx).unwrap();
    assert!(d.apply(stale).unwrap_err().contains("conflict"));
    assert!(d.undo(a, Uuid::new_v4()).unwrap());
    assert_eq!(d.project().unwrap().entities["one"].name, "one");
}
#[test]
fn incremental_replica_and_revision_changes() {
    let actor = Uuid::new_v4();
    let mut owner = CollabDocument::new(&initial(), actor).unwrap();
    let mut guest = CollabDocument::load(&owner.save()).unwrap();
    let before = guest.project().unwrap();
    let heads = guest.heads();
    let mut entity = owner.project().unwrap().entities["one"].clone();
    entity.hidden = true;
    let tx = owner
        .commands(
            actor,
            Uuid::new_v4(),
            heads.clone(),
            vec![Command::Put { entity }],
        )
        .unwrap();
    owner.apply(tx).unwrap();
    let delta = owner.save_after(&heads).unwrap();
    guest.load_incremental(&delta).unwrap();
    let after = guest.project().unwrap();
    assert_ne!(before.revision, after.revision);
    assert_ne!(
        before.entities["one"].revision,
        after.entities["one"].revision
    );
    assert_eq!(after, owner.project().unwrap());
}

/// A terrain of `n` x `n` samples, rising to the east.
fn with_terrain(n: usize) -> Project {
    let mut p = initial();
    let heights: Vec<f32> = (0..n * n)
        .map(|i| (i % n) as f32 * 0.3 + (i / n) as f32 * 0.07)
        .collect();
    let kind = EntityKind::from_value(serde_json::json!({
        "type": "terrain", "width": n, "depth": n, "spacing": 4.0, "heights": heights,
    }))
    .unwrap();
    let e = Entity::new("land", "land", kind);
    p.entities.insert(e.id.clone(), e);
    p
}

fn raise(d: &mut CollabDocument, actor: Uuid, row: usize, by: f32) -> Transaction {
    let base = d.heads();
    let mut land = d.project().unwrap().entities["land"].clone();
    let EntityKind::Terrain { heights, width, .. } = &mut land.kind else {
        unreachable!()
    };
    for i in 0..8 {
        heights[row * *width as usize + i] += by;
    }
    let tx = d
        .commands(
            actor,
            Uuid::new_v4(),
            base,
            vec![Command::Put { entity: land }],
        )
        .unwrap();
    d.apply(tx.clone()).unwrap();
    tx
}

#[test]
fn a_terrain_edit_writes_and_keeps_only_the_chunks_it_touches() {
    let actor = Uuid::new_v4();
    let mut d = CollabDocument::new(&with_terrain(141), actor).unwrap();
    let first = d.save().len();
    assert!(first > 20_000, "{first}");
    let mut grown = Vec::new();
    for n in 0..10 {
        let before = d.save().len();
        let tx = raise(&mut d, actor, 20 + n, 0.5);
        // Eight neighbouring samples sit in one or two chunks.
        assert!(tx.edits.len() <= 2, "{} edits", tx.edits.len());
        grown.push(d.save().len().saturating_sub(before));
    }
    // A whole-array copy would grow the file by its own size each time.
    assert!(grown.iter().all(|g| *g < first / 4), "{first}: {grown:?}");
    let mut reopened = CollabDocument::load(&d.save()).unwrap();
    assert_eq!(reopened.project().unwrap(), d.project().unwrap());
}

#[test]
fn a_whole_list_from_an_older_file_is_read_and_then_chunked() {
    let actor = Uuid::new_v4();
    let project = with_terrain(40);
    let mut current = CollabDocument::new(&project, actor).unwrap();
    // The old layout: the list as one field.
    let mut old = AutoCommit::new();
    for (path, value) in fields(&project).unwrap() {
        if split_chunk(&path).is_none() {
            old.put(
                ROOT,
                format!("f:{path}"),
                serde_json::to_string(&value).unwrap(),
            )
            .unwrap();
        }
    }
    let list = serde_json::to_value(match &project.entities["land"].kind {
        EntityKind::Terrain { heights, .. } => heights.clone(),
        _ => unreachable!(),
    })
    .unwrap();
    old.put(
        ROOT,
        "f:/entities/land/kind/heights",
        serde_json::to_string(&list).unwrap(),
    )
    .unwrap();
    old.commit();
    let mut legacy = CollabDocument::of(old);
    assert_eq!(
        legacy.project().unwrap().entities,
        current.project().unwrap().entities
    );
    let tx = raise(&mut legacy, actor, 3, 1.0);
    // The old field goes, and the chunks come in.
    assert!(
        tx.edits.iter().any(|e| e.value.is_none()),
        "{:?}",
        tx.edits.len()
    );
    let mut reopened = CollabDocument::load(&legacy.save()).unwrap();
    assert_eq!(reopened.project().unwrap(), legacy.project().unwrap());
    raise(&mut legacy, actor, 4, 1.0);
}

#[test]
fn squashing_keeps_the_map_and_recent_undo_but_drops_the_history() {
    let actor = Uuid::new_v4();
    let mut d = CollabDocument::new(&with_terrain(141), actor).unwrap();
    for n in 0..40 {
        raise(&mut d, actor, n, 0.5);
    }
    let project = d.project().unwrap();
    let long = d.save().len();
    let mut squashed = d.squashed(Uuid::new_v4(), 5).unwrap();
    assert_eq!(squashed.project().unwrap().entities, project.entities);
    let short = squashed.save().len();
    assert!(short * 4 < long * 3, "{short} of {long}");
    // The last edits can still be undone, and the older ones are gone.
    let user = squashed.metadata("o:").unwrap().len();
    assert_eq!(user, 5);
    let me = Uuid::new_v4();
    let mut back = CollabDocument::load(&squashed.save()).unwrap();
    for _ in 0..5 {
        // Edits by another actor are not this one's to undo, so use the
        // actor that made them.
        let _ = me;
        assert!(back.undo(actor, Uuid::new_v4()).unwrap());
    }
    assert!(!back.undo(actor, Uuid::new_v4()).unwrap());
}
/// A read is kept by its heads. What an edit leaves kept must be what the
/// document reads from scratch, at the new heads and at older ones.
#[test]
fn a_kept_read_is_the_read_from_scratch() {
    let actor = Uuid::new_v4();
    let mut d = CollabDocument::new(&initial(), actor).unwrap();
    let first = d.heads();
    let before = d.project().unwrap();
    for (n, x) in [0.1f32, 1.0e-7, 16_777_217.0].into_iter().enumerate() {
        let mut e = d.project().unwrap().entities["one"].clone();
        e.name = format!("moved {n}");
        e.transform.translation = [x, -x, x / 3.0];
        let base = d.heads();
        let tx = d
            .commands(
                actor,
                Uuid::new_v4(),
                base,
                vec![Command::Put { entity: e }],
            )
            .unwrap();
        assert!(d.apply(tx).unwrap());
        let kept = d.project().unwrap();
        let mut fresh = CollabDocument::load(&d.save()).unwrap();
        assert_eq!(fresh.heads(), d.heads());
        assert_eq!(fresh.project().unwrap(), kept);
        let heads = parse_heads(&d.heads()).unwrap();
        assert_eq!(
            fresh.raw_fields(&heads).unwrap(),
            d.raw_fields(&heads).unwrap()
        );
    }
    // An older read replaces the kept one and the newest comes back after it.
    let newest = d.project().unwrap();
    assert_eq!(d.project_at_heads(&first).unwrap(), before);
    assert_eq!(d.project().unwrap(), newest);
    assert!(d.undo(actor, Uuid::new_v4()).unwrap());
    let mut fresh = CollabDocument::load(&d.save()).unwrap();
    assert_eq!(fresh.project().unwrap(), d.project().unwrap());
}
