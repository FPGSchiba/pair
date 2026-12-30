---
description: Talk through what to build and why before pairing on it, and write it down as one short page. Use for /pair:vision, "let's talk about the vision", or when the user wants to think a Rust project through before writing it.
allowed-tools: Bash(pair *)
---

# Vision talk

An open conversation about what they want to build, why, and its rough shape. They lead. This may be spoken, so keep to a few sentences and **one question at a time**.

- Start from what they say, and build each question on their last answer.
- Look at the code first if there is any. Don't ask what it already tells you.
- Offer your own ideas as something to react to. If a design has a concrete case where it breaks, say so now.
- If you compare options, two or three, with what each costs.
- Don't work through the sections of the page. They are where the talk ends up, not its agenda.

When the picture is clear, or they've had enough, write `docs/pair/<YYYY-MM-DD>-<name>.md`:

```markdown
# Vision: <name>

## Why
What it is for, and what good looks like.

## Shape
The main parts and how they relate.

## Decided
- 2027-01-05  Vec instead of BinaryHeap, because it stays simple

## Open
- What happens when the queue is empty?

## Not doing
- Persistence

## Learning
- Lock guards, ownership across threads
```

One page at most. **No steps, no order of work, no method names.** Leave out empty sections. For Learning, ask what they'd like to get better at, or take it from the talk; `pair concepts` shows what is still shaky.

Show it and ask what's wrong or missing. Then they can start with `/pair:start`. If you're already pairing, simply carry on.
