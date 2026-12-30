# pair

A pair programmer for Rust, as a [Claude Code](https://code.claude.com/docs) plugin. **You write the code.** It watches what you save, follows your thinking, and speaks when it matters.

It is meant for people who want to get better at programming while agents get better at doing it for them.

- **Your design wins if it is valid.** It rejects a design only with a concrete case where it breaks.
- **It doesn't name bugs, it suggests an experiment.** You run it, see what happens and find the cause. "Just tell me" always works.
- **It is quiet.** Harmless edits and half-written code get a `·`.
- **You choose the work you hand off:** tests, linting, commit messages, or a single piece with "you take this one".
- **Reviewing is a conversation.** Fresh eyes, one topic at a time, then two or three directions to choose from.

> Version 0.1.0, an early experiment. It works in scripted sessions; long real-life use is still ahead of it.

## Install

You need Claude Code, Git and a Rust toolchain. On Windows also Git Bash.

```bash
git clone https://github.com/FPGSchiba/pair ~/.claude/skills/pair
```

Claude Code loads it from there in every session. To try it without installing, use `claude --plugin-dir <path to the clone>`. The `pair` command builds itself the first time you start a session, which takes up to a minute.

Add these permissions to `~/.claude/settings.json`, or you'll be asked again and again, and background agents can't write their files:

```json
{
  "permissions": {
    "allow": [
      "Bash(pair *)",
      "Skill(pair:review)",
      "Skill(pair:ship)",
      "Edit(**/tests/pair_*.rs)",
      "Edit(**/examples/play*.rs)",
      "Edit(docs/pair/**)",
      "Edit(.pair/copies/**)"
    ]
  }
}
```

`Bash(pair *)` lets Claude build and run your project's code through this command.

## Use

In a Rust project that is a git repository:

```bash
claude --model sonnet
```

| | |
|---|---|
| `/pair:vision` | Talk about what you want to build. Ends in one short page. Optional |
| `/pair:start` | Start pairing. Then just write code and save |
| "Just write it" | Shows you the code in the chat, no questions |
| "You take this one: …" | A helper writes that piece in a separate copy. You see it before it goes in |
| "Test this" | An agent writes tests without looking at your implementation |
| "Let's look over this" | Review together |
| `/pair:ship` | Pull request or local merge |

To run your playground yourself, use `~/.claude/skills/pair/bin/pair run`, or put a link to that file on your `PATH` and type `pair run`. The partner sees the result.

## Settings

`docs/pair/config.yml` in a project, or `~/.claude/pair/config.yml` for all of them. Everything is optional.

```yaml
tests: auto        # auto | together | me
lint: auto         # auto | me
commits: auto      # auto | me
talk: normal       # quiet | normal | chatty
pause: 3           # seconds without a change before it looks
idle: 10           # seconds without output before a run counts as hanging
test_limit: 120    # seconds before the tests are stopped
```

## How it works

`pair watch` prints one line per change, such as `EDIT src/queue.rs (+4 -0), check ok`. Claude starts it with its Monitor tool, so each line reaches the running session. Claude then reads the change with `pair diff`.

- **What it writes:** `.pair/` in your project, which git ignores, and `~/.claude/pair/` for the command and your concept memory. Snapshots are stored as git objects under `refs/pair/`; your index, branches and stash are left alone.
- **Your code is protected:** in a pairing session a hook blocks Claude's edit tools on your Rust files and `Cargo.toml`. This is a guard rail, not a sandbox: a shell command could still write.
- **What leaves your computer:** what Claude reads goes to Anthropic, as in any Claude Code session. The log stays local and contains no code and no messages. `.env*` files are never copied or shown by `pair`.

The reasoning behind all this is in [docs/design.md](docs/design.md).

## Develop

```bash
cd cli && cargo test
```

To remove everything: delete the clone, `~/.claude/pair/` and `.pair/` in your projects. The snapshots go with `git for-each-ref --format='delete %(refname)' refs/pair | git update-ref --stdin`.

## License

[MIT](LICENSE)
