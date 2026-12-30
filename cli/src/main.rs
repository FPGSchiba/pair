//! `pair`: the watcher and helper command behind the pair programming plugin.

mod api;
mod check;
mod concepts;
mod copies;
mod git;
mod hooks;
mod log;
mod project;
mod run;
mod session;
mod watch;

use project::Project;

pub type Result<T> = std::result::Result<T, String>;

const HELP: &str = "\
pair start <session-id>      begin a pairing session and show where things stand
pair watch                   print one line per change, commit, branch switch or run
pair diff [--full]           changes since the last read, plus the compiler result
pair stop                    end the session and its watcher

pair play [package]          create the playground, examples/play.rs
pair run [options]           run the playground (or the program itself)
    --main  --example <name>  --package <name>  --copy <name>  --partner  -- <args>
pair output                  output of the last run
pair test [filter]           run the tests with a hard time limit
pair lint [--check]          format, then report clippy findings; --check changes nothing
pair api [path-part]         public signatures and doc comments, without bodies

pair copy new <name> [--branch]   separate copy of the project, including unsaved-to-git work
pair copy diff|take|drop <name>   show it, bring it into your code, or remove it
pair copy list

pair concepts [words]        concept memory: overview, or the matching entries
pair concept <name> <explained|used|needed-help> <evidence>
pair log help                note that you asked for help
pair stats                   what happened in the recent sessions
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(message) = dispatch(&args) {
        println!("PROBLEM: {message}");
        std::process::exit(1);
    }
}

fn dispatch(args: &[String]) -> Result<()> {
    let own = args.split(|a| a == "--").next().unwrap_or(&[]);
    if own.iter().any(|a| a == "--help" || a == "-h") {
        print!("{HELP}");
        return Ok(());
    }
    let rest = args.get(1..).unwrap_or(&[]);
    match args.first().map(String::as_str) {
        None | Some("help") => {
            print!("{HELP}");
            Ok(())
        }
        Some("--version") => {
            println!("pair {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("hook") => {
            hooks::run(rest.first().map(String::as_str).unwrap_or(""));
            Ok(())
        }
        Some("concepts") => concepts::show(rest),
        Some("concept") => concepts::add(rest),
        Some("start") => session::start(&Project::open()?, rest.first().map(String::as_str)),
        Some("stop") => session::stop(&Project::open()?),
        Some("watch") => watch::watch(&Project::open()?),
        Some("diff") => session::diff(&Project::open()?, rest.iter().any(|a| a == "--full")),
        Some("play") => run::play(&Project::open()?, rest.first()),
        Some("run") => run::run(&Project::open()?, rest),
        Some("output") => run::output(&Project::open()?),
        Some("test") => run::test(&Project::open()?, rest),
        Some("lint") => run::lint(&Project::open()?, rest.iter().any(|a| a == "--check")),
        Some("api") => api::show(&Project::open()?, rest.first()),
        Some("copy") => copies::command(&Project::open()?, rest),
        Some("log") => log::note(&Project::open()?, rest),
        Some("stats") => log::stats(&Project::open()?),
        Some(other) => Err(format!("unknown command '{other}'. Try: pair help")),
    }
}
