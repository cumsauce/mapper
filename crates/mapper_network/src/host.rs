//! The hosting side: invites, grants, the roster and replies to guests.

use super::*;

impl Host {
    pub(super) async fn serve(self: Arc<Self>, connection: Connection) {
        let result = tokio::time::timeout(RPC_TIMEOUT, async {
            let (mut send, mut recv) = connection.accept_bi().await.map_err(display)?;
            let Request::Join { secret, name } = receive(&mut recv).await? else {
                return Err("Join required".to_string());
            };
            let result = self.join(secret, &name, connection.remote_id());
            let response = result
                .as_ref()
                .map(|actor| Response::Joined {
                    actor: actor.clone(),
                })
                .unwrap_or_else(|error| Response::Error(error.clone()));
            reply(&mut send, &response).await?;
            result
        })
        .await;
        let Ok(Ok(actor)) = result else {
            connection.close(1_u32.into(), b"Join rejected");
            return;
        };
        while let Ok((mut send, mut recv)) = connection.accept_bi().await {
            let host = self.clone();
            let actor = actor.clone();
            tokio::spawn(async move {
                let request = tokio::time::timeout(RPC_TIMEOUT, receive(&mut recv)).await;
                if let Ok(Ok(request)) = request {
                    let response = host
                        .request(&actor, request)
                        .unwrap_or_else(Response::Error);
                    let _ = reply(&mut send, &response).await;
                }
            });
        }
        if let Ok(mut roster) = self.roster.lock() {
            if let Some(active) = roster.connections.get_mut(&actor) {
                *active -= 1;
                if *active == 0 {
                    roster.connections.remove(&actor);
                    roster.participants.remove(&actor);
                }
            }
        }
    }

