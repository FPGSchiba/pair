//! The command as the plugin uses it, on real projects in temporary folders.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

struct Sample(PathBuf);

impl Drop for Sample {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const LIB: &str = "/// Doubles.\npub fn double(x: i32) -> i32 {\n    x * 2\n}\n";

impl Sample {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!("pair-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let sample = Self(root.canonicalize().unwrap());
        for (path, text) in files {
            sample.write(path, text);
        }
        sample.write("docs/pair/config.yml", "pause: 1\nidle: 1\ntest_limit: 5\n");
        sample.write(".gitignore", "target\n");
        sample.git(&["init", "-q"]);
        sample.commit("init");
        sample
    }
    fn single(name: &str) -> Self {
        Self::new(
            name,
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
                ),
                ("src/lib.rs", LIB),
            ],
        )
    }
    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap()
    }
    fn git(&self, args: &[&str]) {
        let out = Command::new("git")
            .current_dir(&self.0)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-qm", message]);
    }
    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_pair"));
        command
            .current_dir(&self.0)
            .args(args)
            .env("PAIR_HOME", self.0.join(".pair/home"));
        command
    }
    fn pair(&self, args: &[&str]) -> String {
        String::from_utf8(
            self.command(args)
                .stdin(Stdio::null())
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
    }
    fn hook(&self, name: &str, input: String) -> String {
        let mut child = self
            .command(&["hook", name])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
    }
    fn watch(&self) -> Watcher {
        let mut child = self
            .command(&["watch"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        let (send, lines) = channel();
        std::thread::spawn(move || {
            out.lines()
                .map_while(Result::ok)
                .for_each(|l| drop(send.send(l)))
        });
        let watcher = Watcher { child, lines };
        assert!(watcher.next().starts_with("WATCHING"));
        watcher
    }
}

struct Watcher {
    child: Child,
    lines: Receiver<String>,
}

impl Watcher {
    fn next(&self) -> String {
        self.lines
            .recv_timeout(Duration::from_secs(60))
            .expect("the watcher stayed silent")
    }
    fn silent(&self) {
        let line = self.lines.recv_timeout(Duration::from_secs(4));
        assert!(line.is_err(), "unexpected: {line:?}");
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn watcher_reports_edits_stuck_commits_and_branches() {
    let s = Sample::single("watch");
    s.pair(&["start", "abc"]);
    let w = s.watch();
    w.silent();

    s.write(
        "src/lib.rs",
        &format!("{LIB}\npub const fn triple(x: i32) -> i32 {{\n    x * 3\n}}\n"),
    );
    assert_eq!(w.next(), "EDIT src/lib.rs (+4 -0), check ok");
    s.commit("Add triple");
    let line = w.next();
    assert!(
        line.contains("\"Add triple\": you wrote 3 lines. New public: fn triple"),
        "{line}"
    );

    for n in 0..3 {
        s.write(
            "src/lib.rs",
            &format!(
                "{LIB}{}pub fn broken() -> i32 {{ \"no\" }}\n",
                "\n".repeat(n)
            ),
        );
        let line = w.next();
        assert_eq!(line.contains("STUCK"), n == 2, "{line}");
        assert!(line.contains("E0308"), "{line}");
    }

    s.git(&["checkout", "-q", "--", "."]);
    w.next();
    s.git(&["checkout", "-qb", "other", "HEAD~1"]);
    assert!(w.next().contains("BRANCH now on other"));
    w.silent();
    assert!(s.pair(&["diff"]).starts_with("No changes"));

    s.write("tests/pair_double.rs", "#[test]\nfn t() {}\n");
    w.silent();
}

#[test]
fn a_new_watcher_replaces_the_old_one_and_reports_what_was_missed() {
    let s = Sample::single("replace");
    s.pair(&["start", "abc"]);
    let mut old = s.watch();
    let new = s.watch();
    std::thread::sleep(Duration::from_secs(3));
    assert!(
        old.child.try_wait().unwrap().is_some(),
        "the old watcher is still running"
    );
    drop(new);
    s.write("src/lib.rs", &format!("{LIB}// while nobody watched\n"));
    assert!(s.watch().next().starts_with("EDIT src/lib.rs (+1 -0)"));
    let w = s.watch();
    s.pair(&["stop"]);
    std::thread::sleep(Duration::from_secs(3));
    let mut w = w;
    assert!(w.child.try_wait().unwrap().is_some());
}

#[cfg(unix)]
#[test]
fn the_watcher_does_not_outlive_its_session() {
    let s = Sample::single("orphan");
    s.pair(&["start", "abc"]);
    let exe = env!("CARGO_BIN_EXE_pair");
    // session -> shell -> watcher; only the session dies.
    let script = format!("sh -c '\"{exe}\" watch >out.txt; echo ended >ended.txt'; true");
    let mut session = Command::new("sh")
        .current_dir(&s.0)
        .args(["-c", &script])
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(2));
    assert!(s.read("out.txt").contains("WATCHING"));
    session.kill().unwrap();
    session.wait().unwrap();
    std::thread::sleep(Duration::from_secs(9));
    assert!(
        s.0.join("ended.txt").exists(),
        "the watcher is still running"
    );
}

#[test]
fn diff_shows_each_change_once_and_summarises_large_ones() {
    let s = Sample::single("diff");
    s.pair(&["start", "abc"]);
    s.write("src/new.rs", "// new file\n");
    let text = s.pair(&["diff"]);
    assert!(
        text.contains("+// new file") && text.contains("cargo check: ok"),
        "{text}"
    );
    assert!(s.pair(&["diff"]).starts_with("No changes"));
    fs::remove_file(s.0.join("src/new.rs")).unwrap();
    assert!(s.pair(&["diff"]).contains("-// new file"));
    s.write("src/long.rs", &"// line\n".repeat(500));
    assert!(!s.pair(&["diff"]).contains("+// line"));
    assert!(s.pair(&["diff", "--full"]).contains("+// line"));
    assert!(s.pair(&["diff"]).starts_with("No changes"));
}

#[test]
fn copies_include_open_work_and_do_not_count_as_yours() {
    let s = Sample::single("copy");
    s.pair(&["start", "abc"]);
    s.write("src/lib.rs", &format!("{LIB}// open work\n"));
    s.write(".env", "SECRET=1\n");
    let made = s.pair(&["copy", "new", "piece"]);
    assert!(made.contains("Copy ready"), "{made}");
    let inside = ".pair/copies/piece/src/lib.rs";
    assert!(s.read(inside).contains("open work"));
    assert!(!s.0.join(".pair/copies/piece/.env").exists());

    s.write(
        inside,
        &format!(
            "/// Halves.\npub fn half(x: i32) -> i32 {{\n    x / 2\n}}\n\n{LIB}// open work\n"
        ),
    );
    s.write(
        ".pair/copies/piece/examples/play_half.rs",
        "fn main() { println!(\"{}\", demo::half(8)); }\n",
    );
    let run = s.pair(&[
        "run",
        "--copy",
        "piece",
        "--example",
        "play_half",
        "--partner",
    ]);
    assert!(run.contains("4\n") && run.contains("exit 0"), "{run}");
    assert!(!s.read("src/lib.rs").contains("half"));

    let taken = s.pair(&["copy", "take", "piece"]);
    assert!(taken.contains("Taken over: src/lib.rs (+5 -0)"), "{taken}");
    assert!(s.read("src/lib.rs").contains("half"));
    assert!(
        !s.0.join("examples/play_half.rs").exists() && !s.0.join(".pair/copies/piece").exists()
    );
    let diff = s.pair(&["diff"]);
    assert!(
        diff.contains("+// open work") && !diff.contains("+pub fn half"),
        "{diff}"
    );

    s.pair(&["copy", "new", "clash"]);
    s.write(".pair/copies/clash/src/lib.rs", "// theirs\n");
    s.write("src/lib.rs", "// mine\n");
    assert!(s
        .pair(&["copy", "take", "clash"])
        .contains("nothing was taken over"));
    assert_eq!(s.read("src/lib.rs"), "// mine\n");
    assert!(s.pair(&["copy", "new", "../out"]).contains("PROBLEM"));
    assert!(s.pair(&["copy", "drop", "clash"]).contains("removed"));
}

#[test]
fn hanging_programs_and_tests_are_noticed() {
    let s = Sample::single("hang");
    s.pair(&["start", "abc"]);
    assert!(s.pair(&["run", "--partner"]).contains("pair play"));
    assert!(s.pair(&["play"]).contains("examples"));
    assert!(s.read("examples/play.rs").contains("use demo::*;"));
    s.write("examples/play.rs", "fn main() { println!(\"start\"); std::thread::sleep(std::time::Duration::from_secs(3)); println!(\"end\"); }\n");
    let text = s.pair(&["run"]);
    assert!(
        text.contains("nothing has happened for 1 seconds")
            && text.contains("end")
            && text.contains("exit 0"),
        "{text}"
    );
    s.write(
        "tests/pair_hang.rs",
        "#[test]\nfn fine() {}\n#[test]\nfn hangs() { loop { std::thread::park(); } }\n",
    );
    let text = s.pair(&["test"]);
    assert!(
        text.contains("stopped after 5 seconds") && text.contains("1 passed"),
        "{text}"
    );
    s.write("tests/pair_hang.rs", "#[test]\nfn fine() {}\n");
    assert!(s.pair(&["test"]).contains("TESTS ok, 1 passed"));
}

#[test]
fn formatting_is_not_your_edit_and_check_changes_nothing() {
    let s = Sample::single("lint");
    s.pair(&["start", "abc"]);
    let ugly = "pub fn a( )->u8{1}\n";
    s.write("src/lib.rs", ugly);
    s.pair(&["diff"]);
    assert!(s.pair(&["lint", "--check"]).contains("would change"));
    assert_eq!(s.read("src/lib.rs"), ugly);
    assert!(s.pair(&["lint"]).contains("FORMAT changed src/lib.rs"));
    assert!(s.read("src/lib.rs").contains("pub fn a() -> u8 {"));
    assert!(s.pair(&["diff"]).starts_with("No changes"));
}

#[test]
fn workspaces_and_nested_projects_work() {
    let package = |name: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n")
    };
    let (one, two) = (package("one"), package("two-b"));
    let s = Sample::new(
        "workspace",
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"2\"\n",
            ),
            ("crates/one/Cargo.toml", &one),
            ("crates/one/src/lib.rs", LIB),
            ("crates/two/Cargo.toml", &two),
            ("crates/two/src/lib.rs", LIB),
        ],
    );
    s.pair(&["start", "abc"]);
    let w = s.watch();
    s.write("crates/two/src/lib.rs", "pub fn x() -> u8 { 1 }\n");
    assert!(w.next().starts_with("EDIT crates/two/src/lib.rs"));
    assert!(s.pair(&["play"]).contains("one, two-b"));
    s.pair(&["play", "two-b"]);
    assert!(s.pair(&["run", "--partner"]).contains("playground"));
    s.pair(&["copy", "new", "c"]);
    assert!(s
        .pair(&["run", "--copy", "c", "--partner"])
        .contains("playground"));

    let nested = Sample::new(
        "nested",
        &[
            ("app/Cargo.toml", &one),
            ("app/src/lib.rs", LIB),
            ("README.md", "x"),
        ],
    );
    nested.pair(&["start", "abc"]);
    nested.write("app/src/lib.rs", "pub fn y() {}\n");
    assert!(nested.pair(&["diff"]).contains("cargo check: ok"));
}

