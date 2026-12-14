---
name: community-pulse
description: "Use when researching what people are discussing or shipping around a technical topic over the last 30 days across Reddit, Hacker News, and GitHub using a keyless, read-only standard-library scanner with local ranking."
domain: pm
---

# Community Pulse

Discover recent technical discussions, launches, and open-source activity for a topic over the last 1–30 days using a small, keyless, standard-library scanner.

*Credit: inspired by `mvanhorn/last30days-skill` (MIT). Implemented independently from scratch with no code copied.*

## Rules

1. Allow HTTPS requests only to www.reddit.com, hn.algolia.com, and api.github.com, refusing any other host or off-allowlist redirect.
2. Never read credential environment variables or token files, never send cookies or auth headers, and use only a generic User-Agent.
3. Rank results locally by points, upvotes, or stars, then comments and recency, with no model call or remote scoring.
4. Enforce a 15 s request timeout, at most 5 requests per source, under 2 minutes total, and stop a source immediately on HTTP 429 with no retry loop.
5. Fail closed on any failing source with a one-line notice and continue remaining sources without falling back to any other host.
6. Output one Markdown table per source with title, link, date, score, and comments, followed by a top themes line from simple keyword counts.

## Constraints

- **Python standard library only** (`urllib.request`, `json`, `datetime`): zero subprocess calls, zero package installs, zero setup steps, zero hooks, and zero local cache files.
- **Read-only output:** writes only to stdout, or to an explicit `--out <file>` path when requested by the user.
- **Window:** `--days` defaults to `30` (minimum `1`, maximum `30`).
- **Sources:** `--sources` accepts any subset of `reddit`, `hn`, `github` (default: all three).

## Usage

```bash
# Scan all three allowlisted sources over the last 30 days
python3 skills/community-pulse/scripts/community_pulse.py "agent skills" --days 30

# Scan specific sources and write output to a file
python3 skills/community-pulse/scripts/community_pulse.py "agent skills" --days 14 --sources hn,github --out pulse.md
```

## Output Shape

```markdown
## Hacker News (12)
| title | link | date | score | comments |
| --- | --- | --- | --- | --- |
| Building Reliable Agent Skills | https://news.ycombinator.com/item?id=12345 | 2026-12-02 | 412 | 188 |

## GitHub (10)
| title | link | date | score | comments |
| --- | --- | --- | --- | --- |
| example/agent-skills | https://github.com/example/agent-skills | 2026-12-05 | 350 | 24 |

top themes: skills (7), benchmarks (4), servers (4)
```
