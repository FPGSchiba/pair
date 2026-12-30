//! Running cargo in a build folder of its own, so the IDE's builds aren't blocked.

use crate::project::Project;
use crate::Result;
use std::path::Path;
use std::process::{Command, Stdio};

pub struct Check {
    pub ok: bool,
    /// First error without its position, to recognise it again after an edit.
    pub first_error: Option<String>,
    pub text: String,
}

pub fn cargo(project: &Project, manifest: &Path) -> Command {
    let mut command = Command::new("cargo");
    command.current_dir(manifest.parent().unwrap_or(&project.root));
    command
        .env("CARGO_TARGET_DIR", project.state.join("target"))
        .env("CARGO_TERM_COLOR", "never");
    command.stdin(Stdio::null());
    command
}

pub fn started(result: std::io::Result<std::process::Output>) -> Result<std::process::Output> {
    result.map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "cargo was not found on the PATH".into(),
        _ => format!("cargo could not be started: {e}"),
    })
}

/// Checks the code behind `tree`, reusing the last result if nothing changed.
pub fn check(project: &Project, tree: &str) -> Result<Check> {
    if let Some(saved) = project.get("check") {
        let mut lines = saved.splitn(3, '\n');
        if lines.next() == Some(tree) {
            let ok = lines.next() == Some("ok");
            return Ok(parse(ok, lines.next().unwrap_or("").to_string()));
        }
    }
    let manifest = project.manifest()?;
    let out = started(
        cargo(project, &manifest)
            .args(["check", "-q", "--workspace", "--message-format", "short"])
            .output(),
    )?;
    let text = String::from_utf8_lossy(&out.stderr).trim_end().to_string();
    project.set(
        "check",
        &format!(
            "{tree}\n{}\n{text}",
            if out.status.success() { "ok" } else { "failed" }
        ),
    )?;
    Ok(parse(out.status.success(), text))
}

fn parse(ok: bool, text: String) -> Check {
    let first_error = if ok {
        None
    } else {
        text.lines().find_map(error_in)
    };
    Check {
        ok,
        first_error,
        text,
    }
}

/// `src/lib.rs:3:5: error[E0502]: message` -> `E0502: message`
fn error_in(line: &str) -> Option<String> {
    let at = line
        .find(": error")
        .map(|i| i + 2)
        .or_else(|| line.starts_with("error").then_some(0))?;
    let rest = line[at + "error".len()..]
        .trim_start_matches('[')
        .replacen("]:", ":", 1);
    Some(rest.trim_start_matches(':').trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_is_recognised_without_its_position() {
        let a = error_in("src/lib.rs:3:5: error[E0502]: cannot borrow `x`");
        assert_eq!(a.as_deref(), Some("E0502: cannot borrow `x`"));
        assert_eq!(
            a,
            error_in("src/lib.rs:9:1: error[E0502]: cannot borrow `x`")
        );
        assert_eq!(
            error_in("a.rs:1:1: error: expected `;`").as_deref(),
            Some("expected `;`")
        );
        assert_eq!(error_in("a.rs:1:1: warning: unused"), None);
    }
}
