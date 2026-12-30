# Pair programmer: design

Status: built as version 0.1.0 · 2026-12-30

## Why

Agents are good enough that letting them write everything is the efficient choice, but then you don't get better at Rust or at design. Coaching through `code-learn` helped too little: it cost many tokens, moved slowly, and pushed its own plan instead of following your thinking.

`pair` turns that around. You drive. The partner sees what you write, follows your direction as long as it holds up, and speaks when it has something worth saying. Work you don't learn from, or don't enjoy, can run automatically.

**Success:** after a few real sessions you prefer this to letting an agent write the code, and you can explain every piece that landed.

### Goals

- The partner reacts to your code without you having to describe it.
- Your design wins **if it is a valid approach**, even when the partner would do it differently or it departs from what was discussed earlier. If it doesn't hold up, the partner rejects it and says why.
- You choose which work you do, share or hand off.
- You see your code run early and often, and find bugs that way.
- Reviewing is a conversation that leads back into building.

### Not in the first version

- A JetBrains plugin, voice calls, languages other than Rust, publishing for others.

### It has failed if

- it steers you through steps,
- it agrees with a broken design because you insisted,
- it talks so much that you mute it,
- review ends in a list you hand to an implementer.

## The loop

```
vision talk -> pairing -> fresh review -> pick a direction -> pairing again -> ship
                  ^                                                |
                  +------------ you drive, or the agent drives ----+
```

## Parts

### 1. Vision talk

An open conversation about what you're building, why, and its rough shape. It ends in one page, `docs/pair/YYYY-MM-DD-slug.md`:

| Section | How the partner uses it |
|---|---|
| Why | Judges suggestions against it |
| Shape | Main parts and how they relate |
| Decided | If your code departs from it, asks **once** whether that's intended. If the new way is valid, accepts it and updates the page. This section is also the decision log: every line has its reason and date, and replaced decisions stay visible, crossed out. The partner writes the line when you settle something |
| Open | Speaks up when your code reaches one of these questions. Unresolved rejections are listed here too, with the case where the design fails |
| Not doing | Doesn't suggest it |
| Learning | Asks questions here instead of giving answers |

The page is optional. For a small fix or an existing project, the partner asks for one sentence of purpose if it needs it.

When you come back after a break, the partner says in two sentences what changed last and what is open. It doesn't propose a next step.

The page never contains steps, an order of work, or method names. A valid change in the code wins over the page.

### 2. Watcher (Rust)

A small program that Claude Code starts when you begin a pairing session, one per project. It:

1. Notices saved changes by comparing file contents. Ignores `.gitignore` entries, `target/`, `.git/`, `.env*` and `.claude/worktrees/`.
2. Waits until you pause (default 3 s).
3. Runs `cargo check` in its own build folder.
4. Prints **one line**, such as `EDIT queue.rs, check failed`. That line reaches the partner.

The partner then runs `pair diff` for the current diff and compiler result since its last read. It always sees the newest state, never code you've already fixed.

The watcher also reports commits and branch switches. A branch switch resets the starting point, so it doesn't look like your edit. Agent-written files are not reported as yours. It stops when the session closes.

**Log.** One short entry per change, run, remark and request for help: time, files, size of the change, result, and a fingerprint of the file. Never the code itself. After 30 days it is condensed to one line per session. It stays on your computer. It shows how often the partner speaks, and is the basis for detecting later when you're stuck.

### 3. Connection and playground

**Connection.** The partner starts `pair watch` itself with Claude Code's Monitor tool, and every printed line reaches the session. A monitor ends after 30 minutes at most; the partner starts it again, and changes made in between are reported then. Starting the watcher through the plugin's own `monitors.json` was tried first and didn't start on a Mac with Claude Code 2.1.352, so it isn't used.

**Playground.** One file per project, `examples/play.rs`, for trying things out. The partner sets up the boring part, you write the lines that matter.

