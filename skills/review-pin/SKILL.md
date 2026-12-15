---
name: review-pin
description: "Use when a code review must apply to an exact git change, before landing a reviewed branch, or when checking whether a reviewed branch changed or moved bases."
domain: engineering
---

# Review Pin

Pin the exact git diff that was reviewed into `review-pin.json` (printed to stdout by default, written only when asked) and later verify a branch without mutating git to report `MATCH`, `SAME-PATCH-NEW-BASE`, or `DRIFT`.

## Scope

`review-pin` fingerprints the three-dot merge-base diff (`git diff --no-ext-diff --no-color --full-index <base>...<head>`, i.e., `merge-base(base, head)` to `head`). Recording `base_ref`, `base_sha`, and `merge_base_sha` keeps unrelated commits on `base` out of the patch diff while still detecting any base or merge-base movement during verification.

## Rules

1. Record base SHA, merge-base SHA, head SHA, SHA-256 of the full-index `base...head` diff, stable `patch_id`, file count, exact paths (preserving both sides of renames), per-file diff hashes, and +/- line counts in `review-pin.json`.
2. Print the pin JSON to stdout by default and write `review-pin.json` to disk only when asked.
3. Report `MATCH` only when the base and merge-base are unchanged and the current `base...head` full-index diff SHA-256 equals the pinned diff SHA-256.
4. Report `SAME-PATCH-NEW-BASE` only when the base or merge-base moved and both the pinned and current `git patch-id --stable` values are non-empty and equal. Never assert `SAME-PATCH-NEW-BASE` on an empty diff or missing `patch_id`.
5. Report `DRIFT` and list every exact file path that changed since the pin (including both old and new paths on renames) when the patch no longer matches, or when the base moved without a matching non-empty `patch_id`.
6. Read git state only; never fetch, push, commit, rebase, amend, or rewrite history. Stop with an error if the pin JSON is missing, malformed, or inconsistent, or if a recorded `base_ref` cannot be resolved.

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
  "merge_base_sha": "1a2b3c4d...",
  "head_sha": "9f8e7d6c...",
  "diff_sha256": "a11ecc3d...",
  "patch_id": "5e4d3c2b...",
  "file_count": 2,
  "additions": 216,
  "deletions": 0,
  "files": ["src/app.py", "tests/test_app.py"],
  "file_sha256": {
    "src/app.py": "3c4d5e6f...",
    "tests/test_app.py": "7a8b9c0d..."
  }
}
```

Check output (`check` subcommand):

```text
pinned: base 1a2b3c4 head 9f8e7d6 diff a11ecc3d... (2 files, +216/-0)
now:    head 9f8e7d6 diff a11ecc3d...
MATCH: this is exactly the change that was reviewed.
```

Exit codes:
- `0`: `pin` succeeded, or `check` verdict is `MATCH`
- `1`: `check` verdict is `DRIFT` (changed files listed, or moved base lacks matching non-empty `patch_id`; review no longer covers this head)
- `2`: `check` verdict is `SAME-PATCH-NEW-BASE` (base or merge-base moved, and non-empty `git patch-id --stable` matches)
- `3`: tool, CLI usage, missing/malformed/inconsistent pin JSON, unresolved `base_ref`, Git, or I/O error
