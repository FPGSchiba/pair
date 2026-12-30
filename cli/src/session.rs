//! Starting and stopping a session, and what the partner reads.

use crate::project::{date, Mark, Project};
use crate::{check, copies, git, log, Result};
use serde_json::json;
use std::fs;

const LONG_DIFF: usize = 400;

pub fn start(project: &Project, session: Option<&str>) -> Result<()> {
    project.manifest()?;
    log::condense(&project.state)?;
    let last = log::read(&project.state)
        .last()
        .and_then(|e| e["t"].as_u64());
    project.set("session", session.unwrap_or("any"))?;
    let tree = project.snapshot("read")?;
    if project.mark(Mark::Seen).is_none() {
        project.set_mark(Mark::Seen, &tree)?;
    }
    println!(
        "PROJECT {} on branch {}",
        project.root.display(),
        git::head(&project.root).branch
    );
    println!("SETTINGS {}", project.config.choices());
    match project.page() {
        Some(page) => println!(
            "PAGE {}",
            page.strip_prefix(&project.root).unwrap_or(&page).display()
        ),
        None => println!("PAGE none"),
    }
    match (last, project.mark(Mark::Read)) {
        (Some(last), Some(read)) => {
            let change = git::change(&project.root, &read, &tree)?;
            println!(
                "LAST SESSION {}. Since the last read: {}",
                date(last),
                describe(&change)
            );
        }
        _ => {
            println!("LAST SESSION none, this is the first");
            project.set_mark(Mark::Read, &tree)?;
        }
    }
    for name in copies::names(project) {
        println!("COPY {name} is still open");
    }
    log::write(&project.state, "start", json!({}));
    Ok(())
}

pub fn stop(project: &Project) -> Result<()> {
    let _ = fs::remove_file(project.state.join("session"));
    project.set("watcher", "none")?;
    println!("Session ended. The watcher stops within a second or two.");
    Ok(())
}

pub fn describe(change: &git::Change) -> String {
    match change.files.as_slice() {
        [] => "no changes".into(),
        files if files.len() <= 3 => format!(
            "{} (+{} -{})",
            files.join(", "),
            change.added,
            change.removed
        ),
        files => format!(
            "{} and {} more files (+{} -{})",
            files[..2].join(", "),
            files.len() - 2,
            change.added,
            change.removed
        ),
    }
}

pub fn diff(project: &Project, full: bool) -> Result<()> {
    let tree = project.snapshot("read")?;
    let mut base = project.mark(Mark::Read).unwrap_or_else(|| tree.clone());
    if full {
        // --full follows a summary, so it goes back to where the summary started.
        base = project.get("summarised").unwrap_or(base);
    }
    project.set("summarised", "")?;
    let text = git::git(
        &project.root,
        &["diff", "--no-ext-diff", "--no-color", &base, &tree],
    )?;
    if text.is_empty() {
        println!("No changes since the last read.");
    } else if !full && text.lines().count() > LONG_DIFF {
        println!("Large change, summary only. Run 'pair diff --full' now if you need all of it.\n");
        println!(
            "{}",
            git::git(
                &project.root,
                &["diff", "--stat", "--no-ext-diff", &base, &tree]
            )?
        );
        project.set("summarised", &base)?;
    } else {
        println!("{text}");
    }
    let result = check::check(project, &tree)?;
    println!("\ncargo check: {}", if result.ok { "ok" } else { "failed" });
    if !result.text.is_empty() {
        println!(
            "{}",
            result.text.lines().take(40).collect::<Vec<_>>().join("\n")
        );
    }
    project.set_mark(Mark::Read, &tree)
}
