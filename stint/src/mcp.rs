//! The same commands, served as tools over the Model Context Protocol (stdio).
//! Every result carries structured data, and every refusal says what to do next.

use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

const TOOLS: &[(&str, &str, &[&str])] = &[
    ("start", "Open an isolated workspace directory for a piece of work. Returns its path; do the work there.", &["intent", "name"]),
    ("status", "What changed in the workspace, any conflicts, whether the line moved, and which checks hold.", &[]),
    ("diff", "The workspace's change against the line.", &["path"]),
    ("save", "Name the current state. Saving itself happens automatically on every command.", &["message"]),
    ("checkpoints", "List every saved state of the workspace.", &[]),
    ("rewind", "Put the workspace's files back to a checkpoint. The state you leave stays saved.", &["target"]),
    ("sync", "Bring in what landed on the line since the workspace started. Conflicts are saved into the files, never lost.", &[]),
    ("resolve", "Mark a conflict settled when it has no markers to remove (a delete against an edit, or a binary file).", &["path"]),
    ("fork", "Open a second attempt at the same task in a new workspace.", &["name"]),
    ("abandon", "Drop this attempt. The reason is kept and shown to anyone who looks at this task or code later.", &["message"]),
    ("resume", "Reopen an abandoned attempt by change id.", &["target"]),
    ("verify", "Run the checks. Checks whose input files are unchanged reuse their evidence instead of running.", &["check"]),
    ("land", "Sync, verify and publish the workspace's change to the line atomically.", &["message"]),
    ("log", "What landed on the line, why, and what proved it.", &[]),
    ("why", "The change, intent, evidence and abandoned alternatives behind a file or one line: 'path' or 'path:line'.", &["target"]),
    ("tasks", "Every task and attempt, including abandoned ones and their reasons.", &[]),
    ("find", "Search task intents and abandon reasons. Use before starting work to see what was already tried.", &["query"]),
    ("workspaces", "All open workspaces and their paths.", &[]),
    ("undo", "Reverse the last operation, or the operation with the given id from 'ops'.", &["target"]),
    ("ops", "The log of everything done to the repository.", &[]),
    ("revert", "Prepare the reverse of a landed change in a new workspace.", &["target"]),
];

fn tool_list() -> Value {
    let tools: Vec<Value> = TOOLS
        .iter()
        .map(|(name, desc, params)| {
            let mut props = serde_json::Map::new();
            props.insert("dir".into(), json!({"type": "string", "description": "Directory to run in: the repository root or a workspace path. Defaults to where the server started."}));
            for p in *params {
                props.insert(p.to_string(), json!({"type": "string"}));
            }
            let required: Vec<&str> = match *name {
                "start" => vec!["intent"],
                "abandon" => vec!["message"],
                "rewind" | "resume" | "why" | "revert" => vec!["target"],
                "find" => vec!["query"],
                _ => vec![],
            };
            json!({"name": format!("stint_{name}"), "description": desc, "inputSchema": {"type": "object", "properties": props, "required": required}})
        })
        .collect();
    json!({ "tools": tools })
}

fn call(default_dir: &Path, name: &str, a: &Value) -> Value {
    let cmd = name.strip_prefix("stint_").unwrap_or(name);
    let s = |k: &str| a.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let dir = if s("dir").is_empty() { default_dir.to_path_buf() } else { PathBuf::from(s("dir")) };
    if !TOOLS.iter().any(|t| t.0 == cmd) {
        return json!({"content": [{"type": "text", "text": format!("unknown tool {name}")}], "isError": true});
    }
    let mut argv = vec![cmd.to_string()];
    for key in ["intent", "target", "query", "path", "check"] {
        if !s(key).is_empty() {
            argv.push(s(key));
        }
    }
    if cmd == "fork" && !s("name").is_empty() {
        argv.push(s("name"));
    } else if !s("name").is_empty() {
        argv.extend(["--name".to_string(), s("name")]);
    }
    if !s("message").is_empty() {
        argv.extend(["-m".to_string(), s("message")]);
    }
    match crate::dispatch(argv, &dir) {
        Ok(o) => {
            let mut d = o.data;
            if let Some(m) = d.as_object_mut() {
                m.insert("ok".into(), json!(true));
            }
            json!({"content": [{"type": "text", "text": o.text}], "structuredContent": d})
        }
        Err(f) => {
            let mut text = f.error.clone();
            if !f.next.is_empty() {
                text += &format!("\nNext: {}", f.next.join(" | "));
            }
            json!({"content": [{"type": "text", "text": text}], "structuredContent": {"ok": false, "error": f.error, "next": f.next}, "isError": true})
        }
    }
}

pub fn serve(dir: &Path) {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<Value>(&line) else {
            let _ = writeln!(stdout, "{}", json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "parse error"}}));
            let _ = stdout.flush();
            continue;
        };
        let Some(id) = req.get("id").cloned() else { continue }; // notification
        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let result = match method {
            "initialize" => Ok(json!({
                "protocolVersion": req["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "stint", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "Stint is this project's source control. Call stint_find before starting work to see what was tried before, stint_start to get a workspace directory, edit files there, then stint_land. Everything is saved automatically and any operation can be reversed with stint_undo."
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(tool_list()),
            "tools/call" => Ok(call(dir, req["params"]["name"].as_str().unwrap_or(""), &req["params"]["arguments"])),
            _ => Err(json!({"code": -32601, "message": format!("method not found: {method}")})),
        };
        let resp = match result {
            Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
            Err(e) => json!({"jsonrpc": "2.0", "id": id, "error": e}),
        };
        let _ = writeln!(stdout, "{resp}");
        let _ = stdout.flush();
    }
}
