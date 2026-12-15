---
name: community-pulse
description: "Use when researching recent open-source repositories, launches, or developer activity around a technical topic over the last 1-30 days."
domain: pm
---

# Community Pulse

Discover recent open-source repositories and developer activity for a technical topic over the last 1–30 days using a keyless, read-only Python standard-library scanner with local ranking.

*Credit: inspired by `mvanhorn/last30days-skill` (MIT). Implemented independently from scratch with no code copied.*

## Rules

1. Allow HTTPS requests only to api.github.com (public repository search, 10 unauthenticated search requests/minute), refusing any other host and refusing all HTTP redirects.
2. Never read credential environment variables or token files, never send cookies or auth headers, and use only a generic User-Agent.
3. Rank GitHub results locally by stars, then recency (UTC timestamp), with no model call or remote scoring; omit comment counts for keyless GitHub search (display n/a and never map open_issues_count to comments).
4. Enforce a 15 s end-to-end request timeout, a bounded response size cap, at most 5 requests per run, under 2 minutes total, and stop immediately on HTTP 429 with no retry loop (these deadlines bound the caller's wait; background socket open/read cleanup is cooperative via daemon threads and best-effort close, as Python stdlib provides no forced OS kill for an uninterruptible blocked open or read).
5. Fail closed on any failing or malformed source with a single-line unavailable notice, without falling back to any other host, and exit with status 1 when all enabled sources fail.
6. Output a Markdown table with inert text and validated links (title, link, date, score, comments, showing n/a for GitHub comments), followed by a top themes line from simple keyword counts.

## Constraints

- **Python standard library only** (`urllib.request`, `json`, `datetime`): zero subprocess calls, zero package installs, zero setup steps, zero hooks, and zero local cache files.
- **Enabled source:** only GitHub public repository search (`api.github.com`, 10 unauthenticated search requests/minute, at most 5 requests per run) is enabled.
- **Read-only output:** writes only to stdout, or to an explicit `--out <file>` path when requested by the user.
- **Window:** `--days` defaults to `30` (minimum `1`, maximum `30`); items are filtered against a bounded UTC timestamp window (`now - days` through `now` plus 5 minutes clock skew) before rendering `YYYY-MM-DD`.
- **Sources & limit:** `--sources` accepts only `github` (default: `github`); `--limit` must be a positive integer (`1`–`100`, default: `15`). Single-page GitHub search supplies at most 25 candidates per run even when `--limit` is higher.
- **Exit codes:** `0` when at least one source succeeds, `1` when all enabled sources fail (the single-line unavailable notice and `top themes: none` are still emitted), and `2` on CLI argument, validation, or file I/O errors.

## Usage

```bash
# Scan GitHub public repositories over the last 30 days
python3 skills/community-pulse/scripts/community_pulse.py "agent skills" --days 30

# Limit rows and write output to a file
python3 skills/community-pulse/scripts/community_pulse.py "agent skills" --days 14 --limit 10 --out pulse.md
```

## Output Shape

```markdown
## GitHub (2)
| title | link | date | score | comments |
| --- | --- | --- | --- | --- |
| example/agent-skills — Reusable agent skills and test sets | https://github.com/example/agent-skills | 2026-12-05 | 350 | n/a |
| example/mcp-bench — Benchmark suite for tool-calling agents | https://github.com/example/mcp-bench | 2026-12-02 | 210 | n/a |

top themes: example (2), agent (1), agent-skills (1), agents (1), benchmark (1)
```
