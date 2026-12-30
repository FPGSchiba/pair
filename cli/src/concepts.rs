//! Concept memory: one readable Markdown file per person, shared by all projects.

use crate::project::{date, home, now};
use crate::Result;
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

const INTRO: &str = "# Concepts\n\nYours to read and correct. Write `Fixed: solid` (or shaky, growing) under a heading to overrule the partner.\n";

#[derive(Clone, PartialEq, Debug)]
struct Concept {
    name: String,
    fixed: Option<String>,
    lines: Vec<String>,
}

impl Concept {
    /// Solid needs unaided evidence on two different days since help was last needed.
    fn state(&self) -> String {
        if let Some(fixed) = &self.fixed {
            return fixed.clone();
        }
        let evidence: Vec<&str> = self
            .lines
            .iter()
            .filter_map(|l| l.strip_prefix("- "))
            .collect();
        let since = evidence
            .iter()
            .rposition(|l| kind(l) == "needed-help")
            .map(|i| i + 1);
        let days: BTreeSet<&str> = evidence[since.unwrap_or(0)..]
            .iter()
            .filter(|l| matches!(kind(l), "explained" | "used"))
            .filter_map(|l| l.split_whitespace().next())
            .collect();
        match (days.len(), since) {
            (2.., _) => "solid",
            (1, _) => "growing",
            (_, Some(_)) => "shaky",
            _ => "new",
        }
        .into()
    }
}

/// `2026-12-30  used: ...` -> `used`
fn kind(line: &str) -> &str {
    line.split_whitespace()
        .nth(1)
        .unwrap_or("")
        .trim_end_matches(':')
}

fn file() -> PathBuf {
    home().join("concepts.md")
}

fn parse(text: &str) -> (String, Vec<Concept>) {
    let mut intro = String::new();
    let mut concepts: Vec<Concept> = vec![];
    for line in text.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            let name = heading.rsplit_once(": ").map_or(heading, |(n, _)| n).trim();
            concepts.push(Concept {
                name: name.into(),
                fixed: None,
                lines: vec![],
            });
        } else if let Some(concept) = concepts.last_mut() {
            if let Some(fixed) = line.strip_prefix("Fixed:") {
                concept.fixed = Some(fixed.trim().into());
            } else if !line.trim().is_empty() {
                concept.lines.push(line.into());
            }
        } else {
            intro += &format!("{line}\n");
        }
    }
    (intro, concepts)
}

fn print(concept: &Concept) -> String {
    let mut text = format!("## {}: {}\n", concept.name, concept.state());
    if let Some(fixed) = &concept.fixed {
        text += &format!("Fixed: {fixed}\n");
    }
    concept.lines.iter().for_each(|l| text += &format!("{l}\n"));
    text
}

pub fn show(words: &[String]) -> Result<()> {
    let (_, concepts) = parse(&fs::read_to_string(file()).unwrap_or_default());
    if concepts.is_empty() {
        println!("No concepts yet.");
    }
    for concept in &concepts {
        if words.is_empty() {
            println!("{}: {}", concept.name, concept.state());
        } else if words
            .iter()
            .any(|w| concept.name.to_lowercase().contains(&w.to_lowercase()))
        {
            println!("{}", print(concept));
        }
    }
    Ok(())
}

pub fn add(args: &[String]) -> Result<()> {
    let [name, kind, evidence @ ..] = args else {
        return Err("use: pair concept <name> <explained|used|needed-help> <evidence>".into());
    };
    if !["explained", "used", "needed-help"].contains(&kind.as_str()) || evidence.is_empty() {
        return Err(
            "the kind must be explained, used or needed-help, followed by the evidence".into(),
        );
    }
    let text = fs::read_to_string(file()).unwrap_or_else(|_| INTRO.into());
    let (intro, mut concepts) = parse(&text);
    let at = concepts
        .iter()
        .position(|c| c.name.eq_ignore_ascii_case(name))
        .unwrap_or_else(|| {
            concepts.push(Concept {
                name: name.replace('\n', " "),
                fixed: None,
                lines: vec![],
            });
            concepts.len() - 1
        });
    let before = concepts[at].state();
    let evidence = evidence.join(" ").replace('\n', " ");
    concepts[at]
        .lines
        .push(format!("- {} {kind}: {evidence}", date(now())));
    let after = concepts[at].state();
    fs::create_dir_all(home()).map_err(|e| e.to_string())?;
    let body = concepts.iter().map(print).collect::<Vec<_>>().join("\n");
    fs::write(file(), format!("{}\n\n{body}", intro.trim_end()))
        .map_err(|e| format!("cannot write {}: {e}", file().display()))?;
    println!(
        "{}: {}",
        concepts[at].name,
        if before == after {
            after
        } else {
            format!("{before} -> {after}")
        }
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(lines: &[&str]) -> String {
        Concept {
            name: "x".into(),
            fixed: None,
            lines: lines.iter().map(|l| l.to_string()).collect(),
        }
        .state()
    }

    #[test]
    fn solid_needs_two_days_without_help() {
        assert_eq!(state(&[]), "new");
        assert_eq!(
            state(&["- 2027-01-01 used: a", "- 2027-01-01 explained: b"]),
            "growing"
        );
        assert_eq!(
            state(&["- 2027-01-01 used: a", "- 2027-01-02 used: b"]),
            "solid"
        );
        assert_eq!(
            state(&[
                "- 2027-01-01 used: a",
                "- 2027-01-02 used: b",
                "- 2027-01-03 needed-help: c"
            ]),
            "shaky"
        );
        assert_eq!(
            state(&["- 2027-01-03 needed-help: c", "- 2027-01-04 used: d"]),
            "growing"
        );
    }

    #[test]
    fn file_survives_a_round_trip() {
        let text = "## Lock guards: solid\nFixed: shaky\n- 2027-01-01 used: a\n";
        let (_, concepts) = parse(text);
        assert_eq!(concepts[0].name, "Lock guards");
        assert_eq!(
            print(&concepts[0]),
            "## Lock guards: shaky\nFixed: shaky\n- 2027-01-01 used: a\n"
        );
    }
}
