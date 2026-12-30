//! The watcher: one short line per event, on standard output.

use crate::git::{self, Head, Scope};
use crate::project::{fingerprint, now, Mark, Project};
use crate::session::describe;
use crate::{check, log, Result};
use serde_json::json;
use std::io::Write;
use std::thread::sleep;
use std::time::{Duration, Instant, UNIX_EPOCH};

/// Attempts with the same first error before you count as stuck.
const STUCK_AFTER: usize = 3;
/// Claude Code ends a monitor after 30 minutes, so nobody listens for longer than that.
const LIFETIME: Duration = Duration::from_secs(31 * 60);

pub fn watch(project: &Project) -> Result<()> {
    project.manifest()?;
    // The newest watcher wins: an older one sees the changed ticket and leaves.
    let ticket = format!("{}-{}", std::process::id(), now());
    project.set("watcher", &ticket)?;
    let (started, family) = (Instant::now(), ancestors());
    let mut looked = Instant::now();
    let pause = Duration::from_secs(project.config.seconds("pause"));

    let mut head = git::head(&project.root);
    let mut last_run = project.get("run-id");
    let mut stat = 0;
    let mut quiet_since = Some(Instant::now());
    let mut attempts = Attempts::default();

    say(&format!(
        "WATCHING {} Rust files in {}",
        git::files(&project.root, Scope::Rust)?.len(),
        project.root.display()
    ));
    loop {
        sleep(Duration::from_secs(1));
        if project.get("watcher").as_deref() != Some(&ticket) || started.elapsed() > LIFETIME {
            return Ok(());
        }
        if looked.elapsed() >= Duration::from_secs(5) {
            looked = Instant::now();
            if ancestors() != family {
                return Ok(());
            }
        }
        let current = git::head(&project.root);
        if current != head {
            if head_moved(project, &head, &current)? {
                quiet_since = None;
                stat = files_stat(project)?;
            }
            head = current;
        }
        let run = project.get("run-id");
        if run != last_run {
            last_run = run;
            if let Some(line) = project
                .get("run")
                .and_then(|r| r.lines().next().map(str::to_string))
            {
                if project.get("run-by").as_deref() != Some("partner") {
                    say(&format!("RUN {line}. See it with: pair output"));
                }
            }
        }
        let now = files_stat(project)?;
        if now != stat {
            stat = now;
            quiet_since = Some(Instant::now());
        }
        if quiet_since.is_some_and(|t| t.elapsed() >= pause) {
            quiet_since = None;
            report_edit(project, &mut attempts)?;
        }
    }
}

fn report_edit(project: &Project, attempts: &mut Attempts) -> Result<()> {
    let tree = project.snapshot("seen")?;
    let Some(seen) = project.mark(Mark::Seen) else {
        return project.set_mark(Mark::Seen, &tree);
    };
    if seen == tree {
        return Ok(());
    }
    project.set_mark(Mark::Seen, &tree)?;
    let change = git::change(&project.root, &seen, &tree)?;
    let result = check::check(project, &tree)?;
    log::write(
        &project.state,
        "edit",
        json!({ "files": change.files.iter().take(10).collect::<Vec<_>>(), "added": change.added, "removed": change.removed, "check": result.ok, "error": result.first_error.as_deref().and_then(|e| e.split(':').next()), "tree": &tree[..12] }),
    );
    let verdict = match (
        &result.first_error,
        attempts.next(result.first_error.as_deref()),
    ) {
        (Some(error), true) => format!("failed. STUCK: same error {STUCK_AFTER} times: {error}"),
        (Some(error), false) => format!("failed: {error}"),
        _ if result.ok => "ok".into(),
        _ => "failed".into(),
    };
    say(&format!("EDIT {}, check {verdict}", describe(&change)));
    Ok(())
}

#[derive(Default)]
struct Attempts {
    error: Option<String>,
    count: usize,
}

impl Attempts {
    /// True exactly once: when the same error has survived enough edits.
    fn next(&mut self, error: Option<&str>) -> bool {
        if self.error.as_deref() != error {
            self.error = error.map(str::to_string);
            self.count = 0;
        }
        self.count += 1;
        error.is_some() && self.count == STUCK_AFTER
    }
}

/// Reports a commit or branch switch. Returns true if the starting point was reset.
fn head_moved(project: &Project, old: &Head, new: &Head) -> Result<bool> {
    let root = &project.root;
    if old.commit == new.commit {
        say(&format!("BRANCH now on {}", new.branch));
        return Ok(false);
    }
    let action = git::git(root, &["reflog", "-1", "--format=%gs"]).unwrap_or_default();
    if old.branch == new.branch && action.starts_with("commit") {
        let (added, public) = committed(project, &new.commit)?;
        let handed = log::handed_off(&project.state);
        log::write(
            &project.state,
            "commit",
            json!({ "added": added, "handed_off": handed }),
        );
        let mut line = format!(
            "COMMIT {} \"{}\": you wrote {} lines",
            &new.commit[..7],
            git::git(root, &["log", "-1", "--format=%s"])?,
            added.saturating_sub(handed)
        );
        if handed > 0 {
            line += &format!(", handed off {handed}");
        }
        if !public.is_empty() {
            line += &format!(". New public: {}", public.join(", "));
        }
        say(&line);
        return Ok(false);
    }
    let tree = project.snapshot("seen")?;
    project.set_mark(Mark::Seen, &tree)?;
    project.set_mark(Mark::Read, &tree)?;
    log::write(&project.state, "branch", json!({}));
    say(&format!(
        "BRANCH now on {} at {} ({}). Starting point reset",
        new.branch,
        &new.commit[..7.min(new.commit.len())],
        action.split(':').next().unwrap_or("")
    ));
    Ok(true)
}