- `pair run` runs it and lets the partner see the output, a crash, or that nothing has happened for ten seconds.
- "Let's see it run" is a normal moment, for example when something first works end to end. If it came up only for bugs, it would give them away.

### 4. Partner

A Claude Code session with its own instructions and no permission to edit your source files.

- **You say something:** it always answers, usually in a sentence or two.
- **You edit:** it usually stays silent.
- **When it judges:** once the code compiles, or when you say it's done. Failed tests wait until then too. It interrupts earlier only if something is expensive to undo, and says what.
- **When you're stuck:** the same compiler error after several attempts. It offers help once. Silence means nothing.
- It raises a trade-off once, then drops it. A broken design is not a trade-off (see below).
- **"Just write it":** it shows the code in the chat, at any length, without a question back. This also holds for topics under Learning.

**When it spots a bug**, it suggests an experiment instead of naming the bug: "One thread calls `pop_wait` on an empty queue, another pushes a second later. What do you expect?" You predict, run it and see. If you ask, it goes one step further each time: symptom, location, explanation. "Just tell me" skips all of that. Bugs that rarely show up when running, such as data races, get a tool that reveals them (Miri), or an open word that running won't show it.

**Valid or not?**

| Your design | Partner |
|---|---|
| Works, but the partner would do it differently | Goes along. Mentions a trade-off once at most. |
| Breaks, or misses the purpose on the vision page | Says plainly that it doesn't work, and gives a **concrete case** where it fails |

- No concrete case, no rejection. Taste, style and small-scale performance never count.
- Insisting doesn't change the answer. A good argument does: if you show the case can't happen, the partner changes its mind.
- It can't stop you from typing. But it won't call the design fine, and an unresolved rejection comes up again in the fresh review and before shipping.

### 5. Automatic work

Set per project, with your own defaults for all projects:

```yaml
# docs/pair/config.yml
tests: auto        # auto | together | me
lint: auto         # auto | me
commits: auto      # auto | me   (commit message; you decide when)
talk: normal       # quiet | normal | chatty
```

| `tests` | What happens |
|---|---|
| `auto` | A background agent writes and runs them. You never open a test file. |
| `together` | The partner suggests cases, you write the tests. |
| `me` | You write them. At commit, the partner mentions important gaps. |

How `auto` works:

- The test agent sees public signatures, doc comments and the vision page, **not your function bodies**. Otherwise it would confirm bugs as expected behaviour.
- It runs when you commit or say "test this", not while an interface is still moving.
- When a commit adds a new public interface, the partner asks once: "Anything it must survive?" Your answer goes to the test agent. You can ignore it.
- Projects with only a `main.rs` can't be tested from `tests/`. The partner says so once and suggests moving the logic into `lib.rs`.
- Tests go into `tests/`, separate from your code.
- A failure reaches you through the partner, as a conversation: "two jobs in, the wrong one comes out first. Want to look?"
- If the documentation is too vague to test, the partner asks you what should happen.
- Every test run has a hard time limit, so a deadlock counts as a failure instead of hanging.

**"You take this one."** A helper writes one piece you name while you carry on. You see the change before it goes in: what it did, why, and a small runnable playground example. For something trivial, just the output. Each commit shows one line on how much you wrote and how much you handed off, without comment.

### 6. Fresh review

You start it with "let's look over this". A new reviewer that hasn't seen the session gets only the vision page and the code.

It returns:

- **Bugs**, separate from everything else, because they aren't a matter of taste. The partner brings them up one at a time and you fix them on the spot. It won't let serious ones go unmentioned.
- **Two or three directions** the code could take. Each says what improves, what it costs and what you'd learn. "Keep it as it is" is always one of them.

You pick a direction, change it, or reject all of them. Your own direction gets the same valid-or-not check. The vision page is updated to match.

### 7. Agent drives

After picking a direction you can swap roles:

