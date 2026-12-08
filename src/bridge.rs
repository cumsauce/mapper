//! Isolated Modeler edit/export bridge. No shell or shared Modeler server is used.
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    path::{Component, Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Debug)]
pub enum BridgeEvent {
    Opened,
    Exporting,
    Reload(PathBuf),
    Error(String),
    Closed,
}
pub struct Bridge {
    events: Receiver<BridgeEvent>,
    stop: Arc<AtomicBool>,
}
impl Bridge {
    /// Start an independent Modeler window and watch its authored source for saves.
    pub fn open(root: &Path, source: &Path, asset: &Path) -> Result<Self, String> {
        let root = root
            .canonicalize()
            .map_err(|e| format!("project root: {e}"))?;
        validate_paths(&root, source, asset)?;
        let source = source.to_owned();
        let asset = asset.to_owned();
        let binary = env::var_os("MODELER_BINARY").unwrap_or_else(|| "modeler".into());
        let child = Command::new(&binary)
            .arg("--model")
            .arg(root.join(&source))
            .current_dir(&root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("could not start Modeler: {e}"))?;
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let (tx, events) = mpsc::channel();
        thread::spawn(move || watch(root, source, asset, binary, child, flag, tx));
        Ok(Self { events, stop })
    }
    pub fn poll(&self) -> Vec<BridgeEvent> {
        self.events.try_iter().collect()
    }
}
impl Drop for Bridge {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
fn relative(path: &Path) -> bool {
    !path.as_os_str().is_empty() && path.components().all(|c| matches!(c, Component::Normal(_)))
}
fn validate_paths(root: &Path, source: &Path, asset: &Path) -> Result<(), String> {
    if !relative(source) || !relative(asset) || source == asset {
        return Err(
            "source and asset must be distinct project-relative paths without traversal".into(),
        );
    }
    if asset
        .extension()
        .and_then(|x| x.to_str())
        .is_none_or(|x| !x.eq_ignore_ascii_case("glb"))
    {
        return Err("linked asset must have a .glb extension".into());
    }
    let src = root
        .join(source)
        .canonicalize()
        .map_err(|e| format!("source: {e}"))?;
    let dest = root.join(asset);
    let parent = dest
        .parent()
        .ok_or("asset needs a parent directory")?
        .canonicalize()
        .map_err(|e| format!("asset parent: {e}"))?;
    if !src.starts_with(root) || !parent.starts_with(root) {
        return Err("source or asset resolves outside the project".into());
    }
    if dest.exists() {
        let canonical = dest.canonicalize().map_err(|e| format!("asset: {e}"))?;
        if !canonical.starts_with(root) || canonical == src {
            return Err("asset resolves outside the project or aliases the source".into());
        }
    }
    Ok(())
}
fn watch(
    root: PathBuf,
    source: PathBuf,
    asset: PathBuf,
    binary: std::ffi::OsString,
    mut gui: Child,
    stop: Arc<AtomicBool>,
    tx: Sender<BridgeEvent>,
) {
    let _ = tx.send(BridgeEvent::Opened);
    let mut last = fs::read(root.join(&source)).ok();
    let mut pending: Option<(Vec<u8>, Instant)> = None;
    let mut closed_at = None;
    loop {
        if stop.load(Ordering::Relaxed) {
            // Do not terminate the editor: it may contain unsaved work.
            thread::spawn(move || {
                let _ = gui.wait();
            });
            break;
        }
        match gui.try_wait() {
            Ok(Some(_)) => {
                closed_at.get_or_insert_with(Instant::now);
            }
            Err(e) => {
                let _ = tx.send(BridgeEvent::Error(format!("Modeler process: {e}")));
                break;
            }
            Ok(None) => {}
        }
        match validate_paths(&root, &source, &asset)
            .and_then(|_| fs::read(root.join(&source)).map_err(|e| e.to_string()))
        {
            Ok(bytes) if last.as_ref() != Some(&bytes) => {
                if pending.as_ref().is_none_or(|(old, _)| *old != bytes) {
                    pending = Some((bytes, Instant::now()));
                } else if pending
                    .as_ref()
                    .is_some_and(|(_, t)| t.elapsed() >= Duration::from_millis(500))
                {
                    let snapshot = pending.take().map(|v| v.0).unwrap_or_default();
                    let _ = tx.send(BridgeEvent::Exporting);
                    match export(&root, &source, &asset, &binary, &snapshot, &stop) {
                        Ok(true) => {
                            last = Some(snapshot);
                            let _ = tx.send(BridgeEvent::Reload(asset.clone()));
                        }
                        Ok(false) => {}
                        Err(e) => {
                            last = Some(snapshot);
                            let _ = tx.send(BridgeEvent::Error(e));
                        }
                    }
                }
            }
            Ok(_) => {
                pending = None;
            }
            Err(e) => {
                let _ = tx.send(BridgeEvent::Error(e));
                break;
            }
        }
        if closed_at.is_some_and(|t| t.elapsed() >= Duration::from_secs(1)) && pending.is_none() {
            let _ = tx.send(BridgeEvent::Closed);
            break;
        }
        thread::sleep(Duration::from_millis(200));
    }
}
static NEXT: AtomicU64 = AtomicU64::new(0);
fn export(
    root: &Path,
    source: &Path,
    asset: &Path,
    binary: &std::ffi::OsStr,
    snapshot: &[u8],
    stop: &AtomicBool,
) -> Result<bool, String> {
    validate_paths(root, source, asset)?;
    let document: Value =
        serde_json::from_slice(snapshot).map_err(|e| format!("invalid Modeler source: {e}"))?;
    let name = document
        .get("name")
        .and_then(Value::as_str)
        .filter(|x| !x.is_empty())
        .ok_or("Modeler source has no document name")?;
    let output = root.join(asset);
    let parent = output.parent().ok_or("asset has no parent")?;
    let temp = parent.join(format!(
        ".mapper-export-{}-{}.glb",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| {
        let mut child = Command::new(binary)
            .arg("--headless")
            .arg("--model")
            .arg(root.join(source))
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("start headless Modeler: {e}"))?;
        let result = run_protocol(&mut child, name, &temp, stop);
        let _ = child.kill();
        let _ = child.wait();
        result?;
        if fs::read(root.join(source)).map_err(|e| e.to_string())? != snapshot {
            return Ok(false);
        }
        validate_paths(root, source, asset)?;
        let metadata =
            fs::metadata(&temp).map_err(|e| format!("export did not produce GLB: {e}"))?;
        if metadata.len() < 12 {
            return Err("Modeler produced an incomplete GLB".into());
        }
        let bytes = fs::read(&temp).map_err(|e| e.to_string())?;
        if &bytes[..4] != b"glTF" {
            return Err("Modeler did not produce a GLB".into());
        }
        fs::rename(&temp, &output).map_err(|e| format!("replace linked GLB: {e}"))?;
        Ok(true)
    })();
    let _ = fs::remove_file(temp);
    result
}
fn run_protocol(
    child: &mut Child,
    doc: &str,
    temp: &Path,
    stop: &AtomicBool,
) -> Result<(), String> {
    let mut input = child.stdin.take().ok_or("missing Modeler stdin")?;
    let output = child.stdout.take().ok_or("missing Modeler stdout")?;
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if let Ok(value) = serde_json::from_str::<Value>(&line) {
                if tx.send(value).is_err() {
                    break;
                }
            }
        }
    });
    let send = |input: &mut std::process::ChildStdin, value: Value| -> Result<(), String> {
        writeln!(input, "{value}")
            .and_then(|_| input.flush())
            .map_err(|e| format!("Modeler stdin: {e}"))
    };
    send(
        &mut input,
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"mapper","version":"0.1"}}}),
    )?;
    response(&rx, 1, stop)?;
    send(
        &mut input,
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    )?;
    let path = temp.to_str().ok_or("export path is not valid UTF-8")?;
    send(
        &mut input,
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"export_model","arguments":{"doc":doc,"path":path,"format":"glb","optimize":{"preset":"game","textures":"embed_png"}}}}),
    )?;
    let reply = response(&rx, 2, stop)?;
    if reply.get("error").is_some()
        || reply.pointer("/result/isError").and_then(Value::as_bool) == Some(true)
    {
        return Err(format!("Modeler export failed: {reply}"));
    }
    if reply.get("result").is_none() {
        return Err("Modeler returned no export result".into());
    }
    Ok(())
}
fn response(rx: &Receiver<Value>, id: u64, stop: &AtomicBool) -> Result<Value, String> {
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err("Modeler export cancelled".into());
        }
        if Instant::now() >= deadline {
            return Err("Modeler export timed out".into());
        }
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(v) if v.get("id").and_then(Value::as_u64) == Some(id) => {
                if v.get("error").is_some() {
                    return Err(format!("Modeler RPC failed: {v}"));
                }
                return Ok(v);
            }
            Ok(_) => {}
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(e) => return Err(format!("Modeler disconnected: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn root() -> PathBuf {
        let p = env::temp_dir().join(format!(
            "mapper-bridge-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        fs::write(p.join("source file.json"), "{}").unwrap();
        p.canonicalize().unwrap()
    }
    #[test]
    fn paths_are_project_relative_and_allow_spaces() {
        let p = root();
        assert!(
            validate_paths(
                &p,
                Path::new("source file.json"),
                Path::new("linked file.glb")
            )
            .is_ok()
        );
        assert!(validate_paths(&p, Path::new("../outside.json"), Path::new("linked.glb")).is_err());
        assert!(
            validate_paths(&p, Path::new("source file.json"), Path::new("/tmp/out.glb")).is_err()
        );
        assert!(validate_paths(&p, Path::new("source file.json"), Path::new("wrong.txt")).is_err());
        fs::remove_dir_all(p).unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn symlink_escape_is_rejected() {
        let p = root();
        std::os::unix::fs::symlink(env::temp_dir(), p.join("escape")).unwrap();
        assert!(
            validate_paths(
                &p,
                Path::new("source file.json"),
                Path::new("escape/out.glb")
            )
            .is_err()
        );
        fs::remove_dir_all(p).unwrap();
    }
    #[test]
    fn response_filters_notifications_and_reports_errors() {
        let (tx, rx) = mpsc::channel();
        tx.send(json!({"method":"notification"})).unwrap();
        tx.send(json!({"id":3,"error":{"message":"bad"}})).unwrap();
        assert!(
            response(&rx, 3, &AtomicBool::new(false))
                .unwrap_err()
                .contains("bad")
        );
    }
}