    pub(super) fn join(
        &self,
        secret: Uuid,
        name: &str,
        peer: EndpointId,
    ) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
            return Err("Participant name must contain 1–64 printable characters".into());
        }
        let mut roster = self.roster.lock().map_err(display)?;
        let grant = roster
            .grants
            .get_mut(&secret)
            .ok_or("Invite is invalid or revoked")?;
        if grant.peer.is_some_and(|existing| existing != peer) {
            return Err("Invite already belongs to another participant".into());
        }
        grant.peer = Some(peer);
        let actor = grant.actor.clone();
        let agent = grant.agent;
        let suggest = grant.suggest;
        roster
            .participants
            .entry(actor.clone())
            .or_insert_with(|| Participant {
                id: actor.clone(),
                name: name.into(),
                agent,
                suggest,
                presence: Presence::default(),
            });
        *roster.connections.entry(actor.clone()).or_default() += 1;
        Ok(actor)
    }

    pub(super) fn request(&self, actor: &str, request: Request) -> Result<Response, String> {
        let mut roster = self.roster.lock().map_err(display)?;
        let participant = roster
            .participants
            .get_mut(actor)
            .ok_or("Participant access revoked")?;
        if let Request::Publish(mut presence) = request {
            presence.selected.truncate(64);
            if presence.camera.as_ref().is_some_and(|camera| {
                !camera
                    .position
                    .iter()
                    .chain([&camera.yaw, &camera.pitch])
                    .all(|value| value.is_finite())
            }) {
                presence.camera = None;
            }
            if let Some(action) = &mut presence.action {
                *action = action.chars().take(100).collect();
            }
            participant.presence = presence;
            return Ok(Response::Presence(
                roster
                    .participants
                    .values()
                    .filter(|other| other.id != actor)
                    .cloned()
                    .collect(),
            ));
        }
        let (agent, suggest, display_name) = (
            participant.agent,
            participant.suggest,
            participant.name.clone(),
        );
        drop(roster);
        match request {
            Request::State { doc, heads } => {
                let mut workspace = self.workspace.lock().map_err(display)?;
                let current = workspace.heads();
                let same_document = doc == Some(workspace.document_id);
                let incremental = same_document && !heads.is_empty();
                let (bytes, incremental) = if !same_document {
                    (Some(workspace.crdt_bytes()?), false)
                } else if heads == current {
                    (None, false)
                } else if incremental {
                    match workspace.crdt_delta(&heads) {
                        Ok(delta) => (Some(delta), true),
                        Err(_) => (Some(workspace.crdt_bytes()?), false),
                    }
                } else {
                    (Some(workspace.crdt_bytes()?), false)
                };
                Ok(Response::State {
                    doc: workspace.document_id,
                    heads: current,
                    bytes,
                    incremental,
                    proposals: workspace.proposals(),
                })
            }
            Request::Edit {
                doc,
                heads,
                operation,
                mut edit,
            } => {
                let mut receipts = self.edits.lock().map_err(display)?;
                let mut workspace = self.workspace.lock().map_err(display)?;
                workspace.authorize(doc)?;
                if receipts.document != Some(doc) {
                    receipts.entries.clear();
                    receipts.document = Some(doc);
                }
                let mut digest = Sha256::new();
                digest.update(serde_json::to_vec(&(&heads, &edit)).map_err(display)?);
                let signature = hex_digest(digest);
                let key = (actor.to_owned(), operation);
                if let Some((prior, response)) = receipts.entries.get(&key) {
                    if prior != &signature {
                        return Err("Operation ID reused with different content".into());
                    }
                    return Ok(Response::Edited(response.clone()));
                }
                if agent && matches!(edit, RemoteEdit::Review { .. }) {
                    return Err("Only human collaborators can review suggestions".into());
                }
                if agent && suggest && matches!(edit, RemoteEdit::World { .. }) {
                    return Err(
                        "World settings cannot be suggested; the host must allow direct edits"
                            .into(),
                    );
                }
                edit = match edit {
                    RemoteEdit::Edit {
                        description,
                        commands,
                        ..
                    } if agent && suggest => RemoteEdit::Propose {
                        author: display_name.clone(),
                        description,
                        commands,
                    },
                    RemoteEdit::Edit {
                        description,
                        commands,
                        ..
                    } => RemoteEdit::Edit {
                        author: display_name.clone(),
                        description,
                        commands,
                    },
                    RemoteEdit::Propose {
                        description,
                        commands,
                        ..
                    } => RemoteEdit::Propose {
                        author: display_name.clone(),
                        description,
                        commands,
                    },
                    RemoteEdit::World {
                        world, commands, ..
                    } => RemoteEdit::World {
                        author: display_name.clone(),
                        world,
                        commands,
                    },
                    other => other,
                };
                let activity = match &edit {
                    RemoteEdit::Edit {
                        description,
                        commands,
                        ..
                    }
                    | RemoteEdit::Propose {
                        description,
                        commands,
                        ..
                    } => Some((
                        description.chars().take(100).collect(),
                        commands
                            .iter()
                            .filter_map(|command| match command {
                                mapper::Command::Put { entity } => Some(entity.id.clone()),
                                mapper::Command::Delete { .. } => None,
                            })
                            .take(64)
                            .collect(),
                    )),
                    _ => None,
                };
                let result =
                    workspace.execute_remote(actor, &operation.to_string(), heads, edit)?;
                let response = EditReceipt {
                    result,
                    revision: workspace.editor.project.revision,
                    heads: workspace.heads(),
                };
                receipts.entries.insert(key, (signature, response.clone()));
                drop(workspace);
                drop(receipts);
                if let Some((action, selected)) = activity {
                    if let Some(peer) = self
                        .roster
                        .lock()
                        .map_err(display)?
                        .participants
                        .get_mut(actor)
                    {
                        peer.presence.action = Some(action);
                        peer.presence.selected = selected;
                    }
                }
                Ok(Response::Edited(response))
            }
            Request::AssetIndex { doc } => {
                let paths = {
                    let workspace = self.workspace.lock().map_err(display)?;
                    workspace.authorize(doc)?;
                    project_assets(&workspace)?
                };
                Ok(Response::AssetIndex(
                    paths
                        .into_iter()
                        .filter_map(|(path, real)| {
                            fingerprint(&real).ok().map(|(bytes, digest)| AssetInfo {
                                path,
                                bytes,
                                digest,
                            })
                        })
                        .collect(),
                ))
            }
            Request::UploadChunk {
                doc,
                digest,
                total,
                offset,
                bytes,
            } => {
                if agent {
                    return Err("Only human editors can import asset files".into());
                }
                let root = {
                    let workspace = self.workspace.lock().map_err(display)?;
                    workspace.authorize(doc)?;
                    workspace.root()?.to_owned()
                };
                let _serial = self.uploads.lock().map_err(display)?;
                store_upload(&root, actor, &digest, total, offset, &bytes)
            }
            Request::AssetChunk { doc, path, offset } => {
                let real = {
                    let workspace = self.workspace.lock().map_err(display)?;
                    workspace.authorize(doc)?;
                    project_assets(&workspace)?
                        .remove(&path)
                        .ok_or("Asset is not referenced by this map")?
                };
                use std::io::{Read, Seek, SeekFrom};
                let mut file = fs::File::open(real).map_err(display)?;
                if offset > file.metadata().map_err(display)?.len() {
                    return Err("Asset offset is beyond the end of the file".into());
                }
                file.seek(SeekFrom::Start(offset)).map_err(display)?;
                let mut bytes = Vec::new();
                file.take(ASSET_CHUNK as u64)
                    .read_to_end(&mut bytes)
                    .map_err(display)?;
                Ok(Response::AssetChunk(bytes))
            }
            Request::Join { .. } | Request::Publish(_) => Err("Unexpected Mapper request".into()),
        }
    }
}
