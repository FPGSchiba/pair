//! Called by Claude Code. Fast and silent, and does nothing outside a pairing session.

use crate::{git, log};
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

pub fn run(name: &str) {
    let mut text = String::new();
    let _ = std::io::stdin().read_to_string(&mut text);
    let Ok(input) = serde_json::from_str::<Value>(&text) else {
        return;
    };
    let Some(root) = session_root(&input) else {
        return;
    };
    let state = root.join(".pair");
    let sub_agent = input["agent_id"].is_string();
    match name {
        "guard" => {
            if let Some(reason) = guard(&root, &input) {
                println!(
                    "{}",
                    json!({ "hookSpecificOutput": { "hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": reason } })
                );
            }
        }
        // Claude Code also starts turns by itself, for example for watcher events.
        "prompt" if !sub_agent => {
            let event = input["prompt"]
                .as_str()
                .is_some_and(|p| p.contains("<task-notification>"));
            let _ = std::fs::write(state.join("turn"), if event { "event" } else { "you" });
            if !event {
                log::write(&state, "you", json!({}));
            }
        }
        "stop" if !sub_agent => {
            let message = input["last_assistant_message"]
                .as_str()
                .unwrap_or("")
                .trim();
            let event = std::fs::read_to_string(state.join("turn")).is_ok_and(|t| t == "event");
            if event && message.chars().count() > 1 {
                log::write(
                    &state,
                    "remark",
                    json!({ "length": message.chars().count() }),
                );
            }
            // Whatever comes next without a new prompt is an event.
            let _ = std::fs::write(state.join("turn"), "event");
        }
        _ => {}
    }
}

/// The project this session pairs on, if it does.
fn session_root(input: &Value) -> Option<PathBuf> {
    let here = PathBuf::from(input["cwd"].as_str()?);
    let root = here
        .ancestors()
        .find(|d| d.join(".pair").join("session").exists())?;
    let paired = std::fs::read_to_string(root.join(".pair/session")).ok()?;
    let known = paired != "any" && !paired.contains('$');
    (!known || input["session_id"] == paired.as_str()).then(|| root.to_path_buf())
}

fn guard(root: &Path, input: &Value) -> Option<String> {
    let tool = &input["tool_input"];
    let path = tool["file_path"]
        .as_str()
        .or(tool["notebook_path"].as_str())?;
    let path = PathBuf::from(input["cwd"].as_str()?).join(path);
    let (root, path) = (real(root), real(&path));
    let inside = path
        .strip_prefix(&root)
        .ok()?
        .to_string_lossy()
        .replace('\\', "/");
    let name = inside.rsplit('/').next().unwrap_or("");
    let code = name.ends_with(".rs") || name == "Cargo.toml" || name == "Cargo.lock";
    let playground = name.starts_with("play")
        && (inside.starts_with("examples/") || inside.contains("/examples/"));
    if !code || inside.starts_with(".pair/copies/") || git::is_agent_test(&inside) || playground {
        return None;
    }
    Some(format!("{inside} belongs to the human in this pairing session. Show the code in the chat instead. If they handed this piece to you, work in a copy: pair copy new <name>. Tests go into tests/pair_*.rs."))
}

/// Resolves links and `..`, also for files that don't exist yet.
fn real(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => drop(plain.pop()),
            Component::CurDir => {}
            part => plain.push(part),
        }
    }
    for known in plain.ancestors() {
        if let Ok(resolved) = known.canonicalize() {
            return resolved.join(plain.strip_prefix(known).unwrap_or(Path::new("")));
        }
    }
    plain
}