/// Lines added by the commit, and the names of public items that are new in it.
fn committed(project: &Project, commit: &str) -> Result<(u64, Vec<String>)> {
    let text = git::git(
        &project.root,
        &[
            "show",
            "--format=",
            "--unified=0",
            "--no-ext-diff",
            "--no-color",
            commit,
            "--",
            "*.rs",
        ],
    )?;
    let (mut added, mut names, mut gone, mut skip) = (0, vec![], vec![], false);
    for line in text.lines() {
        if let Some(path) = line.strip_prefix("+++ ") {
            let path = path.trim_start_matches("b/");
            skip = git::is_agent_test(path) || path.contains("examples/play");
        } else if skip || line.starts_with("--- ") {
        } else if let Some(code) = line.strip_prefix('+') {
            added += u64::from(!code.trim().is_empty());
            names.extend(public_name(code));
        } else if let Some(code) = line.strip_prefix('-') {
            gone.extend(public_name(code));
        }
    }
    names.retain(|n| !gone.contains(n));
    names.truncate(6);
    Ok((added, names))
}

fn public_name(code: &str) -> Option<String> {
    let rest = code.trim().strip_prefix("pub ")?;
    let mut words = rest.split_whitespace().peekable();
    let mut kind = words.next()?;
    // `const` may be an item of its own or belong to a function.
    while matches!(kind, "async" | "unsafe" | "extern")
        || kind.starts_with('"')
        || (kind == "const"
            && matches!(words.peek(), Some(&("fn" | "unsafe" | "async" | "extern"))))
    {
        kind = words.next()?;
    }
    if !matches!(
        kind,
        "fn" | "struct" | "enum" | "trait" | "type" | "const" | "static" | "mod"
    ) {
        return None;
    }
    let name: String = words
        .next()?
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    (!name.is_empty()).then(|| format!("{kind} {name}"))
}

/// Cheap test for "something may have changed": names, sizes and times only.
fn files_stat(project: &Project) -> Result<u64> {
    let mut text = String::new();
    for file in git::files(&project.root, Scope::Rust)? {
        if let Ok(meta) = project.root.join(&file).metadata() {
            let time = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            text += &format!("{file}\0{}\0{time}\n", meta.len());
        }
    }
    Ok(fingerprint(text.as_bytes()))
}

/// Prints and flushes. Nobody listening any more means the session is over.
fn say(line: &str) {
    let mut out = std::io::stdout();
    if writeln!(out, "{line}").and_then(|_| out.flush()).is_err() {
        std::process::exit(0);
    }
}

/// The processes above this one. Between the watcher and Claude Code there may be
/// shells that outlive the session, so the direct parent alone proves nothing.
#[cfg(unix)]
fn ancestors() -> Vec<u32> {
    let mut chain = vec![std::os::unix::process::parent_id()];
    while chain.len() < 4 && *chain.last().unwrap() > 1 {
        let id = chain.last().unwrap().to_string();
        let Ok(out) = std::process::Command::new("ps")
            .args(["-o", "ppid=", "-p", &id])
            .output()
        else {
            break;
        };
        match String::from_utf8_lossy(&out.stdout).trim().parse() {
            Ok(parent) => chain.push(parent),
            Err(_) => break,
        }
    }
    chain
}

#[cfg(not(unix))]
fn ancestors() -> Vec<u32> {
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stuck_is_reported_once() {
        let mut attempts = Attempts::default();
        let seen: Vec<bool> = [
            Some("a"),
            Some("a"),
            Some("b"),
            Some("b"),
            Some("b"),
            Some("b"),
            None,
            None,
            None,
        ]
        .map(|e| attempts.next(e))
        .into();
        assert_eq!(
            seen,
            [false, false, false, false, true, false, false, false, false]
        );
    }

    #[test]
    fn public_names() {
        assert_eq!(
            public_name("    pub fn pop(&self) {").as_deref(),
            Some("fn pop")
        );
        assert_eq!(public_name("pub async fn go() {").as_deref(), Some("fn go"));
        assert_eq!(
            public_name("pub const fn new() {").as_deref(),
            Some("fn new")
        );
        assert_eq!(
            public_name("pub const MAX: u8 = 1;").as_deref(),
            Some("const MAX")
        );
        assert_eq!(
            public_name("pub struct Queue<T> {").as_deref(),
            Some("struct Queue")
        );
        assert_eq!(public_name("pub(crate) fn x() {"), None);
        assert_eq!(public_name("pub priority: u8,"), None);
    }
}
