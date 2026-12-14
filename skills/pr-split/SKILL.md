---
name: pr-split
description: "Use when a git diff or pull request is too large to review in one PR or exceeds a line cap, to plan ordered PR slices that keep tests with code and generated files with their triggers and print git commands without executing them."
domain: engineering
---

# PR Split

Plan how to break an oversized change (`base..head` or working tree) into ordered, reviewable pull requests under a line cap without ever executing mutating git commands or splitting files silently.

## Rules

1. Honor the user's --cap line limit (defaulting to 400 changed lines when omitted).
2. Keep every test file in the same PR slice as the implementation code it tests.
3. Keep generated files such as lockfiles and count files in the same PR slice as the change that regenerates them.
4. List PR slices in dependency order with title, file list, +/- line counts under the cap, and explicit dependencies.
5. Print the git switch -c and git checkout commands for each slice without running them, pushing, or rewriting history.
6. When a single file exceeds the line cap by itself, flag it explicitly and suggest a split rather than splitting it silently.

## Usage

Run the bundled standard-library script (strictly read-only on git; prints branch commands without running them):

```bash
# Plan splits for a commit range with the default 400-line cap
python3 skills/pr-split/scripts/pr_split.py main..feature

# Plan splits with a custom line cap
python3 skills/pr-split/scripts/pr_split.py main..feature --cap 300

# Plan splits from the current working tree against HEAD
python3 skills/pr-split/scripts/pr_split.py --working-tree --cap 400
```

## Output Shape

```text
1. tokenizer + tests (2 files, +310/-12)
   - src/tok.ts (+210/-8)
   - test/tok.test.ts (+100/-4)
2. parser + tests (2 files, +340/-40), depends on 1
   - src/parser.ts (+230/-30)
   - test/parser.test.ts (+110/-10)
3. docs (2 files, +90/-5)
   - README.md (+50/-3)
   - docs/guide.md (+40/-2)

# Commands (printed only — not executed):
git switch -c split/1-tokenizer main && git checkout feature -- src/tok.ts test/tok.test.ts
git switch -c split/2-parser main && git checkout feature -- src/parser.ts test/parser.test.ts
git switch -c split/3-docs main && git checkout feature -- README.md docs/guide.md
```

If a single file exceeds `--cap` on its own, the output flags it explicitly with a suggested split (for example separating helpers, types, or test cases) and never rewrites or splits the file silently.
