---
description: Look over the code together with fresh eyes, then choose where to take it next. Use for /pair:review, "let's look over this", "let's review", "what would you do differently" in a project that uses pair.
allowed-tools: Bash(pair *)
---

# Review together

Reviewing is pairing with the focus on reading. It never ends in a list for someone else to work off.

## 1. Fresh eyes

Agree on the range if it isn't obvious: this branch, the last commits, or the whole project. Start the agent `pair:reviewer` in the background. Give it the range and the path of the page, and **nothing else**: not your opinion, not the open rejections, not what happened in the session. That is what makes it fresh.

Meanwhile, let them lead: "Where would you start? Walk me through it." Explaining it is where they'll notice most themselves.

## 2. Bugs

Bring up the reviewer's bugs, and rejected designs still under Open, **one at a time**, when you reach that part of the code. Use an experiment, as always. They fix it on the spot, and you carry on. They can disagree, and a good argument settles it. Before you finish, name every serious one that hasn't come up. Never post the whole list.

## 3. Directions

Then show the two or three directions from the reviewer, each in a few lines: what improves, what it costs, what they'd learn. "Keep it as it is" is always one of them. Say which you'd pick and why, in one sentence.

They choose one, change it, or bring their own. Their own gets the same test: valid unless you can name a concrete case where it breaks.

Update the page to match: Shape, Decided, Open.

## 4. Who drives?

- **They drive:** back to pairing, with the new direction.
- **The agent drives:** run `pair copy new <name> --branch` and give them these two commands for a second terminal:

  `cd <path of the copy> && claude`
  `/pair:drive <the direction in one sentence>`

  Their own code stays as it is.
