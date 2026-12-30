//! A small log of facts about each session. It never contains code or messages.

use crate::project::{date, now, Project};
use crate::Result;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::Path;

const KEEP_DAYS: u64 = 30;

pub fn write(state: &Path, kind: &str, facts: Value) {
    let mut entry = json!({ "t": now(), "kind": kind });
    if let (Value::Object(entry), Value::Object(facts)) = (&mut entry, facts) {
        entry.extend(facts);
    }
    // The log is a convenience: failing to write it must never stop the work.
    if let Ok(mut file) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(state.join("log.jsonl"))
    {
        let _ = file.write_all(format!("{entry}\n").as_bytes());
    }
}

pub fn read(state: &Path) -> Vec<Value> {
    fs::read_to_string(state.join("log.jsonl"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

fn time(entry: &Value) -> u64 {
    entry["t"].as_u64().unwrap_or(0)
}

fn sessions(entries: Vec<Value>) -> Vec<Vec<Value>> {
    let mut sessions: Vec<Vec<Value>> = vec![];
    for entry in entries {
        if sessions.is_empty() || entry["kind"] == "start" || entry["kind"] == "session" {
            sessions.push(vec![]);
        }
        sessions.last_mut().unwrap().push(entry);
    }
    sessions
}

fn summary(session: &[Value]) -> Value {
    if session[0]["kind"] == "session" {
        return session[0].clone();
    }
    let mut counts: BTreeMap<&str, u64> = BTreeMap::new();
    for entry in session {
        *counts
            .entry(entry["kind"].as_str().unwrap_or("?"))
            .or_default() += 1;
    }
    counts.remove("start");
    let start = time(&session[0]);
    json!({ "t": start, "kind": "session", "minutes": (time(session.last().unwrap()) - start) / 60, "counts": counts })
}

/// Condenses sessions older than 30 days to one line each.
pub fn condense(state: &Path) -> Result<()> {
    let limit = now().saturating_sub(KEEP_DAYS * 86_400);
    let entries = read(state);
    if entries
        .iter()
        .all(|e| time(e) >= limit || e["kind"] == "session")
    {
        return Ok(());
    }
    let mut text = String::new();
    for session in sessions(entries) {
        if time(session.last().unwrap()) < limit {
            text += &format!("{}\n", summary(&session));
        } else {
            session.iter().for_each(|e| text += &format!("{e}\n"));
        }
    }
    fs::write(state.join("log.jsonl"), text).map_err(|e| e.to_string())
}

/// Lines handed off since the last commit.
pub fn handed_off(state: &Path) -> u64 {
    read(state)
        .iter()
        .rev()
        .take_while(|e| e["kind"] != "commit")
        .filter(|e| e["kind"] == "handoff")
        .filter_map(|e| e["added"].as_u64())
        .sum()
}

pub fn note(project: &Project, args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("help") => write(&project.state, "help", json!({})),
        _ => return Err("use: pair log help".into()),
    }
    Ok(())
}

pub fn stats(project: &Project) -> Result<()> {
    let sessions = sessions(read(&project.state));
    if sessions.is_empty() {
        println!("No sessions yet.");
    }
    for session in sessions.iter().rev().take(10).rev() {
        let s = summary(session);
        let count = |k: &str| s["counts"][k].as_u64().unwrap_or(0);
        println!(
            "{}  {:>4} min  edits {:>3}  runs {:>2}  commits {:>2}  you spoke {:>3}  unprompted remarks {:>2}  asked for help {:>2}  handed off {:>2}",
            date(time(&s)), s["minutes"], count("edit"), count("run"), count("commit"), count("you"), count("remark"), count("help"), count("handoff"),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_sessions_become_one_line() {
        let dir = std::env::temp_dir().join(format!("pair-log-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("log.jsonl"), "{\"t\":100,\"kind\":\"start\"}\n{\"t\":160,\"kind\":\"edit\"}\n{\"t\":700,\"kind\":\"edit\"}\n").unwrap();
        write(&dir, "start", json!({}));
        write(&dir, "edit", json!({}));
        condense(&dir).unwrap();
        condense(&dir).unwrap();
        let entries = read(&dir);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0]["minutes"], 10);
        assert_eq!(entries[0]["counts"]["edit"], 2);
        fs::remove_dir_all(dir).unwrap();
    }
}
