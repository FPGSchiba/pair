//! The playground, tests and lint.

use crate::check::{cargo, started};
use crate::project::{manifest_in, now, Project};
use crate::{copies, log, Result};
use serde_json::json;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::{Duration, Instant};

const KEEP_LINES: usize = 200;
/// The partner can't press Ctrl-C, so its runs end by themselves.
const PARTNER_LIMIT: u64 = 30;

pub fn play(project: &Project, package: Option<&String>) -> Result<()> {
    let manifest = project.manifest()?;
    let info = started(
        cargo(project, &manifest)
            .args(["metadata", "--no-deps", "--format-version", "1"])
            .output(),
    )?;
    let info: serde_json::Value = serde_json::from_slice(&info.stdout)
        .map_err(|_| "cargo metadata failed. Is Cargo.toml valid?".to_string())?;
    let packages: Vec<_> = info["packages"].as_array().into_iter().flatten().collect();
    let names = packages
        .iter()
        .filter_map(|p| p["name"].as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let chosen = match package {
        Some(name) => packages
            .iter()
            .find(|p| p["name"] == name.as_str())
            .ok_or(format!("no package '{name}'. There is: {names}"))?,
        None if packages.len() == 1 => &packages[0],
        None => {
            return Err(format!(
                "this is a workspace, so name the package: pair play <package>. There is: {names}"
            ))
        }
    };
    let name = chosen["name"].as_str().unwrap_or_default();
    let library = chosen["targets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|t| {
            t["kind"].as_array().is_some_and(|k| {
                k.iter()
                    .any(|k| k.as_str().is_some_and(|k| k.ends_with("lib")))
            })
        });
    let Some(library) = library else {
        return Err(format!("'{name}' has no lib.rs, so a playground can't use its code. Move the logic into src/lib.rs, or use 'pair run --main'"));
    };
    let file = PathBuf::from(chosen["manifest_path"].as_str().unwrap_or_default())
        .with_file_name("examples")
        .join("play.rs");
    project.set("play", name)?;
    if file.exists() {
        println!("Playground: {} (already there)", file.display());
        return Ok(());
    }
    let import = library["name"].as_str().unwrap_or(name).replace('-', "_");
    fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(&file, format!("//! Playground: try things out here, then run `pair run`.\n\n#[allow(unused_imports)]\nuse {import}::*;\n\nfn main() {{\n    println!(\"playground\");\n}}\n")).map_err(|e| e.to_string())?;
    println!("Playground: {}", file.display());
    Ok(())
}

#[derive(Default)]
struct Options {
    main: bool,
    partner: bool,
    example: Option<String>,
    package: Option<String>,
    copy: Option<String>,
    args: Vec<String>,
}

fn options(args: &[String]) -> Result<Options> {
    let mut o = Options::default();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut value = || args.next().cloned().ok_or(format!("{arg} needs a name"));
        match arg.as_str() {
            "--main" => o.main = true,
            "--partner" => o.partner = true,
            "--example" => o.example = Some(value()?),
            "--package" => o.package = Some(value()?),
            "--copy" => o.copy = Some(value()?),
            "--" => {
                o.args = args.cloned().collect();
                break;
            }
            other => return Err(format!("unknown option '{other}'")),
        }
    }
    Ok(o)
}

