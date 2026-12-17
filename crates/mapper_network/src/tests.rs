//! Loopback regression test for the real authenticated transport and CRDT owner.
use super::*;
use mapper::{Command, workspace::Workspace};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

fn shared() -> SharedWorkspace {
    Arc::new(Mutex::new(Workspace::new(None).unwrap()))
}
fn marker(id: &str) -> Entity {
    Entity::new(
        id,
        id,
        EntityKind::Marker {
            category: "spawn".into(),
        },
    )
}
fn edit(commands: Vec<Command>) -> RemoteEdit {
    RemoteEdit::Edit {
        author: "untrusted client label".into(),
        description: "test edit".into(),
        commands,
    }
}
fn wait_until(mut predicate: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !predicate() {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for loopback collaboration"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}
fn current(workspace: &SharedWorkspace) -> (u64, Vec<String>) {
    let mut workspace = workspace.lock().unwrap();
    (workspace.document_id, workspace.heads())
}

#[test]
fn loopback_retry_reconnect_review_and_revoke() {
    let dir = std::env::temp_dir().join(format!("mapper-network-test-{}", Uuid::new_v4()));
    fs::create_dir(&dir).unwrap();
    let owner = shared();
    let host = Collaboration::host(owner.clone()).unwrap();
    let agent_invite = dir.join("agent.json");
    host.new_invite(true, &agent_invite).unwrap();
    let agent_workspace = shared();
    let agent =
        Collaboration::join(&agent_invite, "Agent".into(), agent_workspace.clone()).unwrap();
    wait_until(|| agent.connected() && agent.actor().is_some());
    let actor = agent.actor().unwrap();
    let (doc, heads) = current(&owner);
    let operation = Uuid::new_v4();
    let commands = vec![Command::Put {
        entity: marker("retry"),
    }];
    let request = Request::Edit {
        doc,
        heads: heads.clone(),
        operation,
        edit: edit(commands.clone()),
    };
    let guest = agent.guest.as_ref().unwrap().clone();
    // Send a complete request but abandon the response stream: the host may
    // commit even though the caller observes no acknowledgement.
    guest.runtime.block_on(async {
        let connection = guest.get_connection().await.unwrap();
        let (mut send, recv) = connection.open_bi().await.unwrap();
        send.write_all(&serde_json::to_vec(&request).unwrap())
            .await
            .unwrap();
        send.finish().unwrap();
        drop(recv);
    });
    wait_until(|| {
        owner
            .lock()
            .unwrap()
            .editor
            .project
            .entities
            .contains_key("retry")
    });
    let after_first = owner.lock().unwrap().heads();
    assert!(matches!(
        agent.remote_edit(doc, heads.clone(), operation, edit(commands)),
        Ok(RemoteResponse::Applied)
    ));
    assert_eq!(
        owner.lock().unwrap().heads(),
        after_first,
        "retry created a second CRDT transaction"
    );
    assert_eq!(owner.lock().unwrap().editor.project.entities.len(), 1);

    guest.runtime.block_on(async {
        if let Some(connection) = guest.connection.lock().await.take() {
            connection.close(0_u32.into(), b"test reconnect");
        }
    });
    wait_until(|| agent.connected() && agent.actor().as_deref() == Some(&actor));
    let rejoined = guest.runtime.block_on(async {
        guest.get_connection().await.unwrap();
        guest.actor.lock().unwrap().clone().unwrap()
    });
    assert_eq!(rejoined, actor, "reconnect must keep the actor identity");

    wait_until(|| {
        agent_workspace
            .lock()
            .unwrap()
            .editor
            .project
            .entities
            .contains_key("retry")
    });
    let (base, mut moved) = {
        let mut workspace = agent_workspace.lock().unwrap();
        (
            workspace.edit_base(),
            workspace.editor.project.entities["retry"].clone(),
        )
    };
    {
        let mut workspace = owner.lock().unwrap();
        let mut renamed = workspace.editor.project.entities["retry"].clone();
        renamed.name = "Renamed while dragging".into();
        workspace
            .edit(
                "Host".into(),
                "Rename object".into(),
                vec![Command::Put { entity: renamed }],
            )
            .unwrap();
    }
    wait_until(|| {
        agent_workspace.lock().unwrap().editor.project.entities["retry"].name
            == "Renamed while dragging"
    });
    moved.transform.translation[0] = 2.;
    agent_workspace
        .lock()
        .unwrap()
        .edit_at(
            base,
            "Agent".into(),
            "Move object".into(),
            vec![Command::Put { entity: moved }],
        )
        .unwrap();
    {
        let workspace = owner.lock().unwrap();
        let entity = &workspace.editor.project.entities["retry"];
        assert_eq!(entity.name, "Renamed while dragging");
        assert!((entity.transform.translation[0] - 2.).abs() < 1e-5);
    }

    host.set_suggest(&actor, true).unwrap();
    let (doc, heads) = current(&owner);
    let group = vec![
        Command::Put {
            entity: marker("group-a"),
        },
        Command::Put {
            entity: marker("group-b"),
        },
    ];
    let proposed = agent
        .remote_edit(doc, heads, Uuid::new_v4(), edit(group))
        .unwrap();
    let proposal_id = match proposed {
        RemoteResponse::Proposal(id) => id,
        other => panic!("expected proposal, got {other:?}"),
    };
    assert!(
        !owner
            .lock()
            .unwrap()
            .editor
            .project
            .entities
            .contains_key("group-a")
    );
    assert_eq!(owner.lock().unwrap().proposals().len(), 1);

    let reviewer_invite = dir.join("reviewer.json");
    host.new_invite(false, &reviewer_invite).unwrap();
    let reviewer_workspace = shared();
    let reviewer = Collaboration::join(
        &reviewer_invite,
        "Reviewer".into(),
        reviewer_workspace.clone(),
    )
    .unwrap();
    wait_until(|| reviewer.connected() && reviewer.actor().is_some());
    let (doc, heads) = current(&owner);
    assert!(matches!(
        reviewer.remote_edit(
            doc,
            heads,
            Uuid::new_v4(),
            RemoteEdit::Review {
                id: proposal_id,
                accept: true
            }
        ),
        Ok(RemoteResponse::Applied)
    ));
    let lock = owner.lock().unwrap();
    assert!(lock.editor.project.entities.contains_key("group-a"));
    assert!(lock.editor.project.entities.contains_key("group-b"));
    assert!(lock.proposals().is_empty());
    drop(lock);

    owner
        .lock()
        .unwrap()
        .save(Some(dir.join("shared.map")))
        .unwrap();
    let glb = include_bytes!("../../../examples/courtyard/assets/yard-crate.glb");
    let digest = {
        let mut hash = Sha256::new();
        hash.update(glb);
        hex_digest(hash)
    };
    let uploader = reviewer.guest.as_ref().unwrap();
    let Response::Upload {
        path: Some(asset), ..
    } = uploader
        .runtime
        .block_on(uploader.request(Request::UploadChunk {
            doc,
            digest,
            total: glb.len() as u64,
            offset: 0,
            bytes: glb.to_vec(),
        }))
        .unwrap()
    else {
        panic!("host did not store the uploaded shared GLB");
    };
    let prop = Entity::new(
        "test-prop",
        "Shared prop",
        EntityKind::LinkedProp {
            asset: asset.clone(),
            source: None,
            body: Default::default(),
        },
    );
    let (doc, heads) = current(&owner);
    reviewer
        .remote_edit(
            doc,
            heads,
            Uuid::new_v4(),
            edit(vec![Command::Put { entity: prop }]),
        )
        .unwrap();
    wait_until(|| {
        let replica = reviewer_workspace.lock().unwrap();
        replica.editor.project.entities.contains_key("test-prop")
            && replica
                .root()
                .is_ok_and(|root| fs::read(root.join(&asset)).is_ok_and(|bytes| bytes == glb))
    });

    let connection = guest
        .runtime
        .block_on(async { guest.get_connection().await.unwrap() });
    host.revoke(&actor).unwrap();
    let denied = guest.runtime.block_on(async {
        call_response(
            &connection,
            &Request::State {
                doc: None,
                heads: vec![],
            },
        )
        .await
        .unwrap()
    });
    assert!(matches!(denied,Response::Error(message) if message.contains("revoked")));
    let (doc, heads) = current(&owner);
    let denied = guest.runtime.block_on(async {
        call_response(
            &connection,
            &Request::Edit {
                doc,
                heads,
                operation: Uuid::new_v4(),
                edit: edit(vec![Command::Put {
                    entity: marker("denied"),
                }]),
            },
        )
        .await
        .unwrap()
    });
    assert!(matches!(denied, Response::Error(_)));
    assert!(
        !owner
            .lock()
            .unwrap()
            .editor
            .project
            .entities
            .contains_key("denied")
    );
    let _ = fs::remove_dir_all(dir);
}
