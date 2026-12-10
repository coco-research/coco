<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/hero-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/readme/hero-light.png">
  <img src="docs/readme/hero-dark.png" alt="Coco Super Intelligence: summon an advisory board of expert personas inside your AI coding tool" width="100%">
</picture>

# Coco Super Intelligence

### Summon an advisory board of 519 expert personas

**Convene a conflict-routed expert board inside your coding session — then execute the verdict with repeatable skills, verification-gated `/team` pipelines, and disk-persistent memory.** The full repository holds 519 personas across 13 departments, **239 skills**[^installed] and **389 commands** in the full catalog (coco 2.7.0, 2026-12-09), wired into Claude Code, Cursor, Codex, and other AI coding tools through **16 install adapters** and a zero-dependency local MCP server (`coco mcp`), with config writers or setup snippets for **19 coding tools**. <!-- x-release-please-version-date -->

[![Personas](https://img.shields.io/badge/personas-519-2f4bff?labelColor=0b1021&style=flat-square)](docs/personas/INDEX.md)
[![Skills](https://img.shields.io/badge/skills-239-2f4bff?labelColor=0b1021&style=flat-square)](skills/INDEX.md)
[![Commands](https://img.shields.io/badge/commands-389-2f4bff?labelColor=0b1021&style=flat-square)](commands/INDEX.md)
[![License: Apache-2.0 core](https://img.shields.io/badge/license-Apache--2.0%20core-3b4254?labelColor=0b1021&style=flat-square)](LICENSE)
[![Version](https://img.shields.io/github/v/release/coco-research/coco?label=version&labelColor=0b1021&color=3b4254&style=flat-square)](https://github.com/coco-research/coco/releases)
[![npm](https://img.shields.io/npm/v/cocosuperintelligence?labelColor=0b1021&color=3b4254&style=flat-square)](https://www.npmjs.com/package/cocosuperintelligence)
[![CI](https://img.shields.io/github/actions/workflow/status/coco-research/coco/ci.yml?branch=main&style=flat-square&label=CI&labelColor=0b1021)](https://github.com/coco-research/coco/actions/workflows/ci.yml)

<br>

**[Quick Start](#quick-start)** &nbsp;·&nbsp; **[See It Debate](#see-it-run)** &nbsp;·&nbsp; **[The Board](#the-board)** &nbsp;·&nbsp; **[How It Works](#how-it-works)** &nbsp;·&nbsp; **[Workflows](#workflows)** &nbsp;·&nbsp; **[Skills](skills/INDEX.md)** &nbsp;·&nbsp; **[Commands](commands/INDEX.md)** &nbsp;·&nbsp; **[Systems](systems/INDEX.md)** &nbsp;·&nbsp; **[Personas](docs/personas/INDEX.md)** &nbsp;·&nbsp; **[Docs](docs/INDEX.md)**

<sub><a href="LICENSE">Apache-2.0</a> core · <a href="systems/superintelligence/LICENSE">proprietary Super Intelligence</a> · Coco's files and state stay on your machine, and your agent keeps its own model provider · no telemetry, no hosted service (optional once-a-day GitHub version check, turn it off with <code>COCO_NO_UPDATE_CHECK=1</code>)</sub>

</div>

---

<a id="install"></a>
<a id="quick-start"></a>

## Quick Start

Install the latest pinned release (`v2.7.0`) into `./coco`, wire it into your coding tool, and convene your first board or gated delivery run: <!-- x-release-please-version -->

```bash
# 1. Install pinned release into ./coco and wire into your coding tool
npx cocosuperintelligence

# 2. Convene a conflict-routed advisory board right inside your session
/SI-Decide --debate "Should a 10-person startup move its public REST API to GraphQL this quarter?"

# 3. Hand the decision to a 4-layer /team squad or phased GSD project
/team:plan Build a CLI for AWS cost monitoring
```

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/local-first-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/readme/local-first-light.png">
  <img src="docs/readme/local-first-dark.png" alt="Three steps: install once with npx cocosuperintelligence; convene the board with /SI-Decide --debate; ship and persist with /team:ship, GSD, Brain and M0." width="100%">
</picture>

Measured on `main`, a default Claude Code install delivers 201 of the 239 skills (the rest are the opt-in security pack and Cursor-only skills), 389 commands and 41 agents ([`docs/delivered-counts.json`](docs/delivered-counts.json)). Prerequisites: `git`, `bash`, Node.js 14+ (for `npx`), and `python3` (generates `/SI-*` commands locally). Full per-adapter matrix: [`docs/install.md`](docs/install.md) · [`adapters/INDEX.md`](adapters/INDEX.md).

<details>
<summary><strong>Install paths, install safeguards, updates, and uninstall</strong></summary>

<br>

- **Install safeguards:** Every adapter supports `--dry-run`. On Claude Code, `install.sh` plans every edit before writing, takes an exclusive `flock` lock outside the target, rolls back on error, checks only whether org-managed settings files exist (it does not read their contents), and leaves your existing skill, command and agent files and links in place. It will not modify `settings.json`, `settings.local.json` or `.credentials.json`. It does add a marked rules block to `~/.claude/CLAUDE.md` and keeps a `CLAUDE.md.coco-bak` copy; `--uninstall` removes the block and keeps your edits.
- **Interactive pack picker:** In a terminal, `npx cocosuperintelligence` lists the default packs (`core`, `gsd`, `brain`, `cognee`, `hyperframes`, `si`, `m0` ticked; `reverse-skill` unticked) and asks one `[Y/n]`. Pass `--packs gsd,brain` for a subset, `--all` for everything, `--yes` for non-interactive defaults, `--core-only` to skip bundles, or `--uninstall --packs gsd` to remove one pack cleanly.
- **From a git clone (newest `main`):**
  ```bash
  git clone https://github.com/coco-research/coco.git ~/coco && bash ~/coco/install.sh
  ```
  Auto-detects your editor. Override with `--adapter cursor` (16 adapters), narrow bundles with `--systems gsd,brain`, or opt into the curated security pack with `--systems reverse-skill`.
- **Remote bootstrap (clones the pinned release tag, prints the commit hash, and asks `[y/N]` before installing):**
  ```bash
  bash <(curl -fsSL https://raw.githubusercontent.com/coco-research/coco/main/bin/coco-bootstrap.sh)
  ```
- **Update:** `npx cocosuperintelligence@latest update` checks out the latest `vX.Y.Z` tag (refusing to overwrite local uncommitted work); a git clone updates via `git pull --ff-only && bash install.sh`. The CLI checks GitHub for a newer version at most once a day and caches the result in `~/.coco/.update-check.json`; `bash scripts/check-update.sh` runs a `git fetch` each time you run it. Neither sends telemetry, and `COCO_NO_UPDATE_CHECK=1` turns both off.
- **Uninstall:** `npx cocosuperintelligence uninstall` or an exact-prefix sweep removes only symlinks pointing inside this clone. Run from the clone root:
  ```bash
  CLONE="$(pwd)"
  find ~/.claude ~/.cursor ~/.grok ~/.copilot -type l -lname "${CLONE}/*" -delete
  for app in "Code" "Code - Insiders" "VSCodium" "VSCodium - Insiders"; do for base in "$HOME/Library/Application Support" "${XDG_CONFIG_HOME:-$HOME/.config}"; do [ -d "$base/$app/User" ] && find "$base/$app/User" -type l -lname "${CLONE}/*" -delete; done; done
  ```
  Hermes profiles live under `~/.hermes/profiles`; use the same `"${CLONE}/*"` prefix there. On Claude Code, `bash install.sh --uninstall` uses `.coco/manifest.jsonl` with SHA-256 checks so edited user files are preserved.

</details>

---

<a id="see-it-run"></a>

## See It Debate

One model answering a high-stakes architecture or strategy question averages away the disagreement. `/SI-Decide --debate` seats opposing domain specialists, forces them to react to each other along declared conflict pairs, flags extrapolated claims inline, and keeps named dissent visible in the verdict.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/si-decide-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/readme/si-decide-light.png">
  <img src="docs/readme/si-decide-light.png" width="100%" alt="Terminal capture of /SI-Decide: Should a 10-person startup move its public REST API to GraphQL this quarter? Sixteen personas, shown as role archetypes from five departments, give positions, react in rounds, and return a conditional no with two named dissenters.">
</picture>

*An illustration built from a real `/SI-Decide` run (Claude Sonnet 5.5, 30 September 2026). Persona names are replaced with role archetypes and the output is trimmed for length; no other words are changed. Full transcript: [`docs/readme/terminal/si-decide-full.md`](docs/readme/terminal/si-decide-full.md). Notice what it admits: the embedding router was offline, so it fell back to keywords, and stances applied beyond their source are marked extrapolated. Personas are modeled on the public writing of named experts and are not those people's views or endorsement — see [`systems/superintelligence/DISCLAIMER.md`](systems/superintelligence/DISCLAIMER.md) and [`docs/personas/TAKEDOWN.md`](docs/personas/TAKEDOWN.md).*

<details>
<summary><strong>Real local Stage-A routing capture (<code>meta_select.py</code>)</strong></summary>

<br>

<img src="docs/assets/dogfood-si.gif" width="720" alt="Terminal recording of a local meta_select.py Stage-A run. The embedding endpoint was unavailable, so routing takes the keyword-fallback path.">

*A real meta_select.py Stage-A run on macOS. The local embedding endpoint was unavailable (Connection refused), so this recording shows the keyword-fallback path (method: keyword, degraded: true), not embed cosine.*

</details>

---

## What Coco Is (and Isn't)

**Coco is not a new model, a cloud SaaS, or a replacement IDE.** It is an installable operating layer — Markdown skills, YAML persona registries, deterministic verification scripts, and a zero-dependency local stdio MCP server — that plugs directly into the AI coding tool you already run.

| What stays yours | What Coco adds on your machine |
|---|---|
| **Your agent & model provider** — Claude Code, Cursor, Codex, VS Code, or another MCP host keeps running its own models and privacy policy. | **Advisory boards on demand** — 519 personas modeled on public writing, routed by declared conflict into structured debate with named dissent. |
| **Your files & git history** — Coco adds no telemetry and no hosted service. On Claude Code the installer leaves your existing skill, command and agent files in place and does not touch `settings.json`, `settings.local.json` or `.credentials.json`; it adds a marked block to `~/.claude/CLAUDE.md` and keeps a `.coco-bak` copy. | **Gated shipping & memory** — 201 skills on a default install (239 in the repository), 4-layer `/team` pipelines with 7 mechanical gates, GSD phases, Brain & M0 local SQLite. |

---

<a id="the-board"></a>
<a id="personas"></a>

## The Board — Super Intelligence

When a decision spans domains, Coco seats a cross-team board of 519 personas, each modeled on the public writing of a named expert, answering from cited public stances, and returns one pick plus named dissent. They are not those people's views or endorsement. See [`systems/superintelligence/DISCLAIMER.md`](systems/superintelligence/DISCLAIMER.md) and [`docs/personas/TAKEDOWN.md`](docs/personas/TAKEDOWN.md).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/board-strip-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/readme/board-strip-light.png">
  <img src="docs/readme/board-strip-dark.png" alt="The Super Intelligence Advisory Board: the 13 departments, their cells and /SI-* command prefixes." width="100%">
</picture>

Persona output is advisory. It is not legal, compliance, medical, financial or investment advice, and it does not certify compliance with any standard.

```bash
/SI-Decide "Should we migrate our database to pgvector?"
/SI-AI-Decide "Which embedding model should we use for semantic search over our documents?"
/SI-Eng-Pre-Mortem "Review our zero-downtime cache migration strategy"
/SI-GRC-Review "Review this customer onboarding flow for data-protection risks"
```

**519 expert personas**, organized across 13 specialized departments:

| Department | Experts | Focus |
|---|---:|---|
| **Engineering** | 72 | Software architecture, cloud systems, systems coding, compilers, infrastructure |
| **AI** | 59 | Neural-network research, LLM optimization, safety, alignment, vector databases |
| **Product & Design** | 56 | Design systems, UX, product strategy, growth loops |
| **Finance** | 47 | Valuation, corporate finance, macro modeling, fintech infrastructure |
| **Trading** | 46 | Quant analysis, market microstructure, derivatives pricing, crypto liquidity |
| **Climate & Energy** | 34 | Decarbonization policy, clean-energy economics, carbon markets, circular economy |
| **Legal & IP** | 33 | Privacy law, antitrust, patent and copyright policy, digital rights |
| **Risk & Compliance (GRC)** | 30 | Personas that cover topics such as GDPR, HIPAA and SOC 2, plus security auditing and international regulation |
| **Strategy** | 30 | Platform economics, business models, competitive analysis |
| **Data & Analytics** | 30 | Data engineering, pipeline optimization, predictive modeling |
| **Healthcare & Life Sciences** | 30 | Health economics, genomics, clinical medicine, public health policy |
| **Education & EdTech** | 29 | Learning science, curriculum design, education policy, assessment |
| **Sales / GTM / Marketing** | 23 | Product-market fit, sales ops, growth marketing, enterprise GTM |

Persona output is advisory. It is not legal, compliance, medical, financial or investment advice, and it does not certify compliance with any standard.

Seven people are seated in two departments, so the table counts 519 profiles for 512 people.

Browse every department, cell count, command prefix, and roster link at [`docs/personas/INDEX.md`](docs/personas/INDEX.md).

### How the board is built to disagree

- **98 expertise cells & 2,497 stances with source links:** Routing targets narrow sub-domains in [`systems/superintelligence/registry.json`](systems/superintelligence/registry.json) instead of dumping every persona into context. Across the 519 persona files, 2,497 of 2,516 recorded `public_stances` (99.2%) carry an `http(s)` `evidence_url`.
- **Two-stage routing (`meta_select.py`):** Stage A embeds your prompt locally via LM Studio (`:1234`) or Ollama (`:11434`), refuses non-loopback hosts unless you set `COCO_EMBED_ALLOW_REMOTE=1`, and falls back to keyword matching when no embedding server answers. Stage B seats 16–32 personas proportionally using `0.40` domain fit + `0.30` cell coverage + `0.30` productive conflict across **941 declared `productive_conflict_with` links**.
- **Conflict-pair debate (`--debate` / `--debate=full`):** Rather than all-to-all chatter, personas react only along declared conflict pairs and directed questions (up to 4 rounds), tracking stance changes (`held`, `sharpened`, `updated`, `conceded`, `hardened`) and reporting an explicit `SPLIT` with falsifiable criteria when consensus would be fake.
- **Inline grounding & takedown policy:** The `/SI-*` prompts tell the model to mark uncited claims `[extrapolated]` inline and to warn when more than 25% of claims are extrapolated. Any public figure can request removal or correction via [`docs/personas/TAKEDOWN.md`](docs/personas/TAKEDOWN.md); the persona is removed from `main` within 10 working days, and an opt-out list of SHA-256 name hashes ([`docs/personas/optout.sha256`](docs/personas/optout.sha256)) keeps removed names from being re-added.

<details>
<summary><strong>How the roster is compiled, validated, and benchmarked</strong></summary>

<br>

The 519-persona roster was compiled with a multi-tier workflow across local Qwen (via LM Studio), a hosted small model, Gemini Flash, and Claude research agents (which proved the quality winner for resolving cited public sources). Personas are checked by an advisory validation gate (`validate_persona.py`) requiring all frontmatter fields, at least 4 live non-404 URLs, an `evidence_url` on every `public_stance`, at least 2 recent signals within 12 months (or 2 persistent signals for historical archetypes), and valid `pairs_well_with` / `productive_conflict_with` slugs. Two limits are stated plainly: the gate checks that a stance is *cited*, not that a quotation is authentic, and `home_team` is checked for presence rather than membership; a `NEEDS-TOPUP` verdict is advisory and does not filter runtime panel selection.

Routing measured once on the held-out descriptions split (104 labelled prompts, `nomic-embed-text`): top-1 accuracy increased from 0.596 to 0.712 (62 to 74 of 104), top-4 recall from 0.663 to 0.798, and keyword matching from 0.490 to 0.510 (paired: 14 fixed, 2 broken; one-sided bootstrap `p = 0.0008` over 10,000 resamples with seed 0; sign test `p = 0.0021`); the 0.75 target is not met yet. On the 120-prompt development split (12 departments, tuned descriptions), `nomic-embed-text` top-1 went from 0.642 to 0.917 and keyword matching from 0.142 to 0.750 ([`evals/routing/runs/`](evals/routing/runs/)).

</details>

---

<a id="how-it-works"></a>

## How It Works

### Architecture: from coding agent to disk-persistent state

```mermaid
flowchart LR
    A["Coding agent<br/>(Claude Code, Cursor, Codex,<br/>16 adapters &amp; 19 MCP harnesses)"] --> B["Routed expert panel<br/>(meta_select.py +<br/>registry.json)"]
    B --> C["Deliberation &amp; decision<br/>(16–32 seated personas,<br/>--debate conflict rounds)"]
    C --> D["Skills &amp; commands<br/>(239 skills, /team 4-layer +<br/>7 gates, 389 commands)"]
    D --> E["Disk-persistent state<br/>(.planning/, .goal.md, .arch/,<br/>Brain &amp; M0 SQLite)"]
    E -.->|"Survives /clear"| A
```

### `/SI-Decide` panel & debate flow

```mermaid
flowchart LR
    Q["Question<br/>(/SI-Decide prompt)"] --> R["Stage A: Team routing<br/>(meta_select.py:<br/>local embed or keyword)"]
    R --> P["Stage B: Persona seating<br/>(16–32 seats: 0.40 domain,<br/>0.30 cells, 0.30 conflict)"]
    P --> D["Conflict-pair debate<br/>(--debate, cap 4 rounds,<br/>stance tracking)"]
    D --> M["Decision matrix<br/>(verdict or SPLIT, cited stances,<br/>[extrapolated] check, dissent)"]
```

You type a question. The orchestrator scores 519 personas across 13 departments on domain fit, cell coverage, and productive conflict, then seats 16-32. Each seated persona is modeled on the public writing of a named expert, answers from cited public stances, and is not that person's views or endorsement. `--debate` adds reaction rounds before the tally, and a stance check flags anything that does not trace to a source.

Deep dives: [`docs/architecture.md`](docs/architecture.md) · [`systems/superintelligence/META-ORCHESTRATOR-DESIGN.md`](systems/superintelligence/META-ORCHESTRATOR-DESIGN.md) · [`adapters/INDEX.md`](adapters/INDEX.md).

---

<a id="workflows"></a>

## Day-to-Day Workflows

Start with an advisory board when a decision has real tradeoffs — then hand off to skills, `/team` squads, and phased execution to ship with receipts.

| Goal | What to run | What happens |
|---|---|---|
| **Pressure-test a hard call** | `/SI-Decide --debate "Should we migrate our database to pgvector?"` | `/SI-Decide` seats 16-32 of 519 personas across 13 departments. Add `--debate` for reacting rounds and named dissent. |
| **Ship with 7 hard gates** | `/team:ship Build a CLI for AWS cost monitoring` | Runs 6 build stages (1 plan approval gate) + 7 mechanical verification gates (TDD red-green, clean-checkout re-run, PR claim audit); `install.sh --workflow` adds 4 Node hooks whose receipts the gates check. |
| **Run multi-phase projects** | `/gsd-new-project` → `/gsd-plan-phase` → `/gsd-execute-phase` | Tracks milestones, phase plans, and verification in `.planning/` across isolated workstreams so work survives `/clear`. |
| **Draft PRDs & ops docs** | `"Use prd-generator to write a PRD"` · `/pmstudio` | Produces 13-section PRDs, 16-document project scaffolds, 11-slide ARB decks, DR plans, and HTML IRPs. |
| **Delete AI bloat & bugs** | `"Run ponytail-review and code-verification on my diff"` | Cuts speculative abstractions (`ponytail`), mechanically checks 7 recurring AI bug classes (TDZ, mock leaks, dead exports), and strips AI prose tells (`humanizer`). |
| **Pin architecture & catch drift** | `/team:arch build` · `/team:arch check` | Maps components to real paths in `.arch/index.json` pinned to a git commit; checks structural drift with zero model calls. |
| **Hold goals & bounded loops** | `/coco:goal` · `"Run coco-loop"` | Persists objectives in `.goal.md` across `/clear`, or runs a constitution-bound, propose-only active-work loop in a worktree. |
| **Improve skills with stats** | `/coco:improve` · `coco suggest-skills --draft` | Runs scored single-skill improvement rounds with held-out overfitting checks (`evals/skills/`), or mines local logs for repeated workflows. |
| **Add Coco's MCP server to a client** | `npx cocosuperintelligence connect cursor --write` · `coco mcp` | Serves boards, personas, skills, and commands read-only over local stdio, with config writers or setup snippets for 19 coding tools ([`docs/mcp.md`](docs/mcp.md)). |

Full recipes & walkthroughs: [`docs/getting-started.md`](docs/getting-started.md) · [`docs/guides/cookbook.md`](docs/guides/cookbook.md).

---

<a id="skills"></a>

## Skills

Coco ships **239 skills** (87 core + 152 across bundles)[^installed]. Each skill is a structured folder with a `SKILL.md` procedure, verification checks, scripts, and templates — not a one-line prompt. Browse all 239 skills at [`skills/INDEX.md`](skills/INDEX.md).

| Area | Standout skills | What they solve |
|---|---|---|
| **Anti-overengineering & verification** | `ponytail` (6-skill suite), `code-verification`, `arch-index`, `verification-before-completion`, `test-driven-development`, `systematic-debugging`, `generate-tests` | Cut unnecessary abstractions (`ponytail-review`, `ponytail-audit`, `ponytail-debt`), catch 7 AI-specific bug classes (TDZ, export mismatch, mock leakage), and pin `.arch/index.json` against structural drift. |
| **Planning & multi-agent orchestration** | `brainstorming`, `writing-plans`, `spec-driven-development`, `subagent-driven-development`, `dispatching-parallel-agents`, `using-git-worktrees`, `workflow-routing`, `ultra-think` | Structure requirements before coding, isolate parallel branches, and route work between Superpowers and GSD. |
| **Product & 16-doc PM Studio** | `prd-generator`, `project-docs`, `pmstudio`, `arb-review`, `dr-plan`, `irp`, `recovery-plan`, `nfr-tracker`, `doc-sync`, `stakeholder-comms`, `change-log`, `meeting-notes` | Turn one PRD into an ops document set: 11-slide ARB deck, RTO/RPO DR plan, HTML IRP, readiness tracker, and drift-synced docs. |
| **Design, visual explainers & video** | `design-taste-frontend`, `ui-ux-pro-max`, `frontend-design`, `tailwind-patterns`, `visual-explainer`, `coco-diagram`, `coco-ads`, `clone-website`, `scroll-world`, `officecli` | Enforce crisp design systems (iOS Liquid Glass, Tailwind v4, a11y), generate interactive HTML diagrams & slides, edit `.docx`/`.xlsx`/`.pptx` with visual render checks, and render local launch videos via HyperFrames. |
| **AI systems, power tools & autonomy** | `ai-product`, `openai-agents`, `openai-api`, `cli-anything`, `browser-automation`, `context-budget`, `context-degradation`, `maker-mdap`, `goal`, `coco-loop`, `humanizer` | Wrap any CLI into a `--json` agent skill, drive Playwright/iOS Simulator via `@e` refs, audit token overhead, govern propose-only loops, and strip robotic prose. |

<details>
<summary><strong>Full catalog — every one of the 239 skills</strong></summary>

<br>

**Core skills (87)**

`agent-lightning` · `agent-self-eval` · `ai-marketing-videos` · `ai-product` · `api-design-principles` · `arb-review` · `arch-index` · `axiom-liquid-glass` · `brainstorming` · `browser-automation` · `c4-architecture` · `change-log` · `cli-anything` · `clone-website` · `coco` · `coco-ads` · `coco-cli` · `coco-diagram` · `coco-loop` · `coco-ship` · `code-verification` · `context-budget` · `context-degradation` · `design-taste-frontend` · `dispatching-parallel-agents` · `doc-sync` · `dr-plan` · `executing-plans` · `expo-api-routes` · `find-skills` · `finishing-a-development-branch` · `frontend-design` · `generate-tests` · `goal` · `humanizer` · `interview-me` · `irp` · `journey-map` · `karpathy-guidelines` · `local-llm` · `maker-mdap` · `media-memory` · `meeting-notes` · `memory-systems` · `nfr-tracker` · `officecli` · `openai-agents` · `openai-api` · `openai-apps-mcp` · `openai-whisper` · `pmstudio` · `ponytail` · `ponytail-audit` · `ponytail-debt` · `ponytail-gain` · `ponytail-help` · `ponytail-review` · `prd-generator` · `prd-mastery` · `project-docs` · `receiving-code-review` · `recovery-plan` · `redesign-existing-projects` · `requesting-code-review` · `scroll-world` · `skill-creator` · `skill-evolution` · `spec-driven-development` · `stakeholder-comms` · `subagent-driven-development` · `swiftui-liquid-glass` · `systematic-debugging` · `tailwind-patterns` · `task-prd-creator` · `test-driven-development` · `ui-ux-pro-max` · `ultra-think` · `using-git-worktrees` · `using-superpowers` · `vercel-react-best-practices` · `verification-before-completion` · `visual-explainer` · `voice-ai` · `web-design-guidelines` · `workflow-routing` · `writing-plans` · `writing-skills`

**GSD bundle (68)** — phased project-orchestration lifecycle (`gsd-new-project`, `gsd-plan-phase`, `gsd-execute-phase`, `gsd-verify-work`, `gsd-autonomous`, `gsd-debug`, `gsd-ui-phase`, `gsd-secure-phase`, `gsd-workstreams`, `gsd-forensics`, `gsd-milestone-summary`, `gsd-map-codebase`, `gsd-profile-user`, and 55 more in [`systems/gsd/skills/`](systems/gsd/skills/)).

**HyperFrames bundle (20)** — `embedded-captions` · `faceless-explainer` · `figma` · `general-video` · `hyperframes` · `hyperframes-animation` · `hyperframes-cli` · `hyperframes-core` · `hyperframes-creative` · `hyperframes-keyframes` · `hyperframes-registry` · `media-use` · `motion-graphics` · `music-to-video` · `pr-to-video` · `product-launch-video` · `remotion-to-hyperframes` · `slideshow` · `talking-head-recut` · `website-to-video`.

**Super Intelligence bundle (13)** — one orchestration skill per department (`ai`, `engineering`, `product-design`, `finance`, `trading`, `risk-compliance`, `strategy`, `data-analytics`, `gtm`, `climate-energy`, `education-edtech`, `healthcare-life-sciences`, `legal-ip`).

**Brain bundle (6)** — `brain` · `brain-init` · `brain-rescan` · `brain-update` · `brain-export` · `brain-wiki`.

**M0 bundle (4)** — `m0` · `m0-handoff` · `m0-recall` · `m0-remember`.

**Cognee bundle (3)** — `cognee` · `cognee-recall` · `cognee-store`.

**Not installed by default (38)** — the opt-in `reverse-skill` security pack (33 reverse-engineering and security-testing skills, installed only with `--systems reverse-skill` and curated to remove upstream autostart/obedience tooling; see [`systems/reverse-skill/`](systems/reverse-skill/)) plus 5 Cursor-only skills (`create-rule` · `create-skill` · `create-subagent` · `migrate-to-skills` · `update-cursor-settings`).

*Plus two core support directories under `skills/`: `skills/team-gate/` (4 Node hooks, registered only with `install.sh --workflow`, and 14 verification scripts behind `/team:ship`) and `skills/impeccable/` (vendored UI reference guides).*

</details>

---

<a id="commands"></a>

## Commands & `/team` Pipelines

Coco delivers **389 customer-facing slash commands** on a default install: **47 shipped commands** across 8 namespaces ([`commands/INDEX.md`](commands/INDEX.md)) plus **342 generated `/SI-*` commands** built locally at install time.

### `/team` — 4-layer squads with receipts, not vibes (core, no flag needed)

`/team` orchestrates **37 schema-validated specialist roles** (`systems/team/roles.yaml`, hardened with `agents/PROMPT-DEFENSE.md`) across four strict layers — **L1 Research → L2 Sharded Execution → L3 Non-Clone Specialist Review → L4 Principal Synthesis**. `/team:ship` enforces **6 build stages** (with 1 human plan-approval gate) followed by **7 hard verification gates** (`skills/team-gate/`): CI env parity, test execution where any skip is `UNVERIFIED`, worktree TDD red-green proof (`prove_red.py`), measured branch coverage, blind clean-checkout re-verification (`verify_independent.py`), `[E<n>]` PR claim-to-evidence auditing, and commit-pinned `.arch/index.json` conformance — backed by 4 fail-closed Node hooks. Optional `--workflow` also enables `coco-gate`, an OpenSSH `-Y` cryptographic sign-off gate for `prd → arch → plan`. Design adapted from [lak7/devildev](https://github.com/lak7/devildev) (Apache-2.0); no upstream code was copied ([`CREDITS.md`](CREDITS.md)).

| Command | Purpose |
|---|---|
| `/team` | Auto-route a request to the right 4-layer squad pipeline (`research`, `develop`, `review`, `verify`, `document`, `ship`). |
| `/team:plan` | Produce a sequenced roadmap, phase breakdown, and GSD-compatible implementation plan. |
| `/team:think` · `/team:research` | Explore architecture options with cited multi-angle research before committing. |
| `/team:develop` · `/team:fix` · `/team:test` | Build via non-overlapping file shards, commit failing regression tests before fixes, and capture `EVIDENCE.md`. |
| `/team:review` · `/team:verify` | Run 3–5 distinct specialist lenses with cross-review, or re-run gates from a clean checkout against the spec. |
| `/team:ship` | Run all 6 build stages + 7 hard verification gates + PR body claim check end-to-end. |

### Complete command surface (`389` total)

| Namespace | Count | Highlights | Purpose |
|---|---:|---|---|
| `/SI-*` (generated) | 342 | `/SI`, `/SI-Orchestrate`, 15 cross-team verbs (`/SI-Decide`, `/SI-Tradeoff`, `/SI-Pre-Mortem`, `/SI-Stress-Test`, …), and 25 per-team commands × 13 teams | Cross-team and single-department advisory boards, identity verbs (`-Ask`, `-Huddle`, `-Meeting`, `-Read`), and `--debate` rounds. |
| `team` | 21 | Core 10 above + `/team:arch`, `/team:architecture`, `/team:communicate`, `/team:document`, `/team:evidence`, `/team:feedback`, `/team:present`, `/team:reanalyse`, `/team:roles`, `/team:scrape`, `/team:toolkit` | Full 4-layer delivery, architecture drift checks, evidence protocol, decks, PRDs, and compounding team feedback. |
| `coco` | 2 | `/coco:goal`, `/coco:improve` | Persistent `.goal.md` objectives and scored single-skill improvement rounds with held-out overfitting checks. |
| `eng` | 3 | `/eng:anti-pattern`, `/eng:local-llm`, `/eng:maker-mdap` | Swallowed-error auditing, local LM Studio / `mlx-dspark` ops, and MAKER/MDAP voting decomposition. |
| `util` | 9 | `/util:architecture-review`, `/util:context-budget`, `/util:create-architecture-documentation`, `/util:learning-{evolve,promote,status}`, `/util:refactor-code`, `/util:self-eval`, `/util:ss` | Architecture & token audits, C4/arc42 docgen, local instinct evolution, behavior-preserving refactors, and self-eval. |
| `design` · `pm` · `officecli` | 3 | `/design:mermaid`, `/pm:sync-init`, `/officecli` | SVG/HTML/ASCII Mermaid diagrams, scheduled doc-sync setup, and `.docx`/`.xlsx`/`.pptx` visual editing. |
| `email` | 9 | `/email`, `/email:read`, `/email:reply`, `/email:save`, `/email:search`, `/email:summary`, `/email:thread`, `/email:today`, `/email:unread` | Local macOS Outlook mail reading, triage, summaries, and draft replies. |

<details>
<summary><strong>Full <code>/SI-*</code> verb list and 13 team prefixes</strong></summary>

<br>

- **15 action verbs** (cross-team `/SI-<Verb>` and per-team `/SI-<Team>-<Verb>`): `Analyse`, `Decide`, `Review`, `Re-Analyse`, `Pre-Mortem`, `Post-Mortem`, `Full-Cycle`, `Tradeoff`, `Plan`, `Design`, `Vote`, `Debug`, `Stress-Test`, `Defend`, `Roast`.
- **Per-team extras (10 per team):** `<prefix>` dispatcher, `-Orchestrate`, `-Ask`, `-Huddle`, `-Meeting`, `-Read`, `-Recruit`, `-Refresh`, `-Verify`, `-VoiceCheck`.
- **13 team prefixes:** `AI`, `Eng`, `PD`, `Fin`, `Trade`, `GRC`, `Strat`, `Data`, `GTM`, `Legal`, `Health`, `Edu`, `Climate`. Generated locally at install time from [`systems/superintelligence/registry.json`](systems/superintelligence/registry.json); nothing is uploaded.

</details>

---

<a id="system-bundles"></a>

## System Bundles, Subagents & Persistent State

Six bundles install by default (`--core-only` skips them; `--systems <list>` selects a subset; `reverse-skill` stays opt-in via `--systems reverse-skill`). Full inventory: [`systems/INDEX.md`](systems/INDEX.md).

1. **Super Intelligence.** The **519-persona advisory board** across 13 departments and 98 cells, generating **342 `/SI-*` commands** locally ([above](#the-board)).
2. **GSD.** **68 skills and 24 lifecycle agents** for milestone/phase execution on large codebases, persisting state in `.planning/` across isolated git workstreams ([`systems/gsd/README.md`](systems/gsd/README.md)).
3. **HyperFrames.** **20 skills** for HTML-to-MP4 video and motion compositions, vendored from HeyGen's `hyperframes` under Apache-2.0 ([`systems/hyperframes/README.md`](systems/hyperframes/README.md)).
4. **Brain.** **6 skills** backed by a per-project local SQLite database (`project_brain.db`) tracking entities, decisions, tasks, and wiki pages ([`systems/brain/README.md`](systems/brain/README.md)).
5. **M0.** **4 skills** for a cross-tool operational memory thread in one local SQLite file (`~/.local/share/coco-m0/thread.db`, Python standard library only) so handoffs survive editor switches ([`systems/m0/README.md`](systems/m0/README.md)).
6. **Cognee.** **3 skills** for a local Cognee knowledge graph (`localhost:8000`), falling back cleanly to Brain when no Cognee server is running ([`systems/cognee/README.md`](systems/cognee/README.md)).

- **41 Subagents (`17` core + `24` GSD):** Specialist reviewers, architects, database/data engineers, test guardians, security/UI auditors, and doc verifiers — with native core agents and all 37 `/team` roles protected by [`agents/PROMPT-DEFENSE.md`](agents/PROMPT-DEFENSE.md) ([`agents/INDEX.md`](agents/INDEX.md)).
- **15 Cross-IDE Rules, 3 Workflows, Templates & Examples:** Always-on and glob-scoped rules in [`rules/`](rules/), multi-step pipelines in [`workflows/`](workflows/), memory starters in [`templates/`](templates/), and worked walkthroughs in [`examples/`](examples/).

---

<a id="mcp-and-adapters"></a>

## MCP Server (`coco mcp`) & 16 Install Adapters

Use Coco natively via symlinks/rules in your editor, or add its local MCP server to an MCP-capable client over stdio. The server has no third-party npm dependencies, its code makes no network calls and writes no files, and it reads only allowlisted Coco files ([`docs/mcp.md`](docs/mcp.md)). The `npx -y` form downloads the package from npm on first use.

| Surface | Coverage | Key capabilities |
|---|---|---|
| **Local stdio MCP (`coco mcp`)** | **4 read-only tools** + `coco://` resources + `/SI-*` prompts | `coco_board` (conflict-balanced panel + 4-round debate protocol), `coco_persona`, `coco_search`, `coco_skill`, `coco://skill/{name}`, `coco://persona/{dept}/{name}`. |
| **Config writer (`coco connect`)** | **19 coding tools** (`data/connectors.json`) | Writes the MCP entry into the tool's config file through a temp file and keeps a `.bak` of the original, for Claude Code, Claude Desktop, Codex, Cursor, VS Code, Copilot CLI, Gemini CLI, Cline, Zed and others listed in the file, plus setup snippets for Continue, Goose, Aider, Hermes, and Pi Desktop. |
| **Native install adapters (`install.sh`)** | **16 adapters** ([`adapters/INDEX.md`](adapters/INDEX.md)) | Claude Code, Cursor, Codex, VS Code, VS Code Continue, Windsurf, Cline, Roo Code, GitHub Copilot CLI, Amazon Q, Aider, Grok, Hermes, Pi Desktop, Zed, and Generic `AGENTS.md`. |
| **External MCP catalog** | **9 curated server guides** ([`mcps/catalog.md`](mcps/catalog.md)) | Setup specs for GitHub, Postgres, Filesystem, Atlassian, Slack, Notion, Linear, Supabase, and Agent QA. |

<details>
<summary><strong>Add the server with <code>coco connect</code> or manual MCP JSON</strong></summary>

<br>

```bash
# List the 19 tools, preview the config, or write it (original kept as .bak)
npx cocosuperintelligence connect --list
npx cocosuperintelligence connect cursor --write
```

```json
{
  "mcpServers": {
    "coco": {
      "command": "npx",
      "args": ["-y", "cocosuperintelligence", "mcp"]
    }
  }
}
```

</details>

---

<a id="works-with"></a>

## Works with

Run `npx cocosuperintelligence connect --list` to see supported AI coding tools, or `connect <tool> --write` to wire Coco's MCP server into its config file. This table is generated from [`data/connectors.json`](data/connectors.json) by [`scripts/build-connectors-table.py`](scripts/build-connectors-table.py).

<!-- coco:works-with-start -->
| Tool | How Coco connects | Checked |
|---|---|---|
| OpenAI Codex CLI | tested: runs in the real tool | 2026-12-08 |
| Claude Code | tested: runs in the real tool | 2026-12-08 |
| Claude Desktop | config: written to the tool's documented file | 2026-11-18 |
| Cursor | config: written to the tool's documented file | 2026-12-08 |
| Windsurf (Devin Desktop) · docs conflict | config: written to the tool's documented file | 2026-12-08 |
| VS Code (GitHub Copilot) | config: written to the tool's documented file | 2026-12-08 |
| GitHub Copilot CLI | config: written to the tool's documented file | 2026-12-08 |
| Gemini CLI | config: written to the tool's documented file | 2026-12-08 |
| Google Antigravity | config: written to the tool's documented file | 2026-12-08 |
| Cline | config: written to the tool's documented file | 2026-12-08 |
| Roo Code · reportedly shut down (unverified) | config: written to the tool's documented file | 2026-12-08 |
| Zed | config: written to the tool's documented file | 2026-12-08 |
| OpenCode · verify against installed CLI | config: written to the tool's documented file | 2026-12-08 |
| Kiro CLI (formerly Amazon Q) | config: written to the tool's documented file | 2026-12-08 |
| Continue | docs: copy-paste setup | 2026-12-08 |
| Goose | docs: copy-paste setup | 2026-12-08 |
| Aider | docs: copy-paste setup | 2026-11-18 |
| Hermes Agent | docs: copy-paste setup | 2026-12-08 |
| Pi Coding Agent | docs: copy-paste setup | 2026-12-08 |

Checked: OpenAI Codex CLI and Claude Code were tested by running in the real tool (marked `tested`); the others were checked against the tool's documented config file (`config`) or docs (`docs`).
<!-- coco:works-with-end -->

---

## Measured Inventory & Specifications

A default Claude Code install delivers **201 skills, 389 commands and 41 agents**, measured by running the installer. The repository holds 239 skills; the difference is the opt-in security pack (`reverse-skill`, 33 skills) and 5 Cursor-only skills.

<table align="center">
<tr>
<td align="center" width="20%"><h3>519</h3><sub>Expert Personas</sub><br><small>13 Departments · 98 Cells</small></td>
<td align="center" width="20%"><h3>239</h3><sub>Skills</sub><br><small>87 Core + 152 Bundle · 201 install by default</small></td>
<td align="center" width="20%"><h3>389</h3><sub>Slash Commands</sub><br><small>47 Core + 342 Generated</small></td>
<td align="center" width="20%"><h3>41</h3><sub>Specialized Agents</sub><br><small>17 Core + 24 Bundle</small></td>
<td align="center" width="20%"><h3>15</h3><sub>Cross-IDE Rules</sub><br><small>Cursor MDC Rules</small></td>
</tr>
</table>

<div align="center">
  <sub><strong>Core install:</strong> 166 active assets (87 Skills, 47 Commands, 17 Agents, 15 Rules)</sub>
</div>

<details>
<summary><strong>Full technical specifications &amp; FAQ</strong></summary>

<br>

<table>
<tr><td><strong>Release History</strong></td><td><a href="https://github.com/coco-research/coco/releases/latest">latest release</a> · tagged releases in <a href="CHANGELOG.md">CHANGELOG.md</a></td></tr>
<tr><td><strong>License</strong></td><td><a href="LICENSE">Apache-2.0</a> core; Super Intelligence is <a href="systems/superintelligence/LICENSE">proprietary</a>. Relicensed from MIT to Apache-2.0 from 2026-11-05. Earlier releases remain under MIT (<a href="LICENSE-MIT-PRIOR">LICENSE-MIT-PRIOR</a>).</td></tr>
<tr><td><strong>Expert Personas</strong></td><td>519 across 13 departments and 98 cells</td></tr>
<tr><td><strong>Total Skills</strong></td><td>239 in the repository (87 Core + 152 Bundle); 201 install by default on Claude Code</td></tr>
<tr><td><strong>Slash Commands</strong></td><td>389 on a default install — 47 Core (shipped across 8 namespaces) + 342 Super Intelligence (325 per-team + 17 cross-team, generated locally at install)</td></tr>
<tr><td><strong>Specialized Agents</strong></td><td>41 (17 Core + 24 Bundle)</td></tr>
<tr><td><strong>Adapters &amp; MCP</strong></td><td>16 install adapters (<a href="adapters/INDEX.md">adapters/INDEX.md</a>) + zero-dep local stdio MCP server (<a href="docs/mcp.md">docs/mcp.md</a>) with 19 harness connectors</td></tr>
<tr><td><strong>System Bundles</strong></td><td>6 (GSD, Brain, Cognee, HyperFrames, Super Intelligence, M0) installed by default; <code>reverse-skill</code> is opt-in with <code>--systems reverse-skill</code>. <code>/team</code> is core.</td></tr>
<tr><td><strong>Cross-IDE Rules</strong></td><td>15 (.mdc files)</td></tr>
<tr><td><strong>Workflows &amp; Examples</strong></td><td>3 (.md pipelines in <code>workflows/</code>) · 5 worked walkthroughs in <code>examples/</code></td></tr>
<tr><td><strong>Supply chain</strong></td><td>Most GitHub Actions steps are pinned to commit SHAs. SkillSpector static scans run in CI on pull requests that change skills (pinned to a commit, run without an LLM). <code>data/vendor-lock.json</code> records vendored sources with SHA-256 digests of their licence files.</td></tr>
<tr><td><strong>Telemetry / SaaS</strong></td><td>No telemetry, no hosted service. One optional version check against GitHub at most once a day (<code>COCO_NO_UPDATE_CHECK=1</code> turns it off)</td></tr>
</table>

<sub>Core install ships 87 skills + 47 commands + 17 agents + 15 rules (166 active assets). A plain <code>bash install.sh</code> delivers 201 skills, 389 commands and 41 agents on Claude Code: every bundle in the default allow-list (GSD, Brain, Cognee, HyperFrames, Super Intelligence, M0) is installed by default. <code>--core-only</code> installs the core set alone, and <code>--systems &lt;list&gt;</code> installs an explicit subset — including <code>reverse-skill</code>, which stays opt-in. Super Intelligence slash commands are generated locally at install time from the team registries; the generator does not upload anything.</sub>

- **Is Coco an AI model or an agent harness?** Neither. It is Markdown, YAML, and a zero-dependency local MCP server installed into the coding agent you already use (Claude Code, Cursor, Codex, VS Code, or another listed adapter). Your host runs the model and subagents.
- **Is my codebase sent anywhere?** Coco's files and state stay on your machine. It adds no telemetry and no hosted service; your coding agent keeps its own model provider and privacy policy. Set `COCO_NO_UPDATE_CHECK=1` to skip the once-a-day GitHub version check.
- **How do I edit a skill or add another editor?** Edit `skills/<name>/SKILL.md` and re-run `bash install.sh` to refresh symlinks, or add another tool with `bash install.sh --adapter <name>` ([`adapters/INDEX.md`](adapters/INDEX.md)) or `npx cocosuperintelligence connect <tool> --write`.

</details>

---

## Documentation Index

| Index | What it covers |
|---|---|
| [`docs/INDEX.md`](docs/INDEX.md) | Complete documentation hub (getting started, architecture, cookbook, comparison, migration, troubleshooting) |
| [`docs/personas/INDEX.md`](docs/personas/INDEX.md) | All 13 Super Intelligence departments, 98 cells, disclaimer, and takedown policy |
| [`skills/INDEX.md`](skills/INDEX.md) | All 239 core and bundle skills with descriptions and source links |
| [`commands/INDEX.md`](commands/INDEX.md) | All 47 shipped slash commands (including `/team`) and 342 generated `/SI-*` commands |
| [`systems/INDEX.md`](systems/INDEX.md) | All 6 default bundles, opt-in `reverse-skill`, docs-only systems, and adapter breakdown |
| [`agents/INDEX.md`](agents/INDEX.md) · [`adapters/INDEX.md`](adapters/INDEX.md) · [`docs/mcp.md`](docs/mcp.md) | All 41 subagents, measured per-adapter delivery counts, and local stdio MCP reference |

---

## Credits

Coco builds on open-source work from the community, with upstream sources and licences recorded in [`CREDITS.md`](CREDITS.md) and [`data/vendor-lock.json`](data/vendor-lock.json):

- **[obra/superpowers](https://github.com/obra/superpowers)** (Jesse Vincent) — engineering-discipline skills (brainstorming, debugging, TDD, plans, worktrees, review, verification, skill authoring).
- **[gsd-build/get-shit-done](https://github.com/gsd-build/get-shit-done)** — the 68-skill / 24-agent GSD orchestration bundle.
- **[heygen-com/hyperframes](https://github.com/heygen-com/hyperframes)** (HeyGen, Inc., Apache-2.0) — the 20-skill video bundle under `systems/hyperframes/`.
- **[JCodesMore/ai-website-cloner-template](https://github.com/JCodesMore/ai-website-cloner-template)** — site-cloning structure behind `clone-website`.
- **[agents.md](https://agents.md/)** — vendor-neutral agent context convention followed by the adapters.
- **[nickwinder/synthteam](https://github.com/nickwinder/synthteam)** (Nick Winder) — multi-agent debate protocol behind `--debate`.
- **[latent-spaces/brag](https://github.com/latent-spaces/brag)** (Shunit Haviv) and **[HyperFrames](https://www.npmjs.com/package/hyperframes)** (HeyGen) — launch-video workflow behind `coco-ads`.
- **[leonxlnx/taste-skill](https://github.com/leonxlnx/taste-skill)** (Leon) — design-taste enforcement behind `design-taste-frontend` and `redesign-existing-projects`.
- **[HKUDS/CLI-Anything](https://github.com/HKUDS/CLI-Anything)** — CLI-to-skill methodology behind `cli-anything`.
- **[Vercel](https://vercel.com/)** — **[vercel-labs/web-interface-guidelines](https://github.com/vercel-labs/web-interface-guidelines)** for `web-design-guidelines`, and **[vercel-labs/agent-skills](https://github.com/vercel-labs/agent-skills)** for `vercel-react-best-practices` (link-only stub).
- **Additional vendored suites:** VoltAgent subagents, Addy Osmani agent-skills, `pbakaus/impeccable`, `iOfficeAI/OfficeCLI`, `zhaoxuya520/reverse-skill` (curated subset), and `maker-mdap` (CC BY 4.0) — full licences and audio attributions ([ende.app](https://ende.app), [Kenney.nl](https://kenney.nl)) live in [`CREDITS.md`](CREDITS.md). If an attribution is missing, [open an issue](https://github.com/coco-research/coco/issues/new/choose).

---

## Contributing

Contributions to the Coco core are welcome and are licensed under Apache-2.0. The Super Intelligence System (`systems/superintelligence/`) is proprietary — see [`systems/superintelligence/LICENSE`](systems/superintelligence/LICENSE). Relicensed from MIT to Apache-2.0 from 2026-11-05; earlier releases remain under MIT.

- **Contributor guide:** [`CONTRIBUTING.md`](CONTRIBUTING.md)
- **Good first issues:** [help wanted / good first issue](https://github.com/coco-research/coco/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22)
- **Bugs & feature requests:** [open an issue](https://github.com/coco-research/coco/issues/new/choose)
- **Security & conduct:** [`SECURITY.md`](SECURITY.md) · [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md)
- **Releases:** [`CHANGELOG.md`](CHANGELOG.md) · [GitHub Releases](https://github.com/coco-research/coco/releases)

---

## Licence

Relicensed from MIT to Apache-2.0 from 2026-11-05. Earlier releases remain under MIT.

The Apache-2.0 licence in [`LICENSE`](LICENSE) covers the Coco core, which is everything in this repository except `systems/superintelligence/` and the vendored third-party components below. The Super Intelligence System in `systems/superintelligence/` is proprietary and is not covered by the Apache-2.0 licence. Its licence, [`systems/superintelligence/LICENSE`](systems/superintelligence/LICENSE), permits running it locally as installed by this project's installer for your own use. Redistributing it, building it into another product, or publishing, mirroring or repackaging it outside this repository needs prior written authorization from Coco Research. Its source is visible here for reference and transparency only. The prior MIT text is kept at [`LICENSE-MIT-PRIOR`](LICENSE-MIT-PRIOR). Vendored third-party components keep their upstream licences, which continue to govern them. They include HyperFrames in `systems/hyperframes/` (Apache-2.0; see folder notices for bundled runtime assets), `reverse-skill` in `systems/reverse-skill/` (its upstream licence is documented in its README), and some skills under `skills/`. See [`CREDITS.md`](CREDITS.md) and each component's folder.

[^installed]: 201 of the 239 skills install by default on Claude Code, together with all 389 commands and 41 agents. The other 38 are the opt-in `reverse-skill` security pack (33, installed only with `--systems reverse-skill`) and 5 Cursor-only skills. Measured by running the installer, not by counting files: see [`docs/delivered-counts.json`](docs/delivered-counts.json), and [`adapters/INDEX.md`](adapters/INDEX.md) for every other IDE.

Coco Super Intelligence is built by Coco Research.
