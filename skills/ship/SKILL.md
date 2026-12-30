---
description: Land a finished branch from a pair programming session as a pull request or a local merge. Use for /pair:ship or "ship it" in a project that uses pair.
allowed-tools: Bash(pair *)
---

# Ship

1. The working tree is clean. If not, show `git status` and stop.
2. `pair test` and `pair lint` pass. Run them now, don't rely on earlier results. If lint formatted something, commit that first.
3. Nothing serious is left: rejected designs under Open on the page, or bugs that were raised and not fixed. Name each one with its case. Shipping anyway is their decision.
4. If this branch had no review, say so once and offer it.
5. Bring the page up to date: what changed compared with the first idea, and why, under Decided. Commit it.

Then ask which way, unless they already said:

- **Pull request:** push the branch and open it with `gh pr create`. Write the text from the page: why, shape, decisions. Don't merge it. Give them the link.
- **Local merge:** name the main branch, then `git checkout <main>`, `git pull --ff-only` if it has a remote, `git merge --no-ff <branch>`. Don't push it unless they say so. Offer to delete the branch, don't just do it.

Finish with what landed and what is still open, in two lines.
