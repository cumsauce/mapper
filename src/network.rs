//! Iroh transport for authenticated Mapper collaboration sessions.
use iroh::{
    Endpoint, EndpointAddr, EndpointId,
    endpoint::{Connection, presets},
};
use mapper::{
    Entity, EntityKind,
    workspace::{ProposedEdit, RemoteEdit, RemoteResponse, SharedWorkspace},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    fs, io,
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};
use tokio::runtime::Handle;
use uuid::Uuid;

const ALPN: &[u8] = b"mapper/workspace/1";
const FRAME_LIMIT: usize = 64 * 1024 * 1024;
const ASSET_CHUNK: usize = 256 * 1024;
const ASSET_LIMIT: u64 = 512 * 1024 * 1024;
const RPC_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CameraPresence {
    pub position: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Presence {
    pub selected: Vec<String>,
    pub camera: Option<CameraPresence>,
    pub preview: Option<Entity>,
    pub action: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Participant {
    pub id: String,
    pub name: String,
    pub agent: bool,
    pub suggest: bool,
    #[serde(flatten)]
    pub presence: Presence,
}

#[derive(Clone, Serialize, Deserialize)]
struct Invite {
    version: u32,
    endpoint: EndpointAddr,
    secret: Uuid,
}

struct Grant {
    actor: String,
    peer: Option<EndpointId>,
    agent: bool,
    suggest: bool,
}

#[derive(Default)]
struct Roster {
    grants: HashMap<Uuid, Grant>,
    participants: BTreeMap<String, Participant>,
    connections: HashMap<String, usize>,
}

struct Host {
    endpoint: Endpoint,
    workspace: SharedWorkspace,
    roster: Mutex<Roster>,
    edits: Mutex<EditReceipts>,
    uploads: Mutex<()>,
}

#[derive(Default)]
struct EditReceipts {
    document: Option<u64>,
    entries: HashMap<(String, Uuid), (String, EditReceipt)>,
}

#[derive(Clone, Default)]
struct ReplicaCursor {
    document: Option<u64>,
    heads: Vec<String>,
}

struct Guest {
    endpoint: Endpoint,
    invite: Invite,
    name: String,
    runtime: Handle,
    connection: tokio::sync::Mutex<Option<Connection>>,
    cursor: Mutex<ReplicaCursor>,
    participants: Mutex<Vec<Participant>>,
    presence: Mutex<Presence>,
    connected: std::sync::atomic::AtomicBool,
    actor: Mutex<Option<String>>,
    upload_cache: Mutex<BTreeMap<PathBuf, String>>,
    asset_generation: std::sync::atomic::AtomicU64,
}

#[derive(Clone)]
pub struct Collaboration {
    host: Option<Arc<Host>>,
    guest: Option<Arc<Guest>>,
}

#[derive(Debug, Serialize, Deserialize)]
enum Request {
    Join {
        secret: Uuid,
        name: String,
    },
    State {
        doc: Option<u64>,
        heads: Vec<String>,
    },
    Publish(Presence),
    Edit {
        doc: u64,
        heads: Vec<String>,
        operation: Uuid,
        edit: RemoteEdit,
    },
    AssetIndex {
        doc: u64,
    },
    UploadChunk {
        doc: u64,
        digest: String,
        total: u64,
        offset: u64,
        bytes: Vec<u8>,
    },
    AssetChunk {
        doc: u64,
        path: PathBuf,
        offset: u64,
    },
}

#[derive(Debug, Serialize, Deserialize)]
enum Response {
    Joined {
        actor: String,
    },
    State {
        doc: u64,
        heads: Vec<String>,
        bytes: Option<Vec<u8>>,
        incremental: bool,
        proposals: Vec<ProposedEdit>,
    },
    Presence(Vec<Participant>),
    Edited(EditReceipt),
    AssetIndex(Vec<AssetInfo>),
    AssetChunk(Vec<u8>),
    Upload {
        received: u64,
        path: Option<PathBuf>,
    },
    Error(String),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EditReceipt {
    pub result: RemoteResponse,
    pub revision: u64,
    pub heads: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct AssetInfo {
    path: PathBuf,
    bytes: u64,
    digest: String,
}

impl Collaboration {
    pub fn host(workspace: SharedWorkspace) -> Result<Self, String> {
        let (ready, result) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("mapper-host".into())
            .spawn(move || {
                let Ok(runtime) = runtime() else {
                    let _ = ready.send(Err("Unable to start Mapper host runtime".into()));
                    return;
                };
                runtime.block_on(async move {
                    let endpoint = match endpoint_builder().alpns(vec![ALPN.to_vec()]).bind().await
                    {
                        Ok(endpoint) => endpoint,
                        Err(error) => {
                            let _ = ready.send(Err(error.to_string()));
                            return;
                        }
                    };
                    if !local_only() {
                        let _ =
                            tokio::time::timeout(Duration::from_secs(3), endpoint.online()).await;
                    }
                    let host = Arc::new(Host {
                        endpoint,
                        workspace,
                        roster: Mutex::new(Roster::default()),
                        edits: Mutex::new(EditReceipts::default()),
                        uploads: Mutex::new(()),
                    });
                    if ready.send(Ok(host.clone())).is_err() {
                        return;
                    }
                    while let Some(incoming) = host.endpoint.accept().await {
                        let host = host.clone();
                        tokio::spawn(async move {
                            if let Ok(connection) = incoming.await {
                                host.serve(connection).await;
                            }
                        });
                    }
                });
            })
            .map_err(|error| error.to_string())?;
        let host = result
            .recv_timeout(RPC_TIMEOUT)
            .map_err(|error| error.to_string())??;
        Ok(Self {
            host: Some(host),
            guest: None,
        })
    }

    pub fn join(invite: &Path, name: String, workspace: SharedWorkspace) -> Result<Self, String> {
        let invite: Invite =
            serde_json::from_slice(&fs::read(invite).map_err(display)?).map_err(display)?;
        if invite.version != 1 {
            return Err("Unsupported Mapper invite version".into());
        }
        let cache = std::env::temp_dir().join(format!("mapper-assets-{}", Uuid::new_v4()));
        fs::create_dir(&cache).map_err(display)?;
        let (ready, result) = mpsc::sync_channel(1);
        let attached = workspace.clone();
        std::thread::Builder::new()
            .name("mapper-guest".into())
            .spawn(move || {
                let Ok(runtime) = runtime() else {
                    let _ = ready.send(Err("Unable to start Mapper guest runtime".into()));
                    return;
                };
                runtime.block_on(async move {
                    let endpoint = match endpoint_builder().bind().await {
                        Ok(endpoint) => endpoint,
                        Err(error) => {
                            let _ = ready.send(Err(display(error)));
                            return;
                        }
                    };
                    let guest = Arc::new(Guest {
                        endpoint,
                        invite,
                        name,
                        runtime: Handle::current(),
                        connection: tokio::sync::Mutex::new(None),
                        cursor: Mutex::new(ReplicaCursor::default()),
                        participants: Mutex::new(Vec::new()),
                        presence: Mutex::new(Presence::default()),
                        connected: std::sync::atomic::AtomicBool::new(false),
                        actor: Mutex::new(None),
                        upload_cache: Mutex::new(BTreeMap::new()),
                        asset_generation: std::sync::atomic::AtomicU64::new(0),
                    });
                    if ready.send(Ok(guest.clone())).is_err() {
                        return;
                    }
                    let mut ticks = tokio::time::interval(Duration::from_millis(180));
                    let mut last_asset_scan = None;
                    loop {
                        ticks.tick().await;
                        let result = guest.sync(&attached, &cache, &mut last_asset_scan).await;
                        guest
                            .connected
                            .store(result.is_ok(), std::sync::atomic::Ordering::Release);
                        if result.is_err() {
                            if let Ok(mut participants) = guest.participants.lock() {
                                participants.clear();
                            }
                            tokio::time::sleep(Duration::from_millis(500)).await;
                        }
                    }
                });
            })
            .map_err(display)?;
        let guest = result.recv_timeout(RPC_TIMEOUT).map_err(display)??;
        let remote = guest.clone();
        workspace.lock().map_err(display)?.set_remote(Some(Arc::new(
            move |edit, base| match base {
                Some(base) => remote
                    .post_edit(base.document, base.heads, Uuid::new_v4(), edit)
                    .map(|receipt| receipt.result),
                None => remote.edit(edit),
            },
        )));
        Ok(Self {
            host: None,
            guest: Some(guest),
        })
    }

    pub fn new_invite(&self, agent: bool, path: &Path) -> Result<(), String> {
        let host = self
            .host
            .as_ref()
            .ok_or("Only the host can invite collaborators")?;
        let secret = Uuid::new_v4();
        let invite = Invite {
            version: 1,
            endpoint: host.endpoint.addr(),
            secret,
        };
        let bytes = serde_json::to_vec_pretty(&invite).map_err(display)?;
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        use std::io::Write;
        let mut file = options.open(path).map_err(display)?;
        if let Err(error) = file.write_all(&bytes).and_then(|_| file.sync_all()) {
            let _ = fs::remove_file(path);
            return Err(display(error));
        }
        host.roster.lock().map_err(display)?.grants.insert(
            secret,
            Grant {
                actor: Uuid::new_v4().to_string(),
                peer: None,
                agent,
                suggest: false,
            },
        );
        Ok(())
    }

    #[cfg(feature = "desktop")]
    pub fn participants(&self) -> Vec<Participant> {
        if let Some(host) = &self.host {
            return host
                .roster
                .lock()
                .map(|roster| {
                    roster
                        .participants
                        .values()
                        .filter(|peer| peer.id != "host")
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
        }
        self.guest
            .as_ref()
            .and_then(|guest| guest.participants.lock().ok())
            .map(|participants| participants.clone())
            .unwrap_or_default()
    }

    #[cfg(any(feature = "desktop", test))]
    pub fn set_suggest(&self, id: &str, suggest: bool) -> Result<(), String> {
        let host = self
            .host
            .as_ref()
            .ok_or("Only the host can change agent edit mode")?;
        let mut roster = host.roster.lock().map_err(display)?;
        let participant = roster
            .participants
            .get_mut(id)
            .ok_or("Participant disconnected")?;
        if !participant.agent {
            return Err("Suggest mode applies to agents".into());
        }
        participant.suggest = suggest;
        if let Some(grant) = roster.grants.values_mut().find(|grant| grant.actor == id) {
            grant.suggest = suggest;
        }
        Ok(())
    }

    #[cfg(any(feature = "desktop", test))]
    pub fn revoke(&self, id: &str) -> Result<(), String> {
        let host = self
            .host
            .as_ref()
            .ok_or("Only the host can revoke an invite")?;
        let mut roster = host.roster.lock().map_err(display)?;
        roster.grants.retain(|_, grant| grant.actor != id);
        roster.participants.remove(id);
        Ok(())
    }

    pub fn publish(&self, presence: Presence) {
        if let Some(guest) = &self.guest {
            if let Ok(mut current) = guest.presence.lock() {
                *current = presence;
            }
        } else if let Some(host) = &self.host {
            if let Ok(mut roster) = host.roster.lock() {
                let participant =
                    roster
                        .participants
                        .entry("host".into())
                        .or_insert_with(|| Participant {
                            id: "host".into(),
                            name: "Host".into(),
                            agent: false,
                            suggest: false,
                            presence: Presence::default(),
                        });
                participant.presence = presence;
            }
        }
    }

    pub fn is_host(&self) -> bool {
        self.host.is_some()
    }

    pub fn connected(&self) -> bool {
        self.is_host()
            || self
                .guest
                .as_ref()
                .is_some_and(|guest| guest.connected.load(std::sync::atomic::Ordering::Acquire))
    }
}

impl Host {
    async fn serve(self: Arc<Self>, connection: Connection) {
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

    fn join(&self, secret: Uuid, name: &str, peer: EndpointId) -> Result<String, String> {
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

    fn request(&self, actor: &str, request: Request) -> Result<Response, String> {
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

impl Guest {
    async fn get_connection(&self) -> Result<Connection, String> {
        let mut cached = self.connection.lock().await;
        if let Some(connection) = cached.as_ref() {
            if connection.close_reason().is_none() {
                return Ok(connection.clone());
            }
        }
        let connection = self
            .endpoint
            .connect(self.invite.endpoint.clone(), ALPN)
            .await
            .map_err(display)?;
        match call(
            &connection,
            &Request::Join {
                secret: self.invite.secret,
                name: self.name.clone(),
            },
        )
        .await?
        {
            Response::Joined { actor } => {
                *self.actor.lock().map_err(display)? = Some(actor);
                *cached = Some(connection.clone());
                Ok(connection)
            }
            _ => Err("Host did not acknowledge join".into()),
        }
    }

    async fn request(&self, request: Request) -> Result<Response, String> {
        tokio::time::timeout(RPC_TIMEOUT, async {
            let connection = self.get_connection().await?;
            call(&connection, &request).await
        })
        .await
        .map_err(|_| "Mapper host timed out".to_string())?
    }

    fn edit(self: &Arc<Self>, edit: RemoteEdit) -> Result<RemoteResponse, String> {
        let cursor = self.cursor.lock().map_err(display)?.clone();
        let doc = cursor
            .document
            .ok_or("Waiting for the first workspace sync")?;
        self.post_edit(doc, cursor.heads, Uuid::new_v4(), edit)
            .map(|receipt| receipt.result)
    }

    fn post_edit(
        self: &Arc<Self>,
        doc: u64,
        heads: Vec<String>,
        operation: Uuid,
        edit: RemoteEdit,
    ) -> Result<EditReceipt, String> {
        if !self.connected.load(std::sync::atomic::Ordering::Acquire) {
            return Err(
                "Not connected. The last synced scene remains available to inspect.".into(),
            );
        }
        let (send, recv) = mpsc::sync_channel(1);
        let client = self.clone();
        self.runtime.spawn(async move {
            let request = Request::Edit {
                doc,
                heads,
                operation,
                edit,
            };
            let attempt = || {
                tokio::time::timeout(RPC_TIMEOUT, async {
                    let connection = client.get_connection().await?;
                    call_response(&connection, &request).await
                })
            };
            let flatten =
                |result: Result<Result<Response, String>, tokio::time::error::Elapsed>| {
                    result
                        .map_err(|_| "Mapper edit reply timed out".to_string())
                        .and_then(|result| result)
                };
            let mut response = flatten(attempt().await);
            if response.is_err() {
                client.connection.lock().await.take();
                response = flatten(attempt().await);
            }
            let _ = send.send(match response {
                Ok(Response::Edited(result)) => Ok(result),
                Ok(Response::Error(error)) | Err(error) => Err(error),
                Ok(_) => Err("Unexpected Mapper edit response".into()),
            });
        });
        recv.recv_timeout(RPC_TIMEOUT * 2 + Duration::from_millis(500))
            .map_err(display)?
    }

    async fn sync(
        &self,
        workspace: &SharedWorkspace,
        cache: &Path,
        last_asset_scan: &mut Option<std::time::Instant>,
    ) -> Result<(), String> {
        let presence = self.presence.lock().map_err(display)?.clone();
        let cursor = self.cursor.lock().map_err(display)?.clone();
        let peer_request = self.request(Request::Publish(presence));
        let doc_request = self.request(Request::State {
            doc: cursor.document,
            heads: cursor.heads,
        });
        let (peers, document) = tokio::join!(peer_request, doc_request);
        if let Response::Presence(peers) = peers? {
            *self.participants.lock().map_err(display)? = peers;
        }
        let Response::State {
            doc,
            heads,
            bytes,
            incremental,
            proposals,
        } = document?
        else {
            return Err("Unexpected workspace response".into());
        };
        if bytes.is_some()
            || last_asset_scan.is_none_or(|time| time.elapsed() >= Duration::from_secs(5))
        {
            self.sync_assets(doc, cache).await?;
            *last_asset_scan = Some(std::time::Instant::now());
        }
        {
            let mut workspace = workspace.lock().map_err(display)?;
            if let Some(bytes) = bytes {
                if incremental {
                    if let Err(error) = workspace.install_remote_delta(doc, &bytes) {
                        *self.cursor.lock().map_err(display)? = ReplicaCursor::default();
                        return Err(error);
                    }
                } else {
                    workspace.install_remote(doc, &bytes, Some(cache.join("shared.map")))?;
                }
            }
            workspace.install_remote_proposals(proposals);
            *self.cursor.lock().map_err(display)? = ReplicaCursor {
                document: Some(doc),
                heads,
            };
        }
        Ok(())
    }

    #[cfg(feature = "desktop")]
    async fn upload(&self, doc: u64, path: &Path) -> Result<PathBuf, String> {
        use std::io::{Read, Seek, SeekFrom};
        let (total, digest) = fingerprint(path)?;
        validate_glb(path, total)?;
        let mut file = fs::File::open(path).map_err(display)?;
        let mut offset = 0;
        while offset < total {
            file.seek(SeekFrom::Start(offset)).map_err(display)?;
            let size = (total - offset).min(ASSET_CHUNK as u64) as usize;
            let mut bytes = vec![0; size];
            file.read_exact(&mut bytes).map_err(display)?;
            match self
                .request(Request::UploadChunk {
                    doc,
                    digest: digest.clone(),
                    total,
                    offset,
                    bytes,
                })
                .await?
            {
                Response::Upload {
                    path: Some(path), ..
                } if relative_glb(&path) => return Ok(path),
                Response::Upload {
                    received,
                    path: None,
                } if received > offset && received < total => {
                    offset = received;
                }
                _ => return Err("Host did not finish receiving the GLB".into()),
            }
        }
        Err("No GLB uploaded".into())
    }

    async fn sync_assets(&self, doc: u64, cache: &Path) -> Result<(), String> {
        let Response::AssetIndex(assets) = self.request(Request::AssetIndex { doc }).await? else {
            return Err("Unexpected asset manifest".into());
        };
        for asset in assets {
            if !relative_glb(&asset.path) || asset.bytes > ASSET_LIMIT {
                return Err("Host advertised an invalid shared asset".into());
            }
            let known =
                self.upload_cache.lock().map_err(display)?.get(&asset.path) == Some(&asset.digest);
            if known && cache.join(&asset.path).is_file() {
                continue;
            }
            let dest = cache.join(&asset.path);
            let parent = dest.parent().ok_or("Invalid asset destination")?;
            fs::create_dir_all(parent).map_err(display)?;
            if !fs::canonicalize(parent)
                .map_err(display)?
                .starts_with(fs::canonicalize(cache).map_err(display)?)
            {
                return Err("Asset destination escaped the cache".into());
            }
            let temp = parent.join(format!(".mapper-download-{}", Uuid::new_v4()));
            let write = async {
                use std::io::Write;
                let mut file = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&temp)
                    .map_err(display)?;
                let mut offset = 0;
                let mut digest = Sha256::new();
                while offset < asset.bytes {
                    let Response::AssetChunk(bytes) = self
                        .request(Request::AssetChunk {
                            doc,
                            path: asset.path.clone(),
                            offset,
                        })
                        .await?
                    else {
                        return Err("Unexpected asset chunk".into());
                    };
                    if bytes.is_empty()
                        || bytes.len() > ASSET_CHUNK
                        || offset + bytes.len() as u64 > asset.bytes
                    {
                        return Err("Asset changed while it was being synchronized".into());
                    }
                    file.write_all(&bytes).map_err(display)?;
                    digest.update(&bytes);
                    offset += bytes.len() as u64;
                }
                if hex_digest(digest) != asset.digest {
                    return Err("Asset hash changed during synchronization".into());
                }
                file.sync_all().map_err(display)?;
                fs::rename(&temp, &dest).map_err(display)?;
                Ok::<_, String>(())
            }
            .await;
            if write.is_err() {
                let _ = fs::remove_file(&temp);
            }
            write?;
            self.upload_cache
                .lock()
                .map_err(display)?
                .insert(asset.path, asset.digest);
            self.asset_generation
                .fetch_add(1, std::sync::atomic::Ordering::Release);
        }
        Ok(())
    }
}

impl Collaboration {
    #[cfg(feature = "desktop")]
    pub fn asset_generation(&self) -> u64 {
        self.guest.as_ref().map_or(0, |guest| {
            guest
                .asset_generation
                .load(std::sync::atomic::Ordering::Acquire)
        })
    }

    #[cfg(feature = "desktop")]
    pub fn changed_assets(&self) -> Vec<PathBuf> {
        self.guest
            .as_ref()
            .and_then(|guest| guest.upload_cache.lock().ok())
            .map(|paths| paths.keys().cloned().collect())
            .unwrap_or_default()
    }

    #[cfg(feature = "desktop")]
    pub fn import_glb(&self, path: &Path) -> Result<PathBuf, String> {
        if !path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("glb"))
        {
            return Err("Shared projects import self-contained GLB models".into());
        }
        let guest = self.guest.as_ref().ok_or("No shared host")?.clone();
        let doc = guest
            .cursor
            .lock()
            .map_err(display)?
            .document
            .ok_or("Waiting for shared map")?;
        let path = path.to_owned();
        let (send, recv) = mpsc::sync_channel(1);
        let runtime = guest.runtime.clone();
        runtime.spawn(async move {
            let result = guest.upload(doc, &path).await;
            let _ = send.send(result);
        });
        recv.recv_timeout(Duration::from_secs(300))
            .map_err(display)?
    }

    pub fn actor(&self) -> Option<String> {
        self.guest
            .as_ref()
            .and_then(|guest| guest.actor.lock().ok())
            .and_then(|id| id.clone())
    }

    pub fn remote_edit(
        &self,
        doc: u64,
        heads: Vec<String>,
        operation: Uuid,
        edit: RemoteEdit,
    ) -> Result<RemoteResponse, String> {
        self.remote_edit_receipt(doc, heads, operation, edit)
            .map(|receipt| receipt.result)
    }

    pub fn remote_edit_receipt(
        &self,
        doc: u64,
        heads: Vec<String>,
        operation: Uuid,
        edit: RemoteEdit,
    ) -> Result<EditReceipt, String> {
        self.guest
            .as_ref()
            .ok_or("No remote host")?
            .post_edit(doc, heads, operation, edit)
    }
}

fn local_only() -> bool {
    cfg!(test) || std::env::var_os("MAPPER_LOCAL_ONLY").is_some()
}

fn endpoint_builder() -> iroh::endpoint::Builder {
    if local_only() {
        Endpoint::builder(presets::Minimal)
    } else {
        Endpoint::builder(presets::N0)
    }
}

fn runtime() -> io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
}

async fn receive(recv: &mut iroh::endpoint::RecvStream) -> Result<Request, String> {
    let bytes = recv.read_to_end(FRAME_LIMIT).await.map_err(display)?;
    serde_json::from_slice(&bytes).map_err(display)
}

async fn reply(send: &mut iroh::endpoint::SendStream, response: &Response) -> Result<(), String> {
    let bytes = serde_json::to_vec(response).map_err(display)?;
    if bytes.len() > FRAME_LIMIT {
        return Err("Mapper response exceeded the protocol frame limit".into());
    }
    send.write_all(&bytes).await.map_err(display)?;
    send.finish().map_err(display)
}

async fn call(connection: &Connection, request: &Request) -> Result<Response, String> {
    match call_response(connection, request).await? {
        Response::Error(error) => Err(error),
        response => Ok(response),
    }
}

async fn call_response(connection: &Connection, request: &Request) -> Result<Response, String> {
    let (mut send, mut recv) = connection.open_bi().await.map_err(display)?;
    let bytes = serde_json::to_vec(request).map_err(display)?;
    if bytes.len() > FRAME_LIMIT {
        return Err("Mapper request exceeded the protocol frame limit".into());
    }
    send.write_all(&bytes).await.map_err(display)?;
    send.finish().map_err(display)?;
    let bytes = recv.read_to_end(FRAME_LIMIT).await.map_err(display)?;
    serde_json::from_slice(&bytes).map_err(display)
}

fn relative_glb(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("glb"))
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

fn project_assets(
    workspace: &mapper::workspace::Workspace,
) -> Result<BTreeMap<PathBuf, PathBuf>, String> {
    let Ok(project_dir) = workspace.root() else {
        return Ok(BTreeMap::new());
    };
    let root = fs::canonicalize(project_dir).map_err(display)?;
    Ok(workspace
        .editor
        .project
        .entities
        .values()
        .filter_map(|entity| {
            let EntityKind::LinkedProp { asset, .. } = &entity.kind else {
                return None;
            };
            if !relative_glb(asset) {
                return None;
            }
            let actual = fs::canonicalize(root.join(asset)).ok()?;
            (actual.starts_with(&root) && actual.is_file()).then(|| (asset.clone(), actual))
        })
        .collect())
}

fn store_upload(
    project: &Path,
    actor: &str,
    digest: &str,
    total: u64,
    offset: u64,
    bytes: &[u8],
) -> Result<Response, String> {
    use std::io::Write;
    if digest.len() != 64
        || !digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || !(12..=ASSET_LIMIT).contains(&total)
        || bytes.is_empty()
        || bytes.len() > ASSET_CHUNK
        || offset
            .checked_add(bytes.len() as u64)
            .is_none_or(|end| end > total)
    {
        return Err("Invalid GLB upload chunk".into());
    }
    let root = fs::canonicalize(project).map_err(display)?;
    let dir = root.join("assets").join("shared");
    fs::create_dir_all(&dir).map_err(display)?;
    let dir = fs::canonicalize(dir).map_err(display)?;
    if !dir.starts_with(&root) {
        return Err("Shared asset folder escaped the project".into());
    }
    let relative = PathBuf::from(format!("assets/shared/{digest}.glb"));
    let complete = dir.join(format!("{digest}.glb"));
    if let Ok(meta) = fs::symlink_metadata(&complete) {
        if !meta.is_file() || meta.file_type().is_symlink() {
            return Err("Invalid shared asset destination".into());
        }
        if fingerprint(&complete)? != (total, digest.to_owned()) {
            return Err("Existing shared asset does not match its content name".into());
        }
        return Ok(Response::Upload {
            received: total,
            path: Some(relative),
        });
    }
    let part = dir.join(format!(".{actor}-{digest}.part"));
    if let Ok(meta) = fs::symlink_metadata(&part) {
        if !meta.is_file() || meta.file_type().is_symlink() {
            return Err("Invalid upload destination".into());
        }
    }
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&part)
        .map_err(display)?;
    let received = file.metadata().map_err(display)?.len();
    if received < offset || received > total {
        return Err("Unexpected upload offset".into());
    }
    if received == offset {
        file.write_all(bytes).map_err(display)?;
    }
    let received = file.metadata().map_err(display)?.len();
    if received < total {
        return Ok(Response::Upload {
            received,
            path: None,
        });
    }
    file.sync_all().map_err(display)?;
    drop(file);
    let result = (|| {
        validate_glb(&part, total)?;
        if fingerprint(&part)? != (total, digest.to_owned()) {
            return Err("Uploaded GLB does not match its advertised hash".into());
        }
        fs::rename(&part, &complete).map_err(display)?;
        Ok(Response::Upload {
            received: total,
            path: Some(relative),
        })
    })();
    if result.is_err() {
        let _ = fs::remove_file(part);
    }
    result
}

fn validate_glb(path: &Path, size: u64) -> Result<(), String> {
    use std::io::Read;
    let mut header = [0u8; 12];
    fs::File::open(path)
        .map_err(display)?
        .read_exact(&mut header)
        .map_err(display)?;
    if header[..4] != *b"glTF"
        || header[4..8] != 2_u32.to_le_bytes()
        || u32::from_le_bytes([header[8], header[9], header[10], header[11]]) as u64 != size
    {
        return Err("Expected a complete glTF 2.0 binary model".into());
    }
    Ok(())
}

fn fingerprint(path: &Path) -> Result<(u64, String), String> {
    let file = fs::File::open(path).map_err(display)?;
    let size = file.metadata().map_err(display)?.len();
    if size > ASSET_LIMIT {
        return Err("Asset exceeds Mapper synchronization limit".into());
    }
    use std::io::Read;
    let mut digest = Sha256::new();
    let mut input = file.take(ASSET_LIMIT + 1);
    let mut buffer = [0; 65536];
    let mut bytes = 0;
    loop {
        let count = input.read(&mut buffer).map_err(display)?;
        if count == 0 {
            break;
        }
        bytes += count as u64;
        digest.update(&buffer[..count]);
    }
    if bytes != size {
        return Err("Asset size changed during indexing".into());
    }
    Ok((bytes, hex_digest(digest)))
}

fn hex_digest(digest: Sha256) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(64);
    for byte in digest.finalize() {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn display(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[cfg(test)]
#[path = "network_tests.rs"]
mod tests;
