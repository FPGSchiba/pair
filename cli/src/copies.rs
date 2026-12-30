//! Separate copies of the project for an agent to work in. The human's files stay
//! untouched until the result is taken over.

use crate::git::{self, Scope};
use crate::project::Project;
use crate::session::describe;
use crate::{log, Result};
use serde_json::json;
use std::fs;
use std::path::PathBuf;

const IDENTITY: [&str; 4] = ["-c", "user.name=pair", "-c", "user.email=pair@localhost"];

pub fn command(project: &Project, args: &[String]) -> Result<()> {
    let name = args.get(1).map(String::as_str);
    match (args.first().map(String::as_str), name) {
        (Some("list"), _) => names(project).iter().for_each(|n| println!("{n}")),
        (Some("new"), Some(name)) => {
            return new(project, name, args.iter().any(|a| a == "--branch"))
        }
        (Some("diff"), Some(name)) => {
            let (base, tree) = trees(project, name)?;
            println!(
                "{}",
                git::git(
                    &project.root,
                    &["diff", "--no-ext-diff", "--no-color", &base, &tree]
                )?
            );
        }
        (Some("take"), Some(name)) => return take(project, name),
        (Some("drop"), Some(name)) => {
            path(project, name)?;
            remove(project, name)?;
            println!("Copy {name} removed.");
        }
        _ => return Err("use: pair copy new|diff|take|drop <name>, or pair copy list".into()),
    }
    Ok(())
}

pub fn names(project: &Project) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(project.state.join("copies"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    names.sort();
    names
}

fn valid(name: &str) -> Result<()> {
    let fine = !name.is_empty()
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    fine.then_some(())
        .ok_or("a copy's name may only contain letters, digits, - and _".into())
}

pub fn path(project: &Project, name: &str) -> Result<PathBuf> {
    valid(name)?;
    let path = project.state.join("copies").join(name);
    path.exists()
        .then_some(path)
        .ok_or(format!("there is no copy '{name}'"))
}

fn new(project: &Project, name: &str, branch: bool) -> Result<()> {
    valid(name)?;
    let path = project.state.join("copies").join(name);
    if path.exists() {
        return Err(format!("copy '{name}' already exists"));
    }
    let root = &project.root;
    let tree = git::snapshot(root, Scope::All, &project.state.join("index-copy"))?;
    let head = git::head(root).commit;
    let mut make = IDENTITY.to_vec();
    make.extend(["commit-tree", &tree, "-m", "pair: starting point"]);
    if !head.is_empty() {
        make.extend(["-p", &head]);
    }
    let commit = git::git(root, &make)?;
    let (target, branch_name) = (path.to_string_lossy().into_owned(), format!("pair/{name}"));
    let mut add = vec!["worktree", "add", "-q"];
    if branch {
        add.extend(["-b", &branch_name]);
    } else {
        add.push("--detach");
    }
    add.extend([target.as_str(), &commit]);
    git::git(root, &add)?;
    project.set(&format!("copy-{name}"), &tree)?;
    println!("Copy ready, including your uncommitted work: {target}");
    if branch {
        println!("Branch: {branch_name}");
    }
    Ok(())
}

/// The copy's starting point and its current state.
fn trees(project: &Project, name: &str) -> Result<(String, String)> {
    let path = path(project, name)?;
    let base = project
        .get(&format!("copy-{name}"))
        .ok_or("the copy's starting point is missing")?;
    Ok((
        base,
        git::snapshot(
            &path,
            Scope::All,
            &project.state.join(format!("index-of-{name}")),
        )?,
    ))
}

fn take(project: &Project, name: &str) -> Result<()> {
    let (base, tree) = trees(project, name)?;
    // Examples that only demonstrate the piece stay behind.
    let patch = git::raw(
        &project.root,
        &[
            "diff",
            "--binary",
            "--no-ext-diff",
            &base,
            &tree,
            "--",
            ".",
            ":(exclude,glob)**/examples/play_*.rs",
        ],
        None,
        None,
    )?;
    if patch.is_empty() {
        return Err(format!("copy '{name}' contains no changes to take"));
    }
    let apply = || {
        git::raw(
            &project.root,
            &["apply", "--whitespace=nowarn", "-"],
            None,
            Some(&patch),
        )
    };
    let (_, change) = project.as_agent(apply).map_err(|e| {
        format!("your code changed in the same place, so nothing was taken over. {e}")
    })?;
    log::write(
        &project.state,
        "handoff",
        json!({ "added": change.added, "removed": change.removed }),
    );
    println!("Taken over: {}", describe(&change));
    remove(project, name)
}

fn remove(project: &Project, name: &str) -> Result<()> {
    let path = project
        .state
        .join("copies")
        .join(name)
        .to_string_lossy()
        .into_owned();
    git::git(&project.root, &["worktree", "remove", "--force", &path])?;
    let _ = git::git(&project.root, &["branch", "-D", &format!("pair/{name}")]);
    for file in [format!("copy-{name}"), format!("index-of-{name}")] {
        let _ = fs::remove_file(project.state.join(file));
    }
    Ok(())
}
