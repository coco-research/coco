---
name: review-pin
description: "Use when a code review must apply to an exact git change, to pin its base SHA, head SHA, and full-index diff SHA-256 into review-pin.json and later check MATCH, SAME-PATCH-NEW-BASE, or DRIFT without mutating git."
domain: engineering
---

# Review Pin

Pin the exact git diff that was reviewed so landing checks verify that no unreviewed changes slipped in, while distinguishing an exact match from a clean rebase onto a newer base or genuine drift.

## Rules

1. Record base SHA, head SHA, SHA-256 of the full-index diff, file count, and +/- line counts in review-pin.json.
2. Print the pin JSON to stdout by default and write review-pin.json to disk only when asked.
3. Report MATCH only when the current head diff SHA-256 equals the pinned diff SHA-256.
4. Report SAME-PATCH-NEW-BASE when git patch-id --stable matches the pinned patch but the base commit moved.
5. Report DRIFT and list every file that changed since the pin when the patch no longer matches.
6. Read git state only; never fetch, push, commit, rebase, amend, or rewrite history.

## Usage

Run the bundled standard-library script (read-only git commands only: `rev-parse`, `merge-base`, `diff`, `patch-id`):

```bash
# Pin the reviewed change (prints JSON to stdout; does not write a file)
python3 skills/review-pin/scripts/review_pin.py pin --base main --head HEAD

# Write review-pin.json explicitly when asked
python3 skills/review-pin/scripts/review_pin.py pin --base main --head HEAD --write review-pin.json

# Check the current head against the saved pin
python3 skills/review-pin/scripts/review_pin.py check --pin review-pin.json --head HEAD
python3 skills/review-pin/scripts/review_pin.py check --pin review-pin.json --base main --head HEAD
```

## Output Shape

Pin JSON (`pin` subcommand):

```json
{
  "base_ref": "main",
  "base_sha": "1a2b3c4d...",
  "head_sha": "9f8e7d6c...",
  "diff_sha256": "a11ecc3d...",
  "patch_id": "5e4d3c2b...",
  "file_count": 2,
  "additions": 216,
  "deletions": 0,
  "files": ["src/app.py", "tests/test_app.py"]
}
```

Check output (`check` subcommand):

```text
pinned: base 1a2b3c4 head 9f8e7d6 diff a11ecc3d... (2 files, +216/-0)
now:    head 9f8e7d6 diff a11ecc3d...
MATCH: this is exactly the change that was reviewed.
```

Exit codes for `check`:
- `0`: `MATCH`
- `2`: `SAME-PATCH-NEW-BASE` (identical `git patch-id --stable`, base commit moved)
- `1`: `DRIFT` (changed files listed; review no longer covers this head)
