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
mod assets;
mod guest;
mod host;
use assets::*;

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

#[cfg(test)]
#[path = "network_tests.rs"]
mod tests;
