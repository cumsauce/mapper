//! Agents work in whatever map is open on this machine. A Mapper window
//! offers its session on a private local socket, and `mapper --mcp` forwards
//! to it instead of editing a copy of its own. No invite is needed: only this
//! user can reach the socket. Invites remain for other machines.
use crate::mcp::Server;
use mapper::workspace::SharedWorkspace;
use rmcp::ServiceExt;
use serde_json::{Value, json};
use std::{
    fs, io,
    os::unix::{
        fs::{DirBuilderExt, PermissionsExt},
        net::UnixStream as StdStream,
    },
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader, Lines},
    net::{UnixListener, UnixStream},
};

/// Where open windows announce themselves.
fn directory() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("MAPPER_WINDOWS_DIR") {
        return Some(path.into());
    }
    let home = PathBuf::from(std::env::var_os("HOME")?);
    Some(if cfg!(target_os = "macos") {
        home.join("Library/Application Support/Mapper/windows")
    } else {
        home.join(".local/state/mapper/windows")
    })
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Offers `session` to local agents for as long as this process runs.
pub fn offer(session: SharedWorkspace, collaboration: Option<crate::network::Collaboration>) {
    std::thread::spawn(move || {
        if let Err(error) = listen(session, collaboration) {
            eprintln!("Mapper local agents unavailable: {error}");
        }
    });
}

fn listen(
    session: SharedWorkspace,
    collaboration: Option<crate::network::Collaboration>,
) -> io::Result<()> {
    let directory = directory().ok_or_else(|| io::Error::other("no home directory"))?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&directory)?;
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))?;
    let socket = directory.join(format!("{}.sock", std::process::id()));
    let note = socket.with_extension("json");
    let _ = fs::remove_file(&socket);
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?
        .block_on(async {
            let listener = UnixListener::bind(&socket)?;
            let mut announced = None;
            let mut ticks = tokio::time::interval(Duration::from_millis(300));
            loop {
                tokio::select! {
                    accepted = listener.accept() => {
                        let (stream, _) = accepted?;
                        let server = Server::in_window(session.clone(), collaboration.clone());
                        tokio::spawn(async move {
                            if let Ok(service) = server.serve(stream.into_split()).await {
                                let _ = service.waiting().await;
                            }
                        });
                    }
                    _ = ticks.tick() => {
                        let path = session.lock().ok().map(|s| s.path.clone());
                        if let Some(path) = path
                            && announced.as_ref() != Some(&path)
                        {
                            fs::write(&note, json!({"path": path}).to_string())?;
                            announced = Some(path);
                        }
                    }
                }
            }
        })
}

struct Window {
    socket: PathBuf,
    path: Option<PathBuf>,
    changed: SystemTime,
}

/// Running windows, most recently changed first. Leftovers are removed.
fn windows() -> Vec<Window> {
    let Some(entries) = directory().and_then(|d| fs::read_dir(d).ok()) else {
        return Vec::new();
    };
    let mut found: Vec<Window> = entries
        .filter_map(|entry| {
            let note = entry.ok()?.path();
            if note.extension()? != "json" {
                return None;
            }
            let socket = note.with_extension("sock");
            if StdStream::connect(&socket).is_err() {
                let _ = fs::remove_file(&note);
                let _ = fs::remove_file(&socket);
                return None;
            }
            let value: Value = serde_json::from_slice(&fs::read(&note).ok()?).ok()?;
            Some(Window {
                socket,
                path: value["path"].as_str().map(PathBuf::from),
                changed: fs::metadata(&note).ok()?.modified().ok()?,
            })
        })
        .collect();
    found.sort_by_key(|window| std::cmp::Reverse(window.changed));
    found
}

type Reader = Box<dyn AsyncRead + Send + Unpin>;
type Writer = Box<dyn AsyncWrite + Send + Unpin>;

/// One MCP server being forwarded to.
struct Upstream {
    lines: Lines<BufReader<Reader>>,
    writer: Writer,
}

impl Upstream {
    fn new(reader: Reader, writer: Writer) -> Self {
        Self {
            lines: BufReader::new(reader).lines(),
            writer,
        }
    }

    async fn send(&mut self, line: &str) -> io::Result<()> {
        self.writer.write_all(line.as_bytes()).await?;
        self.writer.write_all(b"\n").await?;
        self.writer.flush().await
    }

    /// Sends a request and returns everything up to and including its answer.
    async fn call(&mut self, line: &str, id: &Value) -> io::Result<Vec<String>> {
        self.send(line).await?;
        let mut replies = Vec::new();
        while let Some(reply) = self.lines.next_line().await? {
            let answered = serde_json::from_str::<Value>(&reply)
                .is_ok_and(|value| value.get("id") == Some(id) && value.get("method").is_none());
            replies.push(reply);
            if answered {
                return Ok(replies);
            }
        }
        Err(io::ErrorKind::UnexpectedEof.into())
    }
}