pub fn run(project: &Project, args: &[String]) -> Result<()> {
    let mut o = options(args)?;
    let root = match &o.copy {
        Some(name) => copies::path(project, name)?,
        None => project.root.clone(),
    };
    let manifest = manifest_in(&root)?;
    if !o.main && o.package.is_none() {
        o.package = project.get("play");
    }
    let what = if o.main {
        "program".to_string()
    } else {
        o.example.clone().unwrap_or("play".into())
    };
    let mut target: Vec<String> = vec![];
    if let Some(package) = &o.package {
        target.extend(["-p".into(), package.clone()]);
    }
    if !o.main {
        target.extend(["--example".into(), what.clone()]);
    }

    // Build first, so that a slow build doesn't look like a hanging program.
    let build = started(
        cargo(project, &manifest)
            .args(["build", "-q", "--message-format", "short"])
            .args(&target)
            .output(),
    )?;
    if !build.status.success() {
        let text = String::from_utf8_lossy(&build.stderr);
        println!("{text}");
        if !o.main && text.contains("no example target") {
            println!("There is no playground yet. Create it with 'pair play', or run the program with 'pair run --main'.");
        }
        return finish(project, &o, &what, "does not compile", &text);
    }

    let mut command = cargo(project, &manifest);
    command
        .args(["run", "-q"])
        .args(&target)
        .arg("--")
        .args(&o.args);
    if !o.partner {
        command.stdin(Stdio::inherit());
    }
    let idle = Duration::from_secs(project.config.seconds("idle"));
    let limit = o.partner.then(|| Duration::from_secs(PARTNER_LIMIT));
    let (status, text) = follow(&mut command, limit, true, |quiet, text| {
        if quiet >= idle {
            println!(
                "[pair] nothing has happened for {} seconds, still running",
                idle.as_secs()
            );
            let _ = finish(
                project,
                &o,
                &what,
                &format!("still running, no output for {} seconds", idle.as_secs()),
                text,
            );
            return true;
        }
        false
    })?;
    println!("[pair] {what}: {status}");
    finish(project, &o, &what, &status, &text)
}

fn finish(project: &Project, o: &Options, what: &str, status: &str, text: &str) -> Result<()> {
    project.set("run", &format!("{what}: {status}\n{text}"))?;
    project.set("run-by", if o.partner { "partner" } else { "you" })?;
    project.set(
        "run-id",
        &format!("{}-{}-{status}", std::process::id(), now()),
    )?;
    log::write(
        &project.state,
        "run",
        json!({ "what": what, "result": status }),
    );
    Ok(())
}

pub fn output(project: &Project) -> Result<()> {
    println!(
        "{}",
        project
            .get("run")
            .unwrap_or("Nothing has been run yet.".into())
    );
    Ok(())
}

