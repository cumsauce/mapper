//! What an agent sees when a call fails: a tool result flagged as an error
//! with the reason as text, never a protocol error. Runs `mapper --mcp`
//! headless, away from any open Mapper window.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

fn exchange(requests: &[Value]) -> Vec<Value> {
    let dir = std::env::temp_dir().join(format!("mapper-contract-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("windows")).unwrap_or_else(|e| panic!("mkdir: {e}"));
    let mut child = Command::new(env!("CARGO_BIN_EXE_mapper"))
        .arg("--mcp")
        .env("HOME", &dir)
        .env("MAPPER_WINDOWS_DIR", dir.join("windows"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|e| panic!("spawn: {e}"));
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        panic!("no pipes")
    };
    let mut lines = BufReader::new(stdout).lines();
    let mut replies = Vec::new();
    let mut ask = |stdin: &mut std::process::ChildStdin, request: &Value| -> Value {
        writeln!(stdin, "{request}").unwrap_or_else(|e| panic!("write: {e}"));
        stdin.flush().unwrap_or_else(|e| panic!("flush: {e}"));
        loop {
            let Some(Ok(line)) = lines.next() else {
                panic!("server closed")
            };
            let reply: Value =
                serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}"));
            if reply["id"] == request["id"] {
                return reply;
            }
        }
    };
    ask(
        &mut stdin,
        &json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {},
        "clientInfo": {"name": "test", "version": "0"}}}),
    );
    writeln!(
        stdin,
        r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#
    )
    .unwrap_or_else(|e| panic!("write: {e}"));
    for request in requests {
        replies.push(ask(&mut stdin, request));
    }
    drop(stdin);
    let _ = child.kill();
    let _ = child.wait();
    replies
}

fn call(id: u64, name: &str, arguments: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
           "params": {"name": name, "arguments": arguments}})
}

fn text(reply: &Value) -> String {
    reply["result"]["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["text"].as_str())
        .collect()
}

#[test]
fn failures_are_tool_results_not_protocol_errors() {
    let replies = exchange(&[
        call(1, "inspect_map", json!({})),
        call(
            2,
            "edit_map",
            json!({"doc": 987654321, "author": "test", "description": "x", "commands": []}),
        ),
        call(3, "inspect_map", json!({"bogus_field": true})),
        call(4, "no_such_tool", json!({})),
    ]);
    assert_eq!(
        replies[0]["result"]["isError"],
        json!(false),
        "{}",
        replies[0]
    );
    // A domain failure: the model reads the reason.
    assert!(replies[1].get("error").is_none(), "{}", replies[1]);
    assert_eq!(
        replies[1]["result"]["isError"],
        json!(true),
        "{}",
        replies[1]
    );
    assert!(
        !text(&replies[1]).contains("deserialize"),
        "a domain failure, not bad arguments: {}",
        replies[1]
    );
    // A misspelled argument is rejected, by name.
    assert!(replies[2].get("error").is_none(), "{}", replies[2]);
    assert_eq!(
        replies[2]["result"]["isError"],
        json!(true),
        "{}",
        replies[2]
    );
    assert!(text(&replies[2]).contains("bogus_field"), "{}", replies[2]);
    // An unknown tool is the protocol's to report.
    assert!(replies[3].get("error").is_some(), "{}", replies[3]);
}