#[test]
fn guard_protects_your_code_only_in_the_pairing_session() {
    let s = Sample::single("guard");
    let ask = |path: &str, session: &str| {
        let path = Path::new(&s.0).join(path);
        s.hook("guard", serde_json::json!({ "session_id": session, "cwd": s.0, "tool_input": { "file_path": path } }).to_string())
    };
    assert_eq!(ask("src/lib.rs", "abc"), "");
    s.pair(&["start", "abc"]);
    for path in [
        "src/lib.rs",
        "Cargo.toml",
        "src/new/deep.rs",
        "docs/../src/lib.rs",
    ] {
        assert!(ask(path, "abc").contains("deny"), "{path}");
    }
    for path in [
        "tests/pair_x.rs",
        "examples/play.rs",
        "docs/pair/page.md",
        ".pair/copies/a/src/lib.rs",
        "../elsewhere/src/lib.rs",
    ] {
        assert_eq!(ask(path, "abc"), "", "{path}");
    }
    assert_eq!(ask("src/lib.rs", "another-session"), "");
    s.pair(&["stop"]);
    assert_eq!(ask("src/lib.rs", "abc"), "");
}

#[test]
fn log_counts_only_unprompted_remarks() {
    let s = Sample::single("log");
    s.pair(&["start", "abc"]);
    let turn = |prompt: &str, reply: &str| {
        s.hook(
            "prompt",
            serde_json::json!({ "session_id": "abc", "cwd": s.0, "prompt": prompt }).to_string(),
        );
        s.hook(
            "stop",
            serde_json::json!({ "session_id": "abc", "cwd": s.0, "last_assistant_message": reply })
                .to_string(),
        );
    };
    turn("hello", "Hi, private words");
    turn("<task-notification>EDIT</task-notification>", "·");
    turn(
        "<task-notification>EDIT</task-notification>",
        "Try an empty queue.",
    );
    let stats = s.pair(&["stats"]);
    assert!(
        stats.contains("you spoke   1  unprompted remarks  1"),
        "{stats}"
    );
    assert!(!s.read(".pair/log.jsonl").contains("private"));
}
