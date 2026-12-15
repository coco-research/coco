<div align="center">

<img src="docs/readme/hero-dark.png" alt="Coco Super Intelligence: 611 PERSONAS | 241 SKILLS | 389 COMMANDS — LOCAL. OPEN-CORE. NO TELEMETRY." width="1600">

# Coco Super Intelligence

### Agent skills, slash commands, and an advisory board of 611 expert personas — right inside your AI coding session.

Coco Super Intelligence is a portable workflow layer for Claude Code, Cursor, Codex, and other AI coding tools (16 install adapters). Use repeatable skills, `/team` pipelines, and phased orchestration to plan, build, review, and ship — or convene a routed expert panel when a hard call needs structured debate. The full repository holds 611 personas across 13 departments, **241 skills**[^installed] and **389 commands** in the full catalog (coco 2.10.0, 2026-12-14), with disk-persistent state so plans and decisions survive every `/clear`. <!-- x-release-please-version-date -->

Open-core ([Apache-2.0 core](LICENSE) · [proprietary Super Intelligence](systems/superintelligence/LICENSE)) · files and state stay on your machine, your agent keeps its own model provider · no telemetry (optional daily GitHub version check, disable with `COCO_NO_UPDATE_CHECK=1`)

<br>

[![License: Apache-2.0 core](https://img.shields.io/badge/license-Apache--2.0%20core-5b6169?labelColor=0a0a0a&style=flat-square)](LICENSE)
[![Version](https://img.shields.io/github/v/release/coco-research/coco?label=version&labelColor=0a0a0a&color=5b6169&style=flat-square)](https://github.com/coco-research/coco/releases)
[![npm](https://img.shields.io/npm/v/cocosuperintelligence?labelColor=0a0a0a&color=5b6169&style=flat-square)](https://www.npmjs.com/package/cocosuperintelligence)
[![Skills](https://img.shields.io/badge/skills-241-5b6169?labelColor=0a0a0a&style=flat-square)](skills/INDEX.md)
[![Commands](https://img.shields.io/badge/commands-389-5b6169?labelColor=0a0a0a&style=flat-square)](commands/INDEX.md)
[![Personas](https://img.shields.io/badge/personas-611-5b6169?labelColor=0a0a0a&style=flat-square)](docs/personas/INDEX.md)
[![CI](https://img.shields.io/github/actions/workflow/status/coco-research/coco/ci.yml?branch=main&style=flat-square&label=CI&labelColor=0a0a0a&color=5b6169)](https://github.com/coco-research/coco/actions/workflows/ci.yml)

<br>

<p>
&nbsp;&nbsp;<a href="#quick-start"><kbd> &nbsp; Install &nbsp; </kbd></a>&nbsp;&nbsp;
<a href="#the-board"><kbd> &nbsp; The Board &nbsp; </kbd></a>&nbsp;&nbsp;
<a href="docs/personas/INDEX.md"><kbd> &nbsp; Personas &nbsp; </kbd></a>&nbsp;&nbsp;
<a href="#skills"><kbd> &nbsp; Skills &nbsp; </kbd></a>&nbsp;&nbsp;
<a href="#commands"><kbd> &nbsp; Commands &nbsp; </kbd></a>&nbsp;&nbsp;
<a href="#system-bundles"><kbd> &nbsp; Systems &nbsp; </kbd></a>&nbsp;&nbsp;
<a href="#see-it-run"><kbd> &nbsp; Demos &nbsp; </kbd></a>
</p>

<br>

</div>

<a id="see-it-run"></a>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/si-decide-dark.png">
  <img src="docs/readme/si-decide-light.png" width="100%" alt="Terminal capture of /SI-Decide: Should a 10-person startup move its public REST API to GraphQL this quarter? Sixteen personas, shown as role archetypes from five departments, give positions, react in rounds, and return a conditional no with two named dissenters.">
</picture>

*An illustration built from a real `/SI-Decide` run (Claude Sonnet 5.5, 30 September 2026, US$0.41). Persona names are replaced with role archetypes and the output is trimmed for length; no other words are changed. Full output: [`docs/readme/terminal/si-decide-full.md`](docs/readme/terminal/si-decide-full.md). Note what it admits: the embedding router was offline, so it fell back to keywords, and stances applied beyond their source are marked extrapolated. Personas are modeled on the public writing of named experts and are not those people's views or endorsement — see [`systems/superintelligence/DISCLAIMER.md`](systems/superintelligence/DISCLAIMER.md) and [`docs/personas/TAKEDOWN.md`](docs/personas/TAKEDOWN.md).*

<details>
<summary><strong>Real local Stage-A routing capture (<code>meta_select.py</code>)</strong></summary>

<br>

<img src="docs/assets/dogfood-si.gif" width="720" alt="Terminal recording of a local meta_select.py Stage-A run. The embedding endpoint was unavailable, so routing takes the keyword-fallback path.">

*A real `meta_select.py` Stage-A run on this machine. The embedding router was offline (`Connection refused`), so this shows the keyword-fallback routing path (`method: keyword`, `degraded: true`), not embed cosine.*

</details>

---

<a id="install"></a>

## Quick start

Coco is not a new model or a new agent harness — it is Markdown and YAML that installs into the AI coding tool you already run. Prerequisites: `git`, `bash`, Node.js 14+ (for `npx`), and `python3` (generates the `/SI-*` commands).

Install the latest pinned release (`v2.10.0`) into `./coco` and wire it into your coding tool, then open a session and run your first command: <!-- x-release-please-version -->

```bash
# 1. Install from your home folder (clones the pinned release into ~/coco and runs install.sh)
npx cocosuperintelligence

# 2. Open Claude Code, Cursor, or Codex and run a command or skill
/team:plan Build a CLI for AWS cost monitoring
/SI-Decide "Should a 10-person startup move its public REST API to GraphQL this quarter?"
```

Measured on main, a default Claude Code install delivers 203 of the 241 skills (the rest are the opt-in security pack and Cursor-only skills), 389 commands and 41 agents ([`docs/delivered-counts.json`](docs/delivered-counts.json)). Per-adapter setup and exact delivered counts live in [`docs/install.md`](docs/install.md) and [`adapters/INDEX.md`](adapters/INDEX.md).

<details>
<summary><strong>Other install paths, flags, updates, and uninstall</strong></summary>

<br>

- **Interactive pack picker:** In a terminal, `npx cocosuperintelligence` lists the packs (`core`, `gsd`, `brain`, `cognee`, `hyperframes`, `si`, and `m0` ticked; `reverse-skill` unticked) and asks one `[Y/n]`. Pass `--packs gsd,brain` to pick specific packs, `--all` for everything, `--yes` for non-interactive defaults, or `--uninstall --packs gsd` to preview and remove a pack.
- **From a git clone (newest `main`):**
  ```bash
  git clone https://github.com/coco-research/coco.git ~/coco && bash ~/coco/install.sh
  ```
  Auto-detects your editor. Override with `--adapter cursor` (16 adapters total), narrow bundles with `--systems gsd,brain`, skip all bundles with `--core-only`, or opt into the security pack with `--systems reverse-skill`.
- **Remote bootstrap (same pinned release tag, asks `y` before running `install.sh`):**
  ```bash
  bash <(curl -fsSL https://raw.githubusercontent.com/coco-research/coco/main/bin/coco-bootstrap.sh)
  ```
- **Update:** `npx cocosuperintelligence@latest update` checks out the latest `vX.Y.Z` release tag; a git clone updates with `git pull --ff-only && bash install.sh`. `bash scripts/check-update.sh` checks GitHub at most once a day with no telemetry (`COCO_NO_UPDATE_CHECK=1` turns it off).
- **Uninstall:** Removes only symlinks whose target is inside this clone. Run from the clone root:
  ```bash
  CLONE="$(pwd)"
  find ~/.claude ~/.cursor ~/.grok ~/.copilot -type l -lname "${CLONE}/*" -delete
  for app in "Code" "Code - Insiders" "VSCodium" "VSCodium - Insiders"; do for base in "$HOME/Library/Application Support" "${XDG_CONFIG_HOME:-$HOME/.config}"; do [ -d "$base/$app/User" ] && find "$base/$app/User" -type l -lname "${CLONE}/*" -delete; done; done
  ```
  Hermes profiles live under `~/.hermes/profiles`; use the same `"${CLONE}/*"` prefix there. Uninstall leaves generated `SI*.md` files and the `<!-- coco:rules-start -->` / `<!-- coco:rules-end -->` rules block in `CLAUDE.md` untouched so you can remove them explicitly.

</details>

---

## How to use it day to day

Most work uses skills, `/team` commands, and phased workflows — then calls an expert panel when a decision has real tradeoffs.

| Task | What to run | What happens |
|---|---|---|
| **Draft a PRD** | `"Use the prd-generator skill to write a PRD for a habit-tracking app."` | Invokes `prd-generator` to build a structured specification before writing code. |
| **Plan, fix, review, or ship with `/team`** | `/team:plan Build a CLI for AWS cost monitoring` | Runs a 4-layer team pipeline (`plan`, `develop`, `fix`, `review`, `verify`, `ship`) with verification gates. |
| **Run a multi-phase project (GSD)** | `/gsd-new-project` → `/gsd-plan-phase` → `/gsd-execute-phase` | Tracks milestones, phases, and verification in `.planning/` so work survives `/clear`. |
| **Hold a goal across sessions** | `/coco:goal` | Reads or updates `.goal.md` so the active objective persists across context resets and tools. |
| **Pressure-test a hard call** | `/SI-Decide "Should we migrate our database to pgvector?"` | `/SI-Decide` seats 16-32 of 611 personas across 13 departments. Add `--debate` for reacting rounds and named dissent. |
| **Spot repeated workflows** | `coco suggest-skills` (or `coco suggest-skills --draft`) | Reads the local learning store (no network or model calls) and proposes up to three reviewable `SKILL.md` stubs. |
| **Connect any MCP client** | `coco mcp` | Serves Coco's skills, commands, and agents read-only over local stdio ([`docs/mcp.md`](docs/mcp.md)). |

<details>
<summary><strong>MCP client configuration (<code>coco mcp</code>)</strong></summary>

<br>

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

Full walkthrough: [`docs/getting-started.md`](docs/getting-started.md).

---

<a id="works-with"></a>

## Works with

Run `npx cocosuperintelligence connect --list` to see supported AI coding tools, or `connect <tool> --write` to wire Coco's MCP server into its config file. This table is generated from [`data/connectors.json`](data/connectors.json) by [`scripts/build-connectors-table.py`](scripts/build-connectors-table.py).

<!-- coco:works-with-start -->
| Tool | How Coco connects | Checked |
|---|---|---|
| OpenAI Codex CLI | tested: runs in the real tool | 2026-12-08 |
| Claude Code | tested: runs in the real tool | 2026-12-08 |
| Claude Desktop | config: written to the tool's documented file | 2026-12-08 |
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

<a id="skills"></a>

## Skills

Coco ships **241 skills** (89 core + 152 across bundles)[^installed]. Each skill is a folder with a `SKILL.md` instruction set, checks, and templates — not a one-line prompt. Browse the full generated index at [`skills/INDEX.md`](skills/INDEX.md).

| Area | Highlight skills | What they do |
|---|---|---|
| **Planning & architecture** | `brainstorming`, `writing-plans`, `spec-driven-development`, `arch-index`, `c4-architecture`, `api-design-principles`, `ultra-think` | Explore requirements, write implementation plans, map codebases in `.arch/index.json`, and design APIs or C4 diagrams. |
| **Build, debug & verify** | `test-driven-development`, `systematic-debugging`, `code-verification`, `generate-tests`, `using-git-worktrees`, `verification-before-completion`, `ponytail` | Enforce TDD, root-cause debugging, isolated worktrees, 7-category static verification, and anti-over-engineering reviews. |
| **Product & operations** | `prd-generator`, `project-docs`, `pmstudio`, `arb-review`, `dr-plan`, `irp`, `stakeholder-comms`, `change-log` | Generate PRDs, 16-doc project scaffolds, Architecture Review Board decks, DR/IRP playbooks, and stakeholder updates. |
| **Frontend, design & media** | `frontend-design`, `ui-ux-pro-max`, `tailwind-patterns`, `web-design-guidelines`, `coco-diagram`, `coco-ads`, `visual-explainer` | Build production UIs, audit accessibility, create architecture diagrams, and produce launch videos with HyperFrames. |
| **AI & automation** | `ai-product`, `openai-agents`, `openai-api`, `browser-automation`, `cli-anything`, `context-budget`, `goal`, `coco-loop` | Build LLM/RAG features, wrap CLIs into agent skills, audit context token budgets, and run governed goal loops. |

<details>
<summary><strong>Full catalog — every one of the 241 skills</strong></summary>

<br>

**Core skills (87)**

`agent-lightning` · `agent-self-eval` · `ai-marketing-videos` · `ai-product` · `api-design-principles` · `arb-review` · `arch-index` · `axiom-liquid-glass` · `brainstorming` · `browser-automation` · `c4-architecture` · `change-log` · `cli-anything` · `clone-website` · `coco` · `coco-ads` · `coco-cli` · `coco-diagram` · `coco-loop` · `coco-ship` · `code-verification` · `context-budget` · `context-degradation` · `design-taste-frontend` · `dispatching-parallel-agents` · `doc-sync` · `dr-plan` · `executing-plans` · `expo-api-routes` · `find-skills` · `finishing-a-development-branch` · `frontend-design` · `generate-tests` · `goal` · `humanizer` · `interview-me` · `irp` · `journey-map` · `karpathy-guidelines` · `local-llm` · `maker-mdap` · `media-memory` · `meeting-notes` · `memory-systems` · `nfr-tracker` · `officecli` · `openai-agents` · `openai-api` · `openai-apps-mcp` · `openai-whisper` · `pmstudio` · `ponytail` · `ponytail-audit` · `ponytail-debt` · `ponytail-gain` · `ponytail-help` · `ponytail-review` · `prd-generator` · `prd-mastery` · `project-docs` · `receiving-code-review` · `recovery-plan` · `redesign-existing-projects` · `requesting-code-review` · `scroll-world` · `skill-creator` · `skill-evolution` · `spec-driven-development` · `stakeholder-comms` · `subagent-driven-development` · `swiftui-liquid-glass` · `systematic-debugging` · `tailwind-patterns` · `task-prd-creator` · `test-driven-development` · `ui-ux-pro-max` · `ultra-think` · `using-git-worktrees` · `using-superpowers` · `vercel-react-best-practices` · `verification-before-completion` · `visual-explainer` · `voice-ai` · `web-design-guidelines` · `workflow-routing` · `writing-plans` · `writing-skills`

**GSD bundle (68)** — phased project-orchestration lifecycle (`gsd-new-project`, `gsd-plan-phase`, `gsd-execute-phase`, `gsd-verify-work`, `gsd-autonomous`, `gsd-debug`, `gsd-ui-phase`, `gsd-secure-phase`, `gsd-workstreams`, `gsd-forensics`, `gsd-milestone-summary`, `gsd-map-codebase`, `gsd-profile-user`, and 55 more in [`systems/gsd/skills/`](systems/gsd/skills/)).

**HyperFrames bundle (20)** — `embedded-captions` · `faceless-explainer` · `figma` · `general-video` · `hyperframes` · `hyperframes-animation` · `hyperframes-cli` · `hyperframes-core` · `hyperframes-creative` · `hyperframes-keyframes` · `hyperframes-registry` · `media-use` · `motion-graphics` · `music-to-video` · `pr-to-video` · `product-launch-video` · `remotion-to-hyperframes` · `slideshow` · `talking-head-recut` · `website-to-video`.

**Super Intelligence bundle (13)** — one orchestration skill per built department (`ai`, `engineering`, `product-design`, `finance`, `trading`, `risk-compliance`, `strategy`, `data-analytics`, `gtm`, `climate-energy`, `education-edtech`, `healthcare-life-sciences`, `legal-ip`).

**Brain bundle (6)** — `brain` · `brain-init` · `brain-rescan` · `brain-update` · `brain-export` · `brain-wiki`.

**M0 bundle (4)** — `m0` · `m0-handoff` · `m0-recall` · `m0-remember`.

**Cognee bundle (3)** — `cognee` · `cognee-recall` · `cognee-store`.

**Not installed by default (38)** — the opt-in `reverse-skill` security pack (33 reverse-engineering and security-testing skills, installed only with `--systems reverse-skill`; see [`systems/reverse-skill/`](systems/reverse-skill/)) plus 5 Cursor-only skills (`create-rule` · `create-skill` · `create-subagent` · `migrate-to-skills` · `update-cursor-settings`).

</details>

---

<a id="commands"></a>

## Commands

Coco delivers **389 customer-facing slash commands** on a default install: **47 shipped commands** across 8 namespaces ([`commands/INDEX.md`](commands/INDEX.md)) plus **342 generated `/SI-*` commands** built locally at install time from the department registries.

### `/team` commands (core, no flag needed)

`/team` routes work across a 4-layer engineering and product pipeline. `/team:ship` runs 6 build stages and 7 structural verification gates. Design adapted from [lak7/devildev](https://github.com/lak7/devildev) (Apache-2.0); no upstream code was copied (see [`CREDITS.md`](CREDITS.md)).

| Command | Purpose |
|---|---|
| `/team` | Route a request to the right 4-layer team pipeline (`research`, `develop`, `review`, `verify`, `document`, `ship`). |
| `/team:plan` | Produce a sequenced roadmap, phase breakdown, and validated implementation plan. |
| `/team:think` | Generate and stress-test structured options before committing to a direction. |
| `/team:research` | Run a multi-angle investigation with cited sources. |
| `/team:develop` | Build or modify code through sharded specialist subagents and review gates. |
| `/team:fix` | Diagnose a bug or failing test, write a failing regression test, and verify the fix. |
| `/team:test` | Analyze coverage gaps, write missing tests, and prove the suite runs cleanly. |
| `/team:review` | Review code, docs, or a diff across 3-5 specialist lenses with cross-review. |
| `/team:verify` | Re-run gates from a clean state to verify built work against its spec or PRD. |
| `/team:ship` | Take a task from concept to a reviewed, gate-verified deliverable. |

### Other shipped namespaces and `/SI-*` commands

| Namespace | Count | Commands | Purpose |
|---|---:|---|---|
| `team` (extra) | 11 | `/team:arch`, `/team:architecture`, `/team:communicate`, `/team:document`, `/team:evidence`, `/team:feedback`, `/team:present`, `/team:reanalyse`, `/team:roles`, `/team:scrape`, `/team:toolkit` | Architecture maps, PRDs, decks, evidence gates, web research, and role selection. |
| `coco` | 2 | `/coco:goal`, `/coco:improve` | Track persistent `.goal.md` goals and run scored single-skill improvement rounds. |
| `eng` | 3 | `/eng:anti-pattern`, `/eng:local-llm`, `/eng:maker-mdap` | Audit swallowed errors, manage local LLM servers, and apply MAKER/MDAP decomposition. |
| `util` | 9 | `/util:architecture-review`, `/util:context-budget`, `/util:create-architecture-documentation`, `/util:learning-evolve`, `/util:learning-promote`, `/util:learning-status`, `/util:refactor-code`, `/util:self-eval`, `/util:ss` | Architecture audits, token budgets, refactoring, self-evaluation, and local learning instincts. |
| `design` / `pm` / `officecli` | 3 | `/design:mermaid`, `/pm:sync-init`, `/officecli` | Generate Mermaid diagrams, initialize project-doc sync, and edit Word/Excel/PowerPoint files. |
| `email` | 9 | `/email`, `/email:read`, `/email:reply`, `/email:save`, `/email:search`, `/email:summary`, `/email:thread`, `/email:today`, `/email:unread` | Read, search, summarize, and draft replies for local Outlook mail. |
| `/SI-*` (generated) | 342 | `/SI`, `/SI-Orchestrate`, 15 cross-team verbs (such as `/SI-Decide`, `/SI-Tradeoff`, `/SI-Pre-Mortem`, `/SI-Review`, `/SI-Stress-Test`), and 25 per-team commands × 13 teams (such as `/SI-AI-Decide`, `/SI-Eng-Pre-Mortem`, `/SI-GRC-Review`) | Cross-team and single-department expert panels; identity verbs `-Ask`, `-Huddle`, `-Meeting`, `-Read`; `--debate` for reacting rounds. |

<details>
<summary><strong>Full <code>/SI-*</code> verb list and 13 team prefixes</strong></summary>

<br>

- **15 action verbs** (cross-team `/SI-<Verb>` and per-team `/SI-<Team>-<Verb>`): `Analyse`, `Decide`, `Review`, `Re-Analyse`, `Pre-Mortem`, `Post-Mortem`, `Full-Cycle`, `Tradeoff`, `Plan`, `Design`, `Vote`, `Debug`, `Stress-Test`, `Defend`, `Roast`.
- **Per-team extras (10 per team):** `<prefix>` dispatcher, `-Orchestrate`, `-Ask`, `-Huddle`, `-Meeting`, `-Read`, `-Recruit`, `-Refresh`, `-Verify`, `-VoiceCheck`.
- **13 team prefixes:** `AI`, `Eng`, `PD`, `Fin`, `Trade`, `GRC`, `Strat`, `Data`, `GTM`, `Legal`, `Health`, `Edu`, `Climate`. Generated on your machine at install time from [`systems/superintelligence/registry.json`](systems/superintelligence/registry.json); nothing is uploaded.

</details>

---

<a id="the-board"></a>
<a id="personas"></a>

## Personas

When a decision spans domains, Coco seats a cross-team board of 611 personas, each modeled on the public writing of a named expert, answering from cited public stances, and returns one pick plus named dissent. They are not those people's views or endorsement. See [`systems/superintelligence/DISCLAIMER.md`](systems/superintelligence/DISCLAIMER.md) and [`docs/personas/TAKEDOWN.md`](docs/personas/TAKEDOWN.md).

```bash
/SI-Decide "Should we migrate our database to pgvector?"
/SI-AI-Decide "Which embedding model should we use for semantic search over our documents?"
/SI-Eng-Pre-Mortem "Review our zero-downtime cache migration strategy"
/SI-GRC-Review "Check this customer onboarding flow for GDPR compliance"
```

**611 expert personas**, organized across 13 specialized departments:

| Department | Experts | Focus |
|---|---:|---|
| **Engineering** | 76 | Software architecture, cloud systems, systems coding, compilers, infrastructure |
| **AI** | 59 | Neural-network research, LLM optimization, safety, alignment, vector databases |
| **Product & Design** | 58 | Design systems, UX, product strategy, growth loops |
| **Finance** | 48 | Valuation, corporate finance, macro modeling, fintech infrastructure |
| **Trading** | 50 | Quant analysis, market microstructure, derivatives pricing, crypto liquidity |
| **Climate & Energy** | 42 | Decarbonization policy, clean-energy economics, carbon markets, circular economy |
| **Legal & IP** | 43 | Privacy law, antitrust, patent and copyright policy, digital rights |
| **Risk & Compliance (GRC)** | 32 | GDPR, HIPAA, SOC 2, security auditing, international regulation |
| **Strategy** | 39 | Platform economics, business models, competitive analysis |
| **Data & Analytics** | 41 | Data engineering, pipeline optimization, predictive modeling |
| **Healthcare & Life Sciences** | 42 | Health economics, genomics, clinical medicine, public health policy |
| **Education & EdTech** | 42 | Learning science, curriculum design, education policy, assessment |
| **Sales / GTM / Marketing** | 39 | Product-market fit, sales ops, growth marketing, enterprise GTM |

- **98 expertise cells** across the 13 registries (`systems/superintelligence/registry.json`) so routing targets narrow sub-domains instead of loading every persona.
- **Two-stage routing:** Stage A picks top teams via local embeddings (`meta_select.py`) with automatic keyword fallback; Stage B seats 16-32 personas weighted 0.40 domain fit, 0.30 cell coverage, and 0.30 productive conflict.
- **`--debate`:** Runs reacting rounds routed along declared productive-conflict pairs, returning a decision matrix with attributed dissent rather than false consensus.

<details>
<summary><strong>How the roster is compiled, validated, and benchmarked</strong></summary>

<br>

The 611-persona roster was compiled with a multi-tier workflow across local Qwen (via LM Studio), a hosted small model, Gemini Flash, and Claude research agents (which proved the quality winner for resolving cited public sources). Personas are checked by an advisory validation gate (`validate_persona.py`) requiring all frontmatter fields, at least 4 live non-404 URLs, an `evidence_url` on every `public_stance`, at least 2 recent signals within 12 months (or 2 persistent signals for historical archetypes), and valid `pairs_well_with` / `productive_conflict_with` slugs. Two limits are stated plainly: the gate checks that a stance is *cited*, not that a quotation is authentic, and `home_team` is checked for presence rather than membership; a `NEEDS-TOPUP` verdict is advisory and does not filter runtime panel selection.

Routing measured once on the held-out descriptions split (104 labelled prompts, `nomic-embed-text`): top-1 accuracy rose from 0.596 to 0.712 (62 to 74 of 104), top-4 recall from 0.663 to 0.798, and keyword matching from 0.490 to 0.510 (paired: 14 fixed, 2 broken; one-sided bootstrap `p = 0.0008` over 10,000 resamples with seed 0; sign test `p = 0.0021`); the 0.75 target is not met yet. On the 120-prompt development split (12 departments, tuned descriptions), `nomic-embed-text` top-1 went from 0.642 to 0.917 and keyword matching from 0.142 to 0.750 ([`evals/routing/runs/`](evals/routing/runs/)).

</details>

---

<a id="how-it-works"></a>

## How it works

### Architecture

```mermaid
flowchart LR
    A["Coding agent<br/>(Claude Code, Cursor, Codex,<br/>16 adapters)"] --> B["Routed expert panel<br/>(meta_select.py +<br/>registry.json)"]
    B --> C["Deliberation &amp; decision<br/>(16-32 seated personas,<br/>--debate rounds)"]
    C --> D["Skills &amp; commands<br/>(239 skills, 47 shipped +<br/>342 /SI-* commands)"]
    D --> E["Disk-persistent state<br/>(.planning/, .goal.md,<br/>Brain &amp; M0 SQLite)"]
    E -.->|"Survives /clear"| A
```

### `/SI-Decide` panel flow

```mermaid
flowchart LR
    Q["Question<br/>(/SI-Decide prompt)"] --> R["Stage A: Team routing<br/>(meta_select.py:<br/>local embed or keyword)"]
    R --> P["Stage B: Persona panel<br/>(16-32 seats: 0.40 domain,<br/>0.30 cells, 0.30 conflict)"]
    P --> D["Reacting rounds<br/>(with --debate:<br/>conflict-pair routing)"]
    D --> M["Decision matrix<br/>(one verdict, cited stances,<br/>named dissent)"]
```

You type a question. The orchestrator scores 611 personas across 13 departments on domain fit, cell coverage, and productive conflict, then seats 16-32. Each seated persona is modeled on the public writing of a named expert, answers from cited public stances, and is not that person's views or endorsement. `--debate` adds reaction rounds before the tally, and a stance check flags anything that does not trace to a source.

Architecture detail: [`docs/architecture.md`](docs/architecture.md) · Router internals: [`systems/superintelligence/README.md`](systems/superintelligence/README.md) · Per-editor delivery: [`adapters/INDEX.md`](adapters/INDEX.md).

---

<a id="system-bundles"></a>

## System bundles & specifications

Six bundles install by default (`--core-only` skips them; `--systems <list>` selects an explicit subset; `reverse-skill` stays opt-in via `--systems reverse-skill`). Full inventory: [`systems/INDEX.md`](systems/INDEX.md).

1. **GSD.** **68 skills and 24 agents** for phased execution on large codebases, with phase state in `.planning/` and isolated git workstreams ([`systems/gsd/README.md`](systems/gsd/README.md)).
2. **Brain.** **6 skills** backed by local SQLite to index project entities, decisions, tasks, and wiki articles.
3. **Super Intelligence.** The **611-persona advisory board** and its **342 generated `/SI-*` commands** across 13 teams ([above](#personas)).
4. **HyperFrames.** **20 skills** for video and motion compositions, vendored from HeyGen's `hyperframes` under Apache-2.0.
5. **M0.** **4 skills** for a cross-tool memory thread in one local SQLite file (Python standard library only).
6. **Cognee.** **3 skills** for a local Cognee knowledge graph, falling back to Brain when `cognee server` is not running.

A default Claude Code install delivers **203 skills, 389 commands and 41 agents**, measured by running the installer. The repository holds 241 skills; the difference is the opt-in security pack (`reverse-skill`, 33 skills) and 5 Cursor-only skills.

<table align="center">
<tr>
<td align="center" width="20%"><h3>241</h3><sub>Skills</sub><br><small>89 Core + 152 Bundle · 203 install by default</small></td>
<td align="center" width="20%"><h3>389</h3><sub>Slash Commands</sub><br><small>47 Core + 342 Generated</small></td>
<td align="center" width="20%"><h3>41</h3><sub>Specialized Agents</sub><br><small>17 Core + 24 Bundle</small></td>
<td align="center" width="20%"><h3>611</h3><sub>Expert Personas</sub><br><small>Super Intelligence Board</small></td>
<td align="center" width="20%"><h3>15</h3><sub>Cross-IDE Rules</sub><br><small>Cursor MDC Rules</small></td>
</tr>
</table>

<div align="center">
  <sub><strong>Core install:</strong> 168 active assets (89 Skills, 47 Commands, 17 Agents, 15 Rules)</sub>
</div>

<details>
<summary><strong>Full technical specifications &amp; FAQ</strong></summary>

<br>

<table>
<tr><td><strong>Spec Version</strong></td><td><a href="https://github.com/coco-research/coco/releases/latest">latest release</a></td></tr>
<tr><td><strong>License</strong></td><td>Open-core — <a href="LICENSE">Apache-2.0</a> core; Super Intelligence is <a href="systems/superintelligence/LICENSE">proprietary</a>. Relicensed from MIT to Apache-2.0 from 2026-11-05. Earlier releases remain under MIT (<a href="LICENSE-MIT-PRIOR">LICENSE-MIT-PRIOR</a>).</td></tr>
<tr><td><strong>Total Skills</strong></td><td>241 in the repository (89 Core + 152 Bundle); 203 install by default on Claude Code</td></tr>
<tr><td><strong>Slash Commands</strong></td><td>389 on a default install — 47 Core (shipped) + 342 Super Intelligence (325 per-team + 17 cross-team, generated at install)</td></tr>
<tr><td><strong>Specialized Agents</strong></td><td>41 (17 Core + 24 Bundle)</td></tr>
<tr><td><strong>Expert Personas</strong></td><td>611 across 13 departments and 98 cells</td></tr>
<tr><td><strong>Adapters</strong></td><td>16 install adapters (<a href="adapters/INDEX.md">adapters/INDEX.md</a>) plus a local stdio MCP server (<a href="docs/mcp.md">docs/mcp.md</a>)</td></tr>
<tr><td><strong>System Bundles</strong></td><td>6 (GSD, Brain, Cognee, HyperFrames, Super Intelligence, M0) installed by default; <code>reverse-skill</code> is opt-in with <code>--systems reverse-skill</code>. <code>/team</code> is core.</td></tr>
<tr><td><strong>Cross-IDE Rules</strong></td><td>15 (.mdc files)</td></tr>
<tr><td><strong>Workflows Defined</strong></td><td>3 (.md pipelines)</td></tr>
<tr><td><strong>Telemetry / SaaS</strong></td><td>No telemetry, no hosted service. One optional version check against GitHub per day (<code>COCO_NO_UPDATE_CHECK=1</code> turns it off)</td></tr>
</table>

<sub>Core install ships 89 skills + 47 commands + 17 agents + 15 rules (168 active assets). A plain <code>bash install.sh</code> delivers 203 skills, 389 commands and 41 agents on Claude Code: every bundle in the default allow-list (GSD, Brain, Cognee, HyperFrames, Super Intelligence, M0) is installed by default. <code>--core-only</code> installs the core set alone, and <code>--systems &lt;list&gt;</code> installs an explicit subset — including <code>reverse-skill</code>, which stays opt-in. Super Intelligence slash commands are generated locally at install time from the team registries; nothing is transmitted or stored remotely.</sub>

- **Is Coco an AI model or an agent harness?** Neither. It is Markdown and YAML installed into the coding agent you already use (Claude Code, Cursor, Codex, VS Code, or another supported adapter). Your host runs the model and subagents.
- **Is my codebase sent anywhere?** Coco's files and state stay on your machine. It adds no telemetry and no hosted service; your coding agent keeps its own model provider and privacy policy. Set `COCO_NO_UPDATE_CHECK=1` to skip the once-a-day GitHub version check.
- **How do I edit a skill or switch editors?** Edit `skills/<name>/SKILL.md` and re-run `bash install.sh` to refresh symlinks. To add another editor, run `bash install.sh --adapter <name>` (see [`adapters/INDEX.md`](adapters/INDEX.md)).

</details>

---

## Credits

Coco builds on open-source work from the community:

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

Full attributions, including bundled audio ([ende.app](https://ende.app), [Kenney.nl](https://kenney.nl)), live in [`CREDITS.md`](CREDITS.md). If an attribution is missing, [open an issue](https://github.com/coco-research/coco/issues/new/choose).

---

## Contributing

Coco is open-core: the core is Apache-2.0 and contributions are welcome. The Super Intelligence System (`systems/superintelligence/`) is proprietary — see [`systems/superintelligence/LICENSE`](systems/superintelligence/LICENSE). Relicensed from MIT to Apache-2.0 from 2026-11-05; earlier releases remain under MIT.

- **Contributor guide:** [`CONTRIBUTING.md`](CONTRIBUTING.md)
- **Good first issues:** [help wanted / good first issue](https://github.com/coco-research/coco/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22)
- **Bugs & feature requests:** [open an issue](https://github.com/coco-research/coco/issues/new/choose)
- **Security & conduct:** [`SECURITY.md`](SECURITY.md) · [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md)
- **Releases:** [`CHANGELOG.md`](CHANGELOG.md) · [GitHub Releases](https://github.com/coco-research/coco/releases)

---

## Licence

Relicensed from MIT to Apache-2.0 from 2026-11-05. Earlier releases remain under MIT.

The Apache-2.0 licence in [`LICENSE`](LICENSE) covers the Coco core, which is everything in this repository except `systems/superintelligence/` and the vendored third-party components below. The Super Intelligence System in `systems/superintelligence/` is proprietary, licensed separately for your own use under [`systems/superintelligence/LICENSE`](systems/superintelligence/LICENSE), and the Apache-2.0 grant does not apply to it. The prior MIT text is kept at [`LICENSE-MIT-PRIOR`](LICENSE-MIT-PRIOR). Vendored third-party components keep their upstream licences, which continue to govern them. They include HyperFrames in `systems/hyperframes/` (Apache-2.0), `reverse-skill` in `systems/reverse-skill/` (its upstream licence is documented in its README), and some skills under `skills/`. See [`CREDITS.md`](CREDITS.md) and each component's folder.

[^installed]: 203 of the 241 skills install by default on Claude Code, together with all 389 commands and 41 agents. The other 38 are the opt-in `reverse-skill` security pack (33, installed only with `--systems reverse-skill`) and 5 Cursor-only skills. Measured by running the installer, not by counting files: see [`docs/delivered-counts.json`](docs/delivered-counts.json), and [`adapters/INDEX.md`](adapters/INDEX.md) for every other IDE.

Coco Super Intelligence is built by Coco Research.