/// Runs a command, keeping the end of its output. `on_quiet` is asked while nothing
/// is printed; once it returns true it isn't asked again until there is new output.
fn follow(
    command: &mut Command,
    limit: Option<Duration>,
    echo: bool,
    mut on_quiet: impl FnMut(Duration, &str) -> bool,
) -> Result<(String, String)> {
    own_group(command, limit.is_some());
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let (send, lines) = channel();
    let streams: [Box<dyn Read + Send>; 2] = [
        Box::new(child.stdout.take().unwrap()),
        Box::new(child.stderr.take().unwrap()),
    ];
    for stream in streams {
        let send = send.clone();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stream);
            let mut line = vec![];
            while reader.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
                if send
                    .send(String::from_utf8_lossy(&line).trim_end().to_string())
                    .is_err()
                {
                    break;
                }
                line.clear();
            }
        });
    }
    drop(send);
    let (start, mut last, mut told) = (Instant::now(), Instant::now(), false);
    let mut kept = std::collections::VecDeque::new();
    let text = |kept: &std::collections::VecDeque<String>| {
        kept.iter().cloned().collect::<Vec<_>>().join("\n")
    };
    loop {
        match lines.recv_timeout(Duration::from_millis(200)) {
            Ok(line) => {
                if echo {
                    println!("{line}");
                }
                kept.push_back(line);
                if kept.len() > KEEP_LINES {
                    kept.pop_front();
                }
                (last, told) = (Instant::now(), false);
            }
            Err(RecvTimeoutError::Timeout) => told = told || on_quiet(last.elapsed(), &text(&kept)),
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if let Some(limit) = limit.filter(|l| start.elapsed() >= *l) {
            kill(&mut child);
            return Ok((
                format!(
                    "stopped after {} seconds, it had not finished",
                    limit.as_secs()
                ),
                text(&kept),
            ));
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    Ok((
        status
            .code()
            .map_or("ended by a signal".into(), |c| format!("exit {c}")),
        text(&kept),
    ))
}

#[cfg(unix)]
fn own_group(command: &mut Command, wanted: bool) {
    if wanted {
        std::os::unix::process::CommandExt::process_group(command, 0);
    }
}

#[cfg(not(unix))]
fn own_group(_: &mut Command, _: bool) {}

/// Ends the program together with everything it started.
fn kill(child: &mut Child) {
    let id = child.id();
    let mut command = if cfg!(windows) {
        Command::new("taskkill")
    } else {
        Command::new("kill")
    };
    if cfg!(windows) {
        command.args(["/T", "/F", "/PID", &id.to_string()]);
    } else {
        command.args(["-9", "--", &format!("-{id}")]);
    }
    let _ = command.stdout(Stdio::null()).stderr(Stdio::null()).status();
    let _ = child.kill();
    let _ = child.wait();
}

pub fn test(project: &Project, args: &[String]) -> Result<()> {
    let manifest = project.manifest()?;
    let build = started(
        cargo(project, &manifest)
            .args([
                "test",
                "-q",
                "--workspace",
                "--no-run",
                "--message-format",
                "short",
            ])
            .output(),
    )?;
    if !build.status.success() {
        println!(
            "TESTS do not compile\n{}",
            String::from_utf8_lossy(&build.stderr).trim_end()
        );
        log::write(
            &project.state,
            "test",
            json!({ "result": "does not compile" }),
        );
        return Ok(());
    }
    let limit = Duration::from_secs(project.config.seconds("test_limit"));
    let mut command = cargo(project, &manifest);
    command
        .args(["test", "--workspace", "--no-fail-fast"])
        .args(args);
    let (status, text) = follow(&mut command, Some(limit), false, |_, _| true)?;
    log::write(&project.state, "test", json!({ "result": status }));
    if status == "exit 0" {
        let passed: usize = text
            .lines()
            .filter_map(|l| {
                l.strip_prefix("test result: ok. ")?
                    .split(' ')
                    .next()?
                    .parse::<usize>()
                    .ok()
            })
            .sum();
        println!("TESTS ok, {passed} passed");
        return Ok(());
    }
    println!(
        "TESTS {}",
        if status.starts_with("stopped") {
            &status
        } else {
            "failed"
        }
    );
    let finished: Vec<&str> = text
        .lines()
        .filter(|l| l.starts_with("test ") && l.ends_with("... ok"))
        .collect();
    println!("{} passed. The rest:", finished.len());
    for line in text
        .lines()
        .filter(|l| !l.ends_with("... ok") && !l.trim().is_empty())
    {
        println!("{line}");
    }
    Ok(())
}

pub fn lint(project: &Project, check_only: bool) -> Result<()> {
    let manifest = project.manifest()?;
    if check_only {
        let out = started(
            cargo(project, &manifest)
                .args(["fmt", "--all", "--check"])
                .output(),
        )?;
        println!(
            "FORMAT {}",
            if out.status.success() {
                "nothing to do"
            } else {
                "would change something, 'pair lint' does it"
            }
        );
        return clippy(project);
    }
    let (formatted, change) =
        project.as_agent(|| started(cargo(project, &manifest).args(["fmt", "--all"]).output()))?;
    match (formatted.status.success(), change.files.is_empty()) {
        (false, _) => println!(
            "FORMAT not possible: {}",
            String::from_utf8_lossy(&formatted.stderr)
                .lines()
                .next()
                .unwrap_or("")
        ),
        (true, true) => println!("FORMAT nothing to do"),
        (true, false) => println!("FORMAT changed {}", change.files.join(", ")),
    }
    clippy(project)
}

fn clippy(project: &Project) -> Result<()> {
    let manifest = project.manifest()?;
    let out = started(
        cargo(project, &manifest)
            .args(["clippy", "-q", "--workspace", "--message-format", "short"])
            .output(),
    )?;
    let text = String::from_utf8_lossy(&out.stderr);
    println!(
        "CLIPPY {}",
        if text.trim().is_empty() {
            "nothing to report".into()
        } else {
            text.lines().take(30).collect::<Vec<_>>().join("\n")
        }
    );
    Ok(())
}
