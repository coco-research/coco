---
name: publish-safety-check
description: "Use when checking a PR description, commit message, release note, README, or issue comment before publishing it."
domain: ops
---

# Publish Safety Check

Run a local, offline, read-only heuristic scan over public-bound text (PR descriptions, commit messages, release notes, READMEs, issue comments) to flag configured secret patterns, high-entropy tokens, local machine paths, email addresses, internal hostnames, and project blocklist entries before publication.

## Rules

1. Load detection patterns locally from a JSON rules file (`--rules <file>` or bundled `default-rules.json`) plus an optional auto-discovered `./.publish-blocklist` relative to the current working directory (or an explicit `--blocklist <file>`) without making network calls. Missing, empty, unreadable, or malformed explicit policy files (or an unreadable/malformed present `./.publish-blocklist`) fail closed with a fixed sanitized error and exit code `2`.
2. Always run unconditional raw, normalized, and de-spaced passes across every line and every rule (JSON rules and project blocklist entries) to strip zero-width characters, fold case, collapse whitespace, and catch spaced-out or obfuscated strings.
3. Mask protected values in output (secret rules, high-entropy tokens, project blocklist matches, and unknown/shorthand custom rules) by showing at most the first 4 visible non-whitespace characters followed by `****` (or `****` for values of 4 characters or fewer, conflicting sensitive overlaps, or any non-sensitive match overlapping a protected span on the same line). Resolve sensitivity across the complete set of protected spans from all passes before deduplicating or rendering any table cell so no other row or diagnostic can disclose a protected value.
4. Present findings as a markdown table with `line`, `hit`, and `rule` columns followed by an exact hit count summary. Deduplicate strictly by exact occurrence identity `(line, span, policy source, rule)` so multiple independent or nested occurrences on the same line are retained and counted, and drop a high-entropy row only when the merged union of explicit sensitive spans fully covers that token span.
5. When zero hits are found, state clearly that `0 hits. Nothing was changed.` (meaning no configured rule matched).
6. Never edit or modify the input text silently; report hits first and print a `--redacted` copy to stdout only when explicitly asked. Redaction carries exact original source spans through every pass (preserving exact match bounds and trimming a single leading delimiter only for patterns starting with the documented boundary prefix `(?:^|[\s"'(=])`), merges overlapping spans, replaces flagged spans with `[REDACTED]` while preserving unrelated text, and fails closed by redacting the entire affected line if span coverage is uncertain.

## Data-Driven Rules and Sensitivity Schema (`--rules <file>`)

Detection rules live in JSON files keeping patterns and sensitivity separate from scanner code. Each unique, non-empty rule name maps to either:

- **Structured rule object:** `{"pattern": "<regex>", "sensitive": true|false}` (`sensitive` is optional and defaults to `true`). Unknown keys, duplicate keys (exact or case/whitespace-folded), empty objects, empty patterns, invalid regexes, and regexes matching the empty string fail closed with exit code `2`.
- **Shorthand regex string:** `"<regex>"`, which defaults to `sensitive: true` (protected/masked) so unknown custom rules cannot accidentally print secrets unmasked.

Bundled files and blocklist discovery:

- **Default rules (`skills/publish-safety-check/rules/default-rules.json`):** Regex patterns using literal syntax, character classes, and host suffix alternatives for PEM key headers (`sensitive: true`), prefixed tokens (`sensitive: true`), uppercase key IDs (`sensitive: true`), absolute home-directory paths (`sensitive: false`), Windows home-directory paths (`sensitive: false`), email addresses (`sensitive: false`), and internal host suffixes (`sensitive: false`), plus built-in high-entropy token detection (`sensitive: true`).
- **Custom or synthetic rules (`--rules <file>`):** Pass any valid JSON rules file to tailor detection for a repository or run offline tests with stand-in tokens (`skills/publish-safety-check/rules/synthetic-rules.json`).
- **Project blocklist (`.publish-blocklist`):** Line-oriented file with `#` comments, plain literals, or `regex:<pattern>` entries. All project blocklist matches are protected (`sensitive: true`) by default. When `--blocklist` is omitted and `--no-default-blocklist` is not set, the scanner auto-discovers `./.publish-blocklist` relative to the current working directory (optional if absent; fails closed with exit `2` if present but unreadable or malformed). Passing `--blocklist <file>` requires that file to exist, parse cleanly, and contain at least one active entry, failing closed with exit `2` otherwise.

