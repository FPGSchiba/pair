//! Snapshots of the project, stored as git trees through a private index.
//! The user's own index, branches and stash are never touched.

use crate::Result;
use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Copy, PartialEq)]
pub enum Scope {
    /// Rust sources and manifests written by the human.
    Rust,
    /// Everything git would track, except secrets.
    All,
}

pub fn git(dir: &Path, args: &[&str]) -> Result<String> {
    raw(dir, args, None, None).map(|out| String::from_utf8_lossy(&out).trim_end().to_string())
}

pub fn raw(
    dir: &Path,
    args: &[&str],
    index: Option<&Path>,
    input: Option<&[u8]>,
) -> Result<Vec<u8>> {
    let mut command = Command::new("git");
    command
        .current_dir(dir)
        .args(["-c", "core.quotepath=off", "-c", "core.safecrlf=false"])
        .args(args);
    command.stdin(if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(index) = index {
        command.env("GIT_INDEX_FILE", index);
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("git could not be started: {e}"))?;
    let writer = input.map(|bytes| {
        let (mut stdin, bytes) = (child.stdin.take().unwrap(), bytes.to_vec());
        std::thread::spawn(move || drop(stdin.write_all(&bytes)))
    });
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if let Some(writer) = writer {
        let _ = writer.join();
    }
    if out.status.success() {
        Ok(out.stdout)
    } else {
        let message = String::from_utf8_lossy(&out.stderr);
        Err(format!(
            "git {}: {}",
            args.first().unwrap_or(&""),
            message.trim()
        ))
    }
}

/// Test files written by the test agent.
pub fn is_agent_test(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.starts_with("pair_")
        && name.ends_with(".rs")
        && (path.starts_with("tests/") || path.contains("/tests/"))
}

fn wanted(path: &str, scope: Scope) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    if name.starts_with(".env")
        || [".pair/", ".claude/worktrees/", "target/"]
            .iter()
            .any(|p| path.starts_with(p))
    {
        return false;
    }
    scope == Scope::All || ((name.ends_with(".rs") || name == "Cargo.toml") && !is_agent_test(path))
}

fn split(bytes: Vec<u8>) -> impl Iterator<Item = String> {
    bytes
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf8_lossy(p).into_owned())
        .collect::<Vec<_>>()
        .into_iter()
}

/// Existing files in scope, relative to `root`.
pub fn files(root: &Path, scope: Scope) -> Result<Vec<String>> {
    let listed = raw(
        root,
        &["ls-files", "-z", "-co", "--exclude-standard"],
        None,
        None,
    )?;
    let unique: BTreeSet<String> = split(listed).filter(|p| wanted(p, scope)).collect();
    Ok(unique
        .into_iter()
        .filter(|p| root.join(p).symlink_metadata().is_ok_and(|m| !m.is_dir()))
        .collect())
}

/// Writes the current state of the files in scope and returns the tree id.
pub fn snapshot(root: &Path, scope: Scope, index: &Path) -> Result<String> {
    let mut paths: BTreeSet<String> = files(root, scope)?.into_iter().collect();
    // Files known from the last snapshot may have been deleted since.
    if index.exists() {
        paths.extend(split(raw(root, &["ls-files", "-z"], Some(index), None)?));
    }
    let mut input = Vec::new();
    for path in &paths {
        input.extend_from_slice(path.as_bytes());
        input.push(0);
    }
    raw(
        root,
        &["update-index", "-z", "--add", "--remove", "--stdin"],
        Some(index),
        Some(&input),
    )?;
    let tree = raw(root, &["write-tree"], Some(index), None)?;
    Ok(String::from_utf8_lossy(&tree).trim().to_string())
}

/// Applies the change `from -> to` onto `base` without touching any file.
/// Falls back to `now` if the change doesn't fit.
pub fn carry_over(
    root: &Path,
    base: &str,
    from: &str,
    to: &str,
    now: &str,
    index: &Path,
) -> Result<String> {
    if from == to {
        return Ok(base.to_string());
    }
    let patch = raw(
        root,
        &["diff", "--binary", "--no-ext-diff", from, to],
        None,
        None,
    )?;
    let _ = std::fs::remove_file(index);
    let moved = raw(root, &["read-tree", base], Some(index), None)
        .and_then(|_| raw(root, &["apply", "--cached", "-"], Some(index), Some(&patch)))
        .and_then(|_| raw(root, &["write-tree"], Some(index), None));
    let _ = std::fs::remove_file(index);
    Ok(moved
        .map(|t| String::from_utf8_lossy(&t).trim().to_string())
        .unwrap_or_else(|_| now.to_string()))
}

pub struct Change {
    pub files: Vec<String>,
    pub added: usize,
    pub removed: usize,
}

pub fn change(root: &Path, from: &str, to: &str) -> Result<Change> {
    let mut change = Change {
        files: vec![],
        added: 0,
        removed: 0,
    };
    for line in git(
        root,
        &[
            "diff",
            "--numstat",
            "--no-renames",
            "--no-ext-diff",
            from,
            to,
        ],
    )?
    .lines()
    {
        let mut parts = line.splitn(3, '\t');
        change.added += parts.next().and_then(|n| n.parse().ok()).unwrap_or(0);
        change.removed += parts.next().and_then(|n| n.parse().ok()).unwrap_or(0);
        change.files.extend(parts.next().map(str::to_string));
    }
    Ok(change)
}

#[derive(Clone, PartialEq, Default)]
pub struct Head {
    pub commit: String,
    pub branch: String,
}

pub fn head(root: &Path) -> Head {
    let commit = git(root, &["rev-parse", "-q", "--verify", "HEAD"]).unwrap_or_default();
    let branch = git(root, &["symbolic-ref", "-q", "--short", "HEAD"])
        .unwrap_or_else(|_| "(detached)".into());
    Head { commit, branch }
}

pub fn top_level(dir: &Path) -> Result<PathBuf> {
    git(dir, &["rev-parse", "--show-toplevel"])
        .map(PathBuf::from)
        .map_err(|_| {
            format!(
                "not a git repository: {}. Run 'git init' first",
                dir.display()
            )
        })
}
