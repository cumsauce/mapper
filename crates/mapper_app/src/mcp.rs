//! Stdio MCP adapter for the same session used by the native editor.
use base64::{Engine, engine::general_purpose::STANDARD};
use mapper::{
    Command, Project,
    diagnostics::{
        audit::audit_map,
        pairs::measure_pair,
        routes::{check_route, marker_position},
        sections::{SectionRequest, section_map},
        surfaces::{Geometry, GeometryScope, Lod, Probe},
        views::{Camera, Cut, Lighting, view},
    },
    workspace::{RemoteEdit, RemoteResponse, SharedWorkspace, Workspace},
};
use mapper_network::{Collaboration, Presence};
use rmcp::{
    ErrorData, ServiceExt,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{CallToolResult, Content, ServerCapabilities, ServerInfo},
    tool, tool_handler, tool_router,
};
use scene_queries::{
    SectionAxis,
    walk::{Agent, WalkSpec},
};
use scene_raster::{DiagnosticView, PerspectiveCamera};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use uuid::Uuid;
mod describe;
mod edits;
mod params;
mod patch;
mod senses;
use describe::*;
use params::*;
use patch::*;

/// A document ID and the heads it was inspected at.
type Inspected = (u64, Vec<String>);

#[derive(Clone)]
pub struct Server {
    session: SharedWorkspace,
    tool_router: ToolRouter<Self>,
    actor: Uuid,
    collaboration: Arc<Mutex<Option<Collaboration>>>,
    /// The document and heads last inspected.
    inspected: Arc<Mutex<Option<Inspected>>>,
    /// This connection edits the map a person has open.
    window: bool,
}

#[tool_router]
impl Server {
    pub fn new(session: SharedWorkspace, collaboration: Option<Collaboration>) -> Self {
        Self {
            session,
            tool_router: Self::tool_router() + Self::senses_router() + Self::edits_router(),
            actor: Uuid::new_v4(),
            collaboration: Arc::new(Mutex::new(collaboration)),
            inspected: Arc::new(Mutex::new(None)),
            window: false,
        }
    }

    #[cfg(unix)]
    pub fn in_window(session: SharedWorkspace, collaboration: Option<Collaboration>) -> Self {
        Self {
            window: true,
            ..Self::new(session, collaboration)
        }
    }

    /// The shared session this agent joined, if it is a guest in one.
    fn attached(&self) -> Option<Collaboration> {
        self.collaboration
            .lock()
            .ok()?
            .clone()
            .filter(|collaboration| !collaboration.is_host())
    }