## Normalized and De-Spaced Passes

In addition to raw line scanning, every line runs unconditionally through span-mapped normalized passes across all JSON rules and project blocklist entries (both literals and regexes):

- **Normalized pass:** Strips zero-width and invisible format characters (`U+200B`, `U+200C`, `U+200D`, `U+2060`, `U+FEFF`, `U+00AD`), collapses whitespace runs to single spaces, trims outer whitespace, and folds case.
- **De-spaced pass:** Derived from the normalized pass by collapsing spaces inside spaced-out single-character runs (such as `s t a n d i n - t e r m - b`) and around isolated token/path separators (`_`, `-`, `.`, `@`, `/`, `\`, Windows drive `:`) while carrying every character's exact original line span.
- **Zero-width-stripped entropy pass:** Runs the high-entropy detector on zero-width-stripped case-preserved text so zero-width-split random tokens are caught with exact original spans.

## Coverage and Limits

This tool is a heuristic pre-publication check, not an unconditional leak-prevention guarantee:

- **Coverage:** Flags text matching the active JSON rules, the built-in high-entropy heuristic (ASCII tokens of at least 24 characters across at least 3 character classes with Shannon entropy >= 3.8, excluding 32–64 character hex digests and UUIDs), and `.publish-blocklist` entries across raw, zero-width-stripped, case-folded, whitespace-collapsed, and single-char/separator-spaced forms.
- **Limits:** Heuristic scanning can miss novel secret formats, short or low-entropy credentials, encoded payloads (such as hex or custom encodings), arbitrary mid-word whitespace splits, and semantic/contextual disclosures. Broad patterns or high-entropy non-secrets can also produce false positives. Treat `0 hits` as "no configured pattern matched" and always pair automated checks with human review before publishing.

## Usage

Run the bundled standard-library script (zero network calls, read-only):

```bash
# Scan using the bundled default rules file (auto-discovers ./.publish-blocklist if present)
python3 skills/publish-safety-check/scripts/publish_safety_check.py pr-body.md

# Scan using an explicit rules file and explicit project blocklist
python3 skills/publish-safety-check/scripts/publish_safety_check.py \
  --rules skills/publish-safety-check/rules/synthetic-rules.json \
  --blocklist .publish-blocklist release-notes.md

# Read from stdin without loading ./.publish-blocklist
python3 skills/publish-safety-check/scripts/publish_safety_check.py \
  --no-default-blocklist - < commit-msg.txt
```

Exit codes: `0` when zero hits are found, `1` when one or more hits are found, and `2` on configuration, policy, argument, or input errors (fixed sanitized message to stderr, nothing written to stdout).

Only when the user explicitly asks for a redacted copy, pass `--redacted` to print a redacted version to stdout without altering the source file:

```bash
python3 skills/publish-safety-check/scripts/publish_safety_check.py --redacted pr-body.md
```

## Output Shape (Synthetic Stand-In Example)

When findings exist (using `synthetic-rules.json` and stand-in fixtures):

```markdown
| line | hit | rule |
| --- | --- | --- |
| 2 | /standin-root/fixture-user/app | machine path |
| 4 | user@example.invalid | email address |
| 6 | STAN**** | secret: standin token |
3 hits. Nothing was changed.
```

When clean:

```text
0 hits. Nothing was changed.
```

## Project Blocklist Format (`.publish-blocklist`)

```text
# Lines starting with # and blank lines are ignored.
# Plain lines match as literals (raw, normalized, and de-spaced) and are masked by default.
STANDIN-TERM-A
STANDIN-TERM-B

# Prefix regex: for regular expressions (also masked by default).
regex:STANDIN-CODE-\d{4}
```