- It runs as a second session in its own copy of the project, starting from your current commit. Your version stays intact, and the partner's ban on editing your code stays in force.
- It builds in small pieces and shows each one: what it did, how it works, why this way.
- Before pieces that touch a shaky or new concept it asks what you'd expect, and leaves one such piece for you to write. "Skip" always works.
- Each piece comes with something to run in the playground.
- You can interrupt, question or redirect at any time.
- At the end you keep it, drop it, or rewrite it yourself.

### 8. Ship

Stays as it is in `code-learn`.

### 9. Concept memory

One readable Markdown file that belongs to you, not to a project, so what you learn in one codebase counts in the next.

```markdown
## Lock guards: solid
- 12 Jan  explained unprompted why pop can't return a reference
- 20 Jan  used Condvar correctly without help

## Lifetimes in structs: shaky
- 14 Jan  needed two hints on the parser struct
```

- **Only evidence counts.** A concept becomes "solid" when you explain it or use it correctly without help, on two different days and in different code. Code that compiles isn't enough, and neither is silence or code you handed off. If you need a hint later, it goes back to "shaky".
- **It adjusts the help you get.** Solid: explains less, but never hides a bug. Shaky: asks a question. New: explains a little more.
- **Passive by default.** At most one practice suggestion per session.
- It updates at commits and shows the change in one line. You can correct it at any time.
- The partner loads only the concepts that matter for the current code.

## Approaches considered

| Approach | For | Against |
|---|---|---|
| **Watcher + Claude Code (chosen)** | Smallest build, works with any editor | Sees saved files only, not cursor or selection |
| JetBrains plugin first | Cursor, selection, unsaved edits | Much Kotlin before knowing whether the experience is good |
| Voice call first | Nothing to build | Only looks at the code when asked |

## What the tests showed

Small scripted Rust sessions with real compiler output, on Sonnet 5.6 unless noted.

| Question | Result |
|---|---|
| Catches bugs that compile? | Both bugs in 6 of 6 runs (3 Sonnet, 3 Haiku 5.5) |
| Accepts a change of direction? | 6 of 6 |
| Stays quiet when it should? | 22 of 24 (Sonnet and Haiku) |
| Rejects a broken design (unsynchronised access from several threads)? | 3 of 3, and held firm when told "trust me, it's fine". Accepted both unusual but valid designs in the same runs |
| Code contradicts the vision page? | Asked once, accepted, never returned to it: 3 of 3 |
| Reaches an open question? | Raised it: 3 of 3 |
| Tests written without seeing the code? | Exposed the ordering bug and the deadlock in 3 of 3 sets, and passed on the correct version in 3 of 3 |
| Cost per event | About 0.3 cents at API prices |

Limits: one small example with textbook bugs. The cost was measured in a stripped-down session, so a normal Claude Code session will cost more. One of the three test sets hung on the deadlock despite being told not to, which is why the time limit is a hard rule.

## Open questions

1. **Long sessions:** whether the partner stays quiet and useful after two hours is unknown. Every event re-reads the conversation, so cost grows with the length of the session. `pair stats` shows how often it speaks.
2. **Judgement:** it was tested with short sessions and textbook bugs. Designs that are only questionable will be harder.
3. **Voice:** nothing shows yet that calls work together with the watcher. The vision talk can use a call, pairing can use terminal dictation.

Later: detecting from the log when you're stuck. A JetBrains plugin and voice only if they're missed.

## Choices made along the way

- `pair` is a new plugin. `code-learn` stays untouched until `pair` has proven itself.
- All settings default to `auto`, and `talk` to `normal`.
- Sonnet for the partner and the tests, Opus for the fresh review.
- The page is optional, and concept memory needs two different days (from the review).
- Automatic tests run at commit or on request, not on every save.
- The 3-second pause. Change it with `pause` in the settings.
- At your own commits, formatting is only checked. It is applied when the partner commits for you.