    /// The workspace. A call that panicked while holding it leaves the lock
    /// poisoned; later calls go on rather than failing for good. A call whose
    /// caller already gave up (see [`guarded`]) does not start.
    fn session(&self) -> Result<MutexGuard<'_, Workspace>, ErrorData> {
        check_abandoned()?;
        let session = self.session.lock().unwrap_or_else(PoisonError::into_inner);
        check_abandoned()?;
        Ok(session)
    }

    fn snapshot(&self, doc: u64) -> Result<(Project, Vec<String>, Option<PathBuf>), ErrorData> {
        let mut session = self.session()?;
        session.authorize(doc).map_err(problem)?;
        let root = session.root().ok().map(PathBuf::from);
        Ok((session.editor.project.clone(), session.heads(), root))
    }

    /// Open a saved Mapper project or create a blank map. `migrated` lists
    /// the plugins whose `migrate` hooks rewrote its entities as it opened.
    #[tool]
    fn open_map(&self, Parameters(args): Parameters<OpenMap>) -> Result<CallToolResult, ErrorData> {
        if self.attached().is_some() {
            return Err(problem("Only the host can open another shared map".into()));
        }
        let mut session = self.session()?;
        if let Some(path) = args.path {
            session.open(path).map_err(problem)?;
        } else {
            session
                .create(args.name.unwrap_or_else(|| "Untitled".into()))
                .map_err(problem)?;
        }
        let mut result = json!({"doc": session.document_id});
        if !session.migrated.is_empty() {
            result["migrated"] = json!(session.migrated);
        }
        Ok(CallToolResult::structured(result))
    }

    /// Save the open map atomically.
    #[tool]
    fn save_map(&self, Parameters(args): Parameters<SaveMap>) -> Result<CallToolResult, ErrorData> {
        let mut session = self.session()?;
        session.authorize(args.doc).map_err(problem)?;
        if args.compact {
            session.compact(50).map_err(problem)?;
        }
        session.save(args.path).map_err(problem)?;
        Ok(CallToolResult::structured(json!({"path": session.path})))
    }

    /// Join a map someone is editing, using the invite file they saved from
    /// Mapper's Settings > Invite agent. Edits then appear in their window.
    /// Save or discard changes to this session's own map first.
    #[tool]
    fn join_map(&self, Parameters(args): Parameters<JoinMap>) -> Result<CallToolResult, ErrorData> {
        {
            let mut slot = self
                .collaboration
                .lock()
                .map_err(|_| problem("MCP session unavailable".into()))?;
            if slot.is_some() {
                return Err(problem(
                    "this process is already in a shared session".into(),
                ));
            }
            if self.session()?.dirty() {
                return Err(problem(
                    "the open map has unsaved changes; save_map first".into(),
                ));
            }
            let name = args.name.unwrap_or_else(|| "Agent".into());
            *slot = Some(
                Collaboration::join(&args.invite, name, self.session.clone()).map_err(problem)?,
            );
        }
        let started = std::time::Instant::now();
        while !self.attached().is_some_and(|guest| guest.connected()) {
            if started.elapsed() > std::time::Duration::from_secs(20) {
                return Err(problem(
                    "no answer from the host yet; it keeps retrying, so call inspect_map shortly"
                        .into(),
                ));
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let session = self.session()?;
        Ok(CallToolResult::structured(json!({
            "doc": session.document_id,
            "name": session.editor.project.name,
            "entities": session.editor.project.entities.len(),
        })))
    }

    /// Export the current map as a Bevy BSN scene package.
    #[tool]
    fn export_map(
        &self,
        Parameters(args): Parameters<Export>,
    ) -> Result<CallToolResult, ErrorData> {
        let (project, root) = {
            let session = self.session()?;
            session.authorize(args.doc).map_err(problem)?;
            (
                session.editor.project.clone(),
                session.root().map_err(problem)?.to_owned(),
            )
        };
        let compact = args.compact.unwrap_or(true);
        let options = mapper::export::Options {
            compact,
            ktx2: match args.textures {
                Some(textures) => textures == params::ExportTextures::Ktx2,
                None => compact,
            },
        };
        mapper::export::export_project_with(&project, &root, &args.path, options)
            .map_err(|error| problem(error.to_string()))?;
        Ok(CallToolResult::structured(json!({"path": args.path})))
    }
}

/// How long a call may run before it answers that its outcome is unknown.
const CALL_TIMEOUT: Duration = Duration::from_secs(300);

thread_local! {
    /// Set on the worker thread of a call whose caller gave up waiting.
    static ABANDONED: std::cell::RefCell<Option<Arc<AtomicBool>>> = const { std::cell::RefCell::new(None) };
}

fn check_abandoned() -> Result<(), ErrorData> {
    let gone = ABANDONED.with(|a| {
        a.borrow()
            .as_ref()
            .is_some_and(|f| f.load(Ordering::Relaxed))
    });
    if gone {
        Err(ErrorData::internal_error(
            "not run: the call timed out before it started",
            None,
        ))
    } else {
        Ok(())
    }
}

/// A domain failure as the model should see it: a tool result with the
/// reason as text, flagged as an error, not a protocol error.
fn failure(message: impl Into<String>) -> CallToolResult {
    CallToolResult::structured_error(json!({ "error": message.into() }))
}

/// Runs one tool call off the async workers, so a slow or stuck call cannot
/// hold them, and answers every outcome as a tool result: success, a domain
/// error, a panic (the server carries on), or a timeout (the outcome is then
/// unknown; the call is cancelled only if it has not started).
async fn guarded(
    timeout: Duration,
    work: impl FnOnce() -> Result<CallToolResult, ErrorData> + Send + 'static,
) -> Result<CallToolResult, ErrorData> {
    let abandoned = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&abandoned);
    let task = tokio::task::spawn_blocking(move || {
        ABANDONED.with(|a| *a.borrow_mut() = Some(flag));
        let result = work();
        ABANDONED.with(|a| *a.borrow_mut() = None);
        result
    });
    match tokio::time::timeout(timeout, task).await {
        Ok(Ok(Ok(result))) => Ok(result),
        // Tool-not-found is the protocol's, not a failed call.
        Ok(Ok(Err(error))) if error.message == "tool not found" => Err(error),
        Ok(Ok(Err(error))) => Ok(failure(error.message.to_string())),
        Ok(Err(joined)) => {
            let what = match joined.try_into_panic() {
                Ok(panic) => panic
                    .downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| panic.downcast_ref::<String>().cloned())
                    .unwrap_or_default(),
                Err(_) => "the call was cancelled".into(),
            };
            Ok(failure(format!(
                "internal error (a mapper bug): {what}. The server is still running; check the map with inspect_map before retrying"
            )))
        }
        Err(_) => {
            abandoned.store(true, Ordering::Relaxed);
            Ok(failure(format!(
                "timed out after {} s: the outcome is unknown. A call already running may still finish, so inspect_map before retrying (retrying edit_map with the same operation_id is safe); a call still waiting for its turn is cancelled",
                timeout.as_secs()
            )))
        }
    }
}

#[tool_handler(router = self.tool_router)]
impl rmcp::ServerHandler for Server {
    async fn call_tool(
        &self,
        request: rmcp::model::CallToolRequestParams,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let server = self.clone();
        let handle = tokio::runtime::Handle::current();
        guarded(CALL_TIMEOUT, move || {
            let context =
                rmcp::handler::server::tool::ToolCallContext::new(&server, request, context);
            handle.block_on(server.tool_router.call(context))
        })
        .await
    }

    fn get_info(&self) -> ServerInfo {
        ServerInfo::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(rmcp::model::Implementation::new("mapper", env!("CARGO_PKG_VERSION")))
            .with_instructions("Call inspect_map for the current doc and heads. Call describe_op before editing for command examples and schemas. Use edit_map for atomic batches and suggest for review. Coordinates use meters and Y up.")
    }
}

fn problem(message: String) -> ErrorData {
    ErrorData::invalid_params(message, None)
}

pub fn serve(
    session: SharedWorkspace,
    collaboration: Option<Collaboration>,
) -> Result<(), Box<dyn std::error::Error>> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(async {
            Server::new(session, collaboration)
                .serve(rmcp::transport::stdio())
                .await?
                .waiting()
                .await?;
            Ok(())
        })
}

#[cfg(test)]
mod discovery_tests;

#[cfg(test)]
mod patch_tests;

#[cfg(test)]
mod contract_tests;
