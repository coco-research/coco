---
name: publish-safety-check
description: "Use when checking a PR description, commit message, release note, README, or issue comment before it goes public to catch secrets, machine paths, emails, internal hosts, and project blocklist matches using data-driven rules without editing text silently."
domain: ops
---

# Publish Safety Check

Scan public-bound text (PR descriptions, commit messages, release notes, READMEs, issue comments) locally before publishing so secrets, local machine paths, email addresses, internal hostnames, and project-specific blocklisted strings never leak.

## Rules

1. Load detection patterns from a JSON rules file (default bundled rules or a custom --rules file) plus any project .publish-blocklist file without making network calls.
2. Always run a normalized pass that strips zero-width characters and folds case and whitespace to catch disguised or split strings.
3. Mask secret values in output by showing only the first 4 characters followed by ****.
4. Present findings as a markdown table with line, hit, and rule columns followed by an exact hit count summary.
5. When zero hits are found, state clearly that 0 hits were found and nothing was changed.
6. Never edit or modify the input text silently; report hits first and offer a redacted copy only when asked.

## Data-Driven Rules (`--rules <file>`)

Detection rules live in JSON files mapping rule name to regular expression, keeping patterns separate from code:

- **Default rules (`skills/publish-safety-check/rules/default-rules.json`):** General regex character classes for PEM key headers, prefixed tokens, uppercase key IDs, absolute home-directory paths, email addresses, and internal host suffixes, plus built-in high-entropy token detection.
- **Custom or synthetic rules (`--rules <file>`):** Pass any JSON object (`{"rule name": "regex"}`) to tailor rules for a repository or run self-tests with stand-in tokens (`skills/publish-safety-check/rules/synthetic-rules.json`).
- **Project blocklist (`.publish-blocklist`):** Optional line-oriented file with `#` comments, plain literals, or `regex:<pattern>` entries.

## Normalized Pass

In addition to raw line scanning, run a normalized pass on every line that:
- Strips zero-width and invisible format characters (`U+200B`, `U+200C`, `U+200D`, `U+2060`, `U+FEFF`, `U+00AD`).
- Folds case and collapses whitespace so split or obfuscated tokens, hosts, emails, paths, and blocklist terms are still caught.

## Usage

Run the bundled standard-library script (zero network calls, read-only):

```bash
# Scan using the bundled default rules file
python3 skills/publish-safety-check/scripts/publish_safety_check.py pr-body.md

# Scan using an explicit rules file and optional project blocklist
python3 skills/publish-safety-check/scripts/publish_safety_check.py \
  --rules skills/publish-safety-check/rules/synthetic-rules.json \
  --blocklist .publish-blocklist release-notes.md

# Read from stdin
python3 skills/publish-safety-check/scripts/publish_safety_check.py - < commit-msg.txt
```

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
# Plain lines match as literals (raw and normalized).
STANDIN-TERM-A
STANDIN-TERM-B

# Prefix regex: for regular expressions.
regex:STANDIN-CODE-\d{4}
```