/// Tools that leave a private map untouched, so a window may still take over.
const LOOKING: [&str; 4] = [
    "inspect_map",
    "describe_op",
    "list_materials",
    "plugin_report",
];

struct Proxy {
    own: Upstream,
    /// The window being worked in, and its socket.
    window: Option<(PathBuf, Upstream)>,
    /// The private map has been opened or edited.
    own_used: bool,
    initialize: Option<(String, Value)>,
}

impl Proxy {
    async fn attach(&mut self, socket: &Path) -> io::Result<()> {
        if self.window.as_ref().is_some_and(|(at, _)| at == socket) {
            return Ok(());
        }
        let (line, id) = self
            .initialize
            .clone()
            .ok_or_else(|| io::Error::other("not initialized"))?;
        let (reader, writer) = UnixStream::connect(socket).await?.into_split();
        let mut upstream = Upstream::new(Box::new(reader), Box::new(writer));
        upstream.call(&line, &id).await?;
        upstream
            .send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
            .await?;
        self.window = Some((socket.to_owned(), upstream));
        Ok(())
    }

    /// Picks where a tool call goes, and may replace the call.
    async fn route(&mut self, message: &mut Value) -> io::Result<()> {
        let name = message["params"]["name"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let path = message["params"]["arguments"]["path"]
            .as_str()
            .map(PathBuf::from);
        match name.as_str() {
            "open_map" => {
                let open = path.and_then(|path| {
                    windows()
                        .into_iter()
                        .find(|w| w.path.as_deref().is_some_and(|p| same_file(p, &path)))
                });
                match open {
                    // Already on screen: join it rather than load a copy.
                    Some(window) => {
                        self.attach(&window.socket).await?;
                        message["params"] = json!({"name": "inspect_map", "arguments": {}});
                    }
                    None => {
                        self.window = None;
                        self.own_used = true;
                    }
                }
            }
            "inspect_map" if self.window.is_none() && !self.own_used => {
                if let Some(window) = windows().first() {
                    self.attach(&window.socket).await?;
                }
            }
            name if self.window.is_none() && !LOOKING.contains(&name) => self.own_used = true,
            _ => {}
        }
        Ok(())
    }

    /// Handles one line from the client and returns the lines to answer with.
    async fn handle(&mut self, line: String) -> io::Result<Vec<String>> {
        let Ok(mut message) = serde_json::from_str::<Value>(&line) else {
            self.own.send(&line).await?;
            return Ok(Vec::new());
        };
        let Some(id) = message.get("id").cloned() else {
            // The window had its own handshake.
            self.own.send(&line).await?;
            return Ok(Vec::new());
        };
        let mut line = line;
        match message["method"].as_str() {
            Some("initialize") => self.initialize = Some((line.clone(), id.clone())),
            Some("tools/call") => {
                // A window that vanished mid-choice leaves the call here.
                let _ = self.route(&mut message).await;
                line = message.to_string();
                if let Some((_, window)) = &mut self.window {
                    return match window.call(&line, &id).await {
                        Ok(replies) => Ok(replies),
                        Err(_) => {
                            self.window = None;
                            Ok(vec![
                                // A failed call, not a protocol fault: the model reads it.
                                json!({"jsonrpc": "2.0", "id": id, "result": {
                                    "isError": true,
                                    "content": [{"type": "text", "text": "the Mapper window closed; open_map its file to continue"}],
                                    "structuredContent": {"error": "the Mapper window closed; open_map its file to continue"},
                                }})
                                .to_string(),
                            ])
                        }
                    };
                }
            }
            _ => {}
        }
        self.own.call(&line, &id).await
    }
}

/// Serves MCP on stdio, working in an open window whenever there is one and in
/// `session` otherwise.
pub fn serve(session: SharedWorkspace) -> Result<(), Box<dyn std::error::Error>> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let (near, far) = tokio::io::duplex(1 << 20);
            tokio::spawn(async move {
                let server = Server::new(session, None);
                if let Ok(service) = server.serve(tokio::io::split(far)).await {
                    let _ = service.waiting().await;
                }
            });
            let (reader, writer) = tokio::io::split(near);
            let mut proxy = Proxy {
                own: Upstream::new(Box::new(reader), Box::new(writer)),
                window: None,
                own_used: false,
                initialize: None,
            };
            let mut input = BufReader::new(tokio::io::stdin()).lines();
            let mut output = tokio::io::stdout();
            while let Some(line) = input.next_line().await? {
                for reply in proxy.handle(line).await? {
                    output.write_all(reply.as_bytes()).await?;
                    output.write_all(b"\n").await?;
                }
                output.flush().await?;
            }
            Ok(())
        })
}
