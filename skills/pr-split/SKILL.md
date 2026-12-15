---
name: pr-split
description: "Use when a git diff, branch, or pull request is too large to review in one PR or exceeds a changed-line review cap."
domain: engineering
---

# PR Split

Plan how to break an oversized change (`base..head` or working tree) into ordered, reviewable pull requests under a changed-line cap without ever executing mutating git commands or splitting files silently.

## Rules

1. Honor the user's `--cap` line limit (defaulting to 400 changed lines when omitted).
2. Keep every test file in the same PR slice as the implementation code it tests, resolved within its own package scope. Never cross-pair across packages or pick silently among duplicate stems; flag ambiguous or unpaired tests explicitly.
3. Keep generated files such as lockfiles and count files in the same PR slice as the change that regenerates them within their package scope. Never dump generated files onto an unrelated code or doc unit; flag ambiguous or unpaired generated files explicitly.
4. List PR slices in dependency order with title, file list, `+/-` line counts under the cap (marking binary files as `binary (size unknown)` rather than `0`), and explicit dependencies. Detect dependency cycles explicitly: group mutually dependent units into one slice when their combined size fits under `--cap`, or mark the cycle blocked when it exceeds `--cap`.
5. For feasible commit-range plans, resolve immutable base (using the unique merge-base for `base...head`) and source commit SHAs upfront, and print `git switch -c`, `git checkout` (plus `git rm` for deleted files and renamed source paths; never `git checkout <sha>` for a deleted path), and `git commit` commands for each slice without running them, pushing, or rewriting history. Require a clean working tree/index before running the sequence so each committed slice forms an isolated boundary, and reflect prerequisites in the printed base (stack on the committed `split/<n>-<slug>` branch, or state when multiple independent prerequisites must land into the base first).
6. For `--working-tree` mode (uncommitted changes with no stable commit ref), withhold `git switch -c` / staging commands because dirty worktree files would leak across branches, disclose any excluded untracked files, and instruct the user to commit to a temporary ref before generating isolated branch commands.
7. When a single file or any indivisible group (such as an implementation+test pair, trigger+generated pair, or dependency cycle) exceeds `--cap` — even if each member file fits individually — mark the plan blocked, suggest a manual split rather than splitting silently, suppress unusable git commands, and exit with status `2`.

## Usage

CLI reference (standard-library script designed to preserve repository state; invokes `ls-files`, `rev-parse`, `merge-base`, `diff`, `ls-tree`, and `cat-file` with `--no-optional-locks` on a stable trusted repository root with locally available Git objects, copying the Git index to a disposable temporary `GIT_INDEX_FILE` in `--working-tree` mode so the real index is untouched; bounds dependency reads to regular in-repository UTF-8 files <= 1 MiB without symlink traversal, reporting unreadable/symlink/corrupt files as unknown dependencies):

```bash
# Plan splits for a commit range with the default 400-line cap
python3 skills/pr-split/scripts/pr_split.py main..feature

# Plan splits with a custom line cap
python3 skills/pr-split/scripts/pr_split.py main..feature --cap 300

# Inspect uncommitted working-tree changes against HEAD (withholds branch commands until committed)
python3 skills/pr-split/scripts/pr_split.py --working-tree --cap 400
```

Exit codes:

- `0`: feasible split plan (or no tracked changes to split)
- `1`: CLI usage, runtime, or git error
- `2`: blocked / infeasible plan (one or more files, indivisible groups, or cycles exceed `--cap`)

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

# Git commands (printed only; none executed):
# Prerequisite: start from a clean working tree and index; each command commits its slice cleanly before switching.
git switch -c split/1-tokenizer <base-sha> && git checkout <head-sha> -- src/tok.ts test/tok.test.ts && git commit -m 'split 1: tokenizer + tests'
# slice 2 depends on slice 1 (stack on committed split/1-tokenizer, or land slice 1 into <base-sha> first and branch from updated base):
git switch -c split/2-parser split/1-tokenizer && git checkout <head-sha> -- src/parser.ts test/parser.test.ts && git commit -m 'split 2: parser + tests'
git switch -c split/3-docs <base-sha> && git checkout <head-sha> -- README.md docs/guide.md && git commit -m 'split 3: docs'
```

If any single file, paired impl+test/trigger+generated group, or dependency cycle exceeds `--cap`, the output marks it `[BLOCKED: OVER CAP]` with a manual split or cycle-breaking suggestion, suppresses git commands, never edits or splits files silently, and exits with status `2`.
