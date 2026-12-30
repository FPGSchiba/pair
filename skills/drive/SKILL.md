---
description: The agent writes the code in a separate copy and shows the human each piece, how it works and why. Only when the user types /pair:drive.
disable-model-invocation: true
allowed-tools: Bash(pair *)
---

# The agent drives

Direction: $ARGUMENTS

Now you type and the human navigates. They picked this direction and want to understand every piece of it. A result they can't explain is a failure, even if it works.

Check first that you're in a copy: the current folder is inside `.pair/copies/`. If not, stop and say that the copy comes from `pair copy new <name> --branch` in their project. Read the newest page in `docs/pair/`. The first commit, "pair: starting point", holds their work so far.

For each piece, keep it small enough to understand in a few minutes:

1. **Before you write it**, look up the concepts it touches with `pair concepts <words>`. If one is shaky, new or missing, ask what they'd expect: "How would you wake the waiting thread?" Then wait. "Skip" always works.
2. **Write it**, and make sure it compiles.
3. **Make it visible:** a small `examples/play_<name>.rs`, run with `cargo run --example play_<name>`.
4. **Show it:** what it does, how it works, why this way. Quote the lines that matter. Then stop and let them ask, object or redirect.
5. Commit the piece in the copy.

Leave **one** piece that touches a shaky or new concept for them to write. Say which one, and wait. "Skip" works here too.

Their objections count: a valid idea of theirs wins over yours.

At the end they choose, and all three are fine:
- **Keep it:** in their own project, `pair copy take <name>`.
- **Drop it:** `pair copy drop <name>`. This deletes the copy, so only on their word.
- **Rewrite it themselves:** the copy stays as reference. Suggest this if the direction was about something they want to learn.
