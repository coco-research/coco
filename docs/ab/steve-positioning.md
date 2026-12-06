# Positioning: Coco Super Intelligence (Entry A)

## One-line pitch

**Summon an advisory board of 519 world-class minds, right inside your AI coding session.** Then keep the skills and `/team` workflows that do the everyday work.

## Who it is for

- **Developers and technical leads who already work in an AI coding agent** (Claude Code, Cursor, Codex, VS Code and the other tools with an install adapter, 16 in all: [`adapters/INDEX.md`](../../adapters/INDEX.md)).
- **People who make calls that cross domains**: an API migration that is also a product, finance and go-to-market decision; a data flow that needs a privacy review; a launch plan that needs a pre-mortem. The board covers 13 departments, from Engineering and AI to Legal & IP, Risk & Compliance and Healthcare ([`docs/personas/INDEX.md`](../personas/INDEX.md)).
- **Teams that want repeatable workflows, not one-off prompts**: planning, building, fixing, reviewing and shipping with evidence gates (`/team`), phased projects whose state survives `/clear` (GSD in `.planning/`), and goals that persist across sessions (`/coco:goal`).

## The story, in the order the README tells it

1. **The board.** Ask a hard question. `/SI-Decide` routes it to the 1 to 4 departments it touches, seats a panel of 16 to 32 personas scored on domain fit, cell coverage and productive conflict, lets you approve the panel, and with `--debate` runs reaction rounds (at most 4) before a decision matrix with one recommendation and named dissent. Source: [`build_meta_commands.py`](../../systems/superintelligence/scripts/build_meta_commands.py), [`meta_select.py`](../../systems/superintelligence/scripts/meta_select.py).
2. **Daily use.** 239 skills and 389 commands (47 shipped plus 342 generated `/SI-*`), with `/team` as a product team in one command and GSD for multi-phase work ([`skills/INDEX.md`](../../skills/INDEX.md), [`commands/INDEX.md`](../../commands/INDEX.md)).
3. **How it runs.** Markdown and YAML installed into your tool. Files and state stay on your machine and your agent keeps its own model provider. No telemetry; one optional daily version check, off with `COCO_NO_UPDATE_CHECK=1` ([`bin/coco.js`](../../bin/coco.js)).

## Why it beats the alternatives

Only claims the repository supports.

| Instead of | Coco gives you | Where the repo shows it |
|---|---|---|
| One agent answering a hard question alone | A routed panel that is built to disagree: seats are scored partly on productive-conflict pairing, a tension pass adds an opposing lens when the panel leans one way, and the output names who dissents and why. A genuine split is reported as SPLIT, not forced into a winner. | `build_meta_commands.py` (ORCHESTRATE steps 7, 8 and 11; `VERBS["Decide"]`) |
| A one-off prompt or a hand-kept rules file | 239 maintained skills, each a folder with instructions, checks and templates, plus 15 cross-IDE rules, installed by one command. | `skills/INDEX.md`, `rules/`, `install.sh` |
| Work that disappears at `/clear` | Disk state: `.planning/` (GSD), `.goal.md` (`/coco:goal`), a project SQLite store (Brain) and a cross-tool thread (M0). | `systems/gsd/`, `commands/coco/goal.md`, `systems/brain/`, `systems/m0/` |
| "Done" claimed without proof | `/team` fixes and tests write an `EVIDENCE.md` with the gate command and its result; `/team:ship` runs verification gates before it opens a PR. | `commands/team/evidence.md`, `commands/team/ship.md` |
| Locking into one coding tool | One installer with 16 adapters, each measured by running it; a read-only stdio MCP server (`coco mcp`) for any MCP client. | `adapters/INDEX.md`, `docs/mcp.md` |
| A hosted service that sees your code | No telemetry and no hosted service; `/SI-*` commands are generated on your machine; board routing uses a local embedding server or keyword matching. | `bin/coco.js`, `scripts/generate-si-commands.sh`, `meta_select.py` |

## What we do not claim

- The personas are AI simulations based on public records, not the people named, and not their views or endorsement ([`DISCLAIMER.md`](../../systems/superintelligence/DISCLAIMER.md), [`TAKEDOWN.md`](../personas/TAKEDOWN.md)).
- The persona quality gate is advisory; it checks that stances are cited, not that quotations are authentic.
- Routing accuracy is measured and below its own 0.75 target (`evals/routing/runs/`).
- No install-time promise, no user counts, no testimonials: the repository has no data for them.

## Demo plan (real runs only)

**Already in the repo, labelled as real:**

| Asset | What it shows | Provenance |
|---|---|---|
| `docs/readme/si-decide-light.png`, `si-decide-dark.png` | `/SI-Decide` on a REST-to-GraphQL question: 16 seated, 5 departments, 3 rounds, conditional no, two named dissenters | Real run, Claude Sonnet 5.5, 30 Sep 2026, US$0.41; names replaced by role archetypes; trimmed. Full text: `docs/readme/terminal/si-decide-full.md` |
| `docs/assets/dogfood-si.gif` | A local `meta_select.py` Stage-A routing run | Real run; the embedding server was offline, so it shows the keyword fallback |
| Verdict card in `docs/readme/frontdoor-hero-*.png` | Quotes the same 30 Sep run | Every phrase is from `si-decide-full.md` |

`assets/demo.gif` has no label or provenance in the repo, so the README does not use it.

**New recordings to make (exact commands; publish only real output):**

1. Install on a clean machine user: `cd ~ && npx cocosuperintelligence --yes`, then show the closing summary.
2. Board with an embedding server running (so routing is not the keyword fallback): start LM Studio or Ollama with `nomic-embed-text`, then `/SI-Decide "Should we migrate our database to pgvector?" --debate`.
3. One department: `/SI-GRC-Review "Check this customer onboarding flow for GDPR compliance"`.
4. Daily work: `/team:plan Build a CLI for AWS cost monitoring`, then `/team:fix` on a real failing test, showing the `EVIDENCE.md` it writes.
5. MCP: `npx -y cocosuperintelligence mcp` from an MCP client, calling `coco_board`.

Each recording keeps the model, date and cost, replaces real names with role archetypes, and states any fallback the run took.
