//! Where a project keeps its pairing state: `.pair/`, which ignores itself in git.

use crate::git::{self, Scope};
use crate::Result;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Project {
    pub root: PathBuf,
    pub state: PathBuf,
    pub config: Config,
}

/// `seen`: last state the watcher reported. `read`: last state the partner read.
#[derive(Clone, Copy)]
pub enum Mark {
    Seen,
    Read,
}

impl Mark {
    fn name(self) -> &'static str {
        match self {
            Mark::Seen => "seen",
            Mark::Read => "read",
        }
    }
}

impl Project {
    pub fn open() -> Result<Self> {
        let here = std::env::current_dir().map_err(|e| e.to_string())?;
        Self::at(git::top_level(&here)?)
    }

    pub fn at(root: PathBuf) -> Result<Self> {
        let state = root.join(".pair");
        fs::create_dir_all(&state)
            .map_err(|e| format!("cannot create {}: {e}", state.display()))?;
        if !state.join(".gitignore").exists() {
            fs::write(state.join(".gitignore"), "*\n").map_err(|e| e.to_string())?;
        }
        let config = Config::load(&root);
        Ok(Self {
            root,
            state,
            config,
        })
    }

    pub fn snapshot(&self, who: &str) -> Result<String> {
        git::snapshot(
            &self.root,
            Scope::Rust,
            &self.state.join(format!("index-{who}")),
        )
    }

    pub fn mark(&self, mark: Mark) -> Option<String> {
        let tree = self.get(mark.name())?;
        git::git(&self.root, &["cat-file", "-e", &format!("{tree}^{{tree}}")]).ok()?;
        Some(tree)
    }

    pub fn set_mark(&self, mark: Mark, tree: &str) -> Result<()> {
        // The ref keeps git's cleanup from deleting the snapshot during a long break.
        let id = fingerprint(self.root.to_string_lossy().as_bytes());
        git::git(
            &self.root,
            &[
                "update-ref",
                &format!("refs/pair/{id:016x}/{}", mark.name()),
                tree,
            ],
        )?;
        self.set(mark.name(), tree)
    }

    /// Runs an agent's change to the code without it later looking like the human's edit.
    pub fn as_agent<T>(&self, action: impl FnOnce() -> Result<T>) -> Result<(T, git::Change)> {
        let before = self.snapshot("agent")?;
        let marks = [Mark::Seen, Mark::Read].map(|m| (m, self.mark(m)));
        let result = action();
        let after = self.snapshot("agent")?;
        for (mark, base) in marks {
            if let Some(base) = base {
                let moved = git::carry_over(
                    &self.root,
                    &base,
                    &before,
                    &after,
                    &after,
                    &self.state.join("index-carry"),
                )?;
                self.set_mark(mark, &moved)?;
            }
        }
        Ok((result?, git::change(&self.root, &before, &after)?))
    }

    pub fn get(&self, key: &str) -> Option<String> {
        fs::read_to_string(self.state.join(key))
            .ok()
            .map(|s| s.trim_end().to_string())
            .filter(|s| !s.is_empty())
    }

    pub fn set(&self, key: &str, value: &str) -> Result<()> {
        // Write and rename, so a reader never sees half a file.
        let temporary = self.state.join(format!("{key}.{}.tmp", std::process::id()));
        fs::write(&temporary, value)
            .and_then(|_| fs::rename(&temporary, self.state.join(key)))
            .map_err(|e| format!("cannot write .pair/{key}: {e}"))
    }

    pub fn manifest(&self) -> Result<PathBuf> {
        manifest_in(&self.root)
    }

    /// The newest page in docs/pair.
    pub fn page(&self) -> Option<PathBuf> {
        let mut pages: Vec<_> = fs::read_dir(self.root.join("docs/pair"))
            .ok()?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "md"))
            .collect();
        pages.sort();
        pages.pop()
    }
}

/// The Cargo.toml to work with: at the top, or else the one closest to it.
pub fn manifest_in(root: &Path) -> Result<PathBuf> {
    let top = root.join("Cargo.toml");
    if top.exists() {
        return Ok(top);
    }
    let mut all: Vec<String> = git::files(root, Scope::All)?
        .into_iter()
        .filter(|p| p.ends_with("/Cargo.toml"))
        .collect();
    all.sort_by_key(|p| (p.matches('/').count(), p.clone()));
    all.first()
        .map(|p| root.join(p))
        .ok_or_else(|| "no Cargo.toml found in this repository".into())
}

pub struct Config {
    values: BTreeMap<String, String>,
}

const DEFAULTS: &[(&str, &str)] = &[
    ("tests", "auto"),
    ("lint", "auto"),
    ("commits", "auto"),
    ("talk", "normal"),
    ("pause", "3"),
    ("idle", "10"),
    ("test_limit", "120"),
];

impl Config {
    fn load(root: &Path) -> Self {
        let mut values: BTreeMap<String, String> = DEFAULTS
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        for file in [home().join("config.yml"), root.join("docs/pair/config.yml")] {
            for line in fs::read_to_string(file).unwrap_or_default().lines() {
                let line = line.split('#').next().unwrap_or("");
                if let Some((key, value)) = line.split_once(':') {
                    let value = value.trim().trim_matches(['"', '\'']);
                    if values.contains_key(key.trim()) && !value.is_empty() {
                        values.insert(key.trim().into(), value.into());
                    }
                }
            }
        }
        Self { values }
    }

    pub fn seconds(&self, key: &str) -> u64 {
        let default = DEFAULTS
            .iter()
            .find(|(k, _)| *k == key)
            .and_then(|(_, v)| v.parse().ok())
            .unwrap_or(0);
        self.values
            .get(key)
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    }

    pub fn choices(&self) -> String {
        ["tests", "lint", "commits", "talk"]
            .map(|k| format!("{k}={}", self.values[k]))
            .join(" ")
    }
}

/// Personal files shared by all projects: ~/.claude/pair, or $PAIR_HOME.
pub fn home() -> PathBuf {
    if let Some(dir) = std::env::var_os("PAIR_HOME") {
        return dir.into();
    }
    let user = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .unwrap_or_default();
    PathBuf::from(user).join(".claude").join("pair")
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Date of a Unix time as YYYY-MM-DD (UTC).
pub fn date(seconds: u64) -> String {
    let z = (seconds / 86_400) as i64 + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{:02}", doy - (153 * mp + 2) / 5 + 1)
}

/// FNV-1a: small, and stable between versions.
pub fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(951_782_400), "2000-02-29");
        assert_eq!(date(1_798_588_800), "2026-12-30");
    }
}
