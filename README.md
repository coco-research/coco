<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/frontdoor-hero-dark.png">
  <img src="docs/readme/frontdoor-hero-light.png" width="100%" alt="Coco Super Intelligence. Summon an advisory board of 519 world-class minds. 519 PERSONAS | 239 SKILLS | 389 COMMANDS, 13 departments, 41 agents. A real /SI-Decide run on a REST-to-GraphQL question returned a conditional no with two named dissenters.">
</picture>

# Summon an advisory board of 519 world-class minds

**Coco Super Intelligence** adds an expert advisory board, skills and slash commands to the AI coding agent you already use. Ask a hard question and a routed panel argues it out and returns one recommendation with named dissent. For everyday work you get planning, build, review and ship workflows that keep their state on disk.

It installs into Claude Code, Cursor, Codex, and other AI coding tools (16 install adapters). The full repository holds 519 personas across 13 departments, **239 skills**[^installed] and **389 commands** in the full catalog (coco 2.5.0, 2026-11-29), with disk-persistent state so plans and decisions survive every `/clear`. <!-- x-release-please-version-date -->

Files and state stay on your machine, and your agent keeps its own model provider. No telemetry: the only automatic call is an optional once-a-day GitHub version check, which `COCO_NO_UPDATE_CHECK=1` turns off. Apache-2.0 core; the Super Intelligence system in `systems/superintelligence/` is proprietary ([licence](#licence)).

[![License: Apache-2.0 core](https://img.shields.io/badge/license-Apache--2.0%20core-5b6169?labelColor=0a0a0a&style=flat-square)](LICENSE)
[![Version](https://img.shields.io/github/v/release/coco-research/coco?label=version&labelColor=0a0a0a&color=5b6169&style=flat-square)](https://github.com/coco-research/coco/releases)
[![npm](https://img.shields.io/npm/v/cocosuperintelligence?labelColor=0a0a0a&color=5b6169&style=flat-square)](https://www.npmjs.com/package/cocosuperintelligence)
[![Skills](https://img.shields.io/badge/skills-239-5b6169?labelColor=0a0a0a&style=flat-square)](skills/INDEX.md)
[![Commands](https://img.shields.io/badge/commands-389-5b6169?labelColor=0a0a0a&style=flat-square)](commands/INDEX.md)
[![Personas](https://img.shields.io/badge/personas-519-5b6169?labelColor=0a0a0a&style=flat-square)](docs/personas/INDEX.md)
[![CI](https://img.shields.io/github/actions/workflow/status/coco-research/coco/ci.yml?branch=main&style=flat-square&label=CI&labelColor=0a0a0a&color=5b6169)](https://github.com/coco-research/coco/actions/workflows/ci.yml)

**[Install](#quick-start)** · **[The board](#the-board)** · **[Daily use](#daily-use)** · **[Skills](#skills)** · **[Commands](#commands)** · **[Systems](#system-bundles)** · **[Privacy](#privacy)** · **[Docs](#docs)**

---

<a id="install"></a>

## Quick start

Coco is not a model and not an agent harness. It is Markdown and YAML that installs into the coding tool you already run. You need `git`, `bash`, Node.js 14+ (for `npx`) and `python3` (it generates the `/SI-*` commands on your machine).

Install the latest pinned release (`v2.5.0`) into `./coco` and wire it into your coding tool, then open a session and run your first command: <!-- x-release-please-version -->

```bash
# 1. Run from your home folder: it clones the pinned release into ~/coco and runs install.sh
cd ~ && npx cocosuperintelligence

# 2. Open Claude Code, Cursor or Codex and ask the board, or plan with /team
/SI-Decide "Should a 10-person startup move its public REST API to GraphQL this quarter?"
/team:plan Build a CLI for AWS cost monitoring
```

Measured on main, a default Claude Code install delivers 201 of the 239 skills (the rest are the opt-in security pack and Cursor-only skills), 389 commands and 41 agents ([`docs/delivered-counts.json`](docs/delivered-counts.json)). Per-adapter setup and exact delivered counts live in [`docs/install.md`](docs/install.md) and [`adapters/INDEX.md`](adapters/INDEX.md).

<details>
<summary><strong>Other install paths, flags, updates and uninstall</strong></summary>

<br>

| Goal | Command |
|---|---|
| Pick packs interactively | `npx cocosuperintelligence` in a terminal lists the packs (`core`, `gsd`, `brain`, `cognee`, `hyperframes`, `si`, `m0` ticked; `reverse-skill` unticked) and asks one `[Y/n]`. `--packs gsd,brain`, `--all` and `--yes` skip the question. |
| Choose the tool | `npx cocosuperintelligence install --adapter cursor` (auto-detected otherwise; see [`adapters/INDEX.md`](adapters/INDEX.md)) |
| Install from a git clone (newest `main`) | `git clone https://github.com/coco-research/coco.git ~/coco && bash ~/coco/install.sh` |
| Review before running | `bash <(curl -fsSL https://raw.githubusercontent.com/coco-research/coco/main/bin/coco-bootstrap.sh)` clones the same pinned release into `~/.coco`, shows the commit hash and asks `y` before it runs `install.sh`. |
| Narrow or widen bundles | `--systems gsd,brain`, `--core-only`, or `--systems reverse-skill` for the opt-in security pack. `--dry-run` previews any install. |
| Update | `npx cocosuperintelligence@latest update`, then `bash ~/coco/install.sh`. A git clone updates with `git -C ~/coco pull --ff-only && bash ~/coco/install.sh`. |
| Uninstall | `npx cocosuperintelligence uninstall` removes the links that point into the clone, then the clone; it refuses if the clone holds local work. One pack: `bash install.sh --uninstall --packs gsd`. |

Generated `SI*.md` files and the `<!-- coco:rules-start -->` / `<!-- coco:rules-end -->` rules block in `CLAUDE.md` are left in place on uninstall so you can remove them yourself.

</details>

---

<a id="the-board"></a>
<a id="personas"></a>

## The board

When a decision spans domains, Coco seats a cross-team board of 519 personas, each modeled on the public writing of a named expert. The personas answer from the stances recorded in their files, and the run ends with one recommendation plus named dissent. Each persona is an AI simulation based on a person's public record: not their words, views or endorsement. See [`systems/superintelligence/DISCLAIMER.md`](systems/superintelligence/DISCLAIMER.md); anyone can ask for removal or correction through [`docs/personas/TAKEDOWN.md`](docs/personas/TAKEDOWN.md).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/frontdoor-board-dark.png">
  <img src="docs/readme/frontdoor-board-light.png" width="100%" alt="The 13 departments of the board with their persona counts, from Engineering (72) to Sales, GTM and Marketing (23), and how a question seats a routed panel.">
</picture>

`/SI-Decide` seats 16-32 of 519 personas across 13 departments. Ask in plain words, or address one department directly:

```bash
/SI-Decide "Should we migrate our database to pgvector?"
/SI-AI-Decide "Which embedding model should we use for semantic search over our documents?"
/SI-Eng-Pre-Mortem "Review our zero-downtime cache migration strategy"
/SI-GRC-Review "Check this customer onboarding flow for GDPR compliance"
```

### How a question becomes a decision

```mermaid
flowchart LR
    Q["Your question<br/>/SI-Decide"] --> R["Team routing<br/>local embeddings, keyword fallback<br/>top 1-4 departments"]
    R --> P["Panel of 16 to 32 seats<br/>0.40 domain fit, 0.30 cell coverage,<br/>0.30 productive conflict"]
    P --> G["You approve or edit<br/>the panel"]
    G --> D["Rounds with --debate<br/>reactions routed by conflict pairs,<br/>at most 4 rounds"]
    D --> M["Decision matrix<br/>recommendation and<br/>named dissent"]
```

The orchestrator scores 519 personas across 13 departments on domain fit, cell coverage and productive conflict, then seats 16 to 32. With `--debate`, personas react to the ones they are designed to clash with, report whether their stance held, sharpened or moved, and stop when positions settle. If the panel truly splits, the verdict says SPLIT and names the deciding criteria instead of forcing a winner. Generator: [`build_meta_commands.py`](systems/superintelligence/scripts/build_meta_commands.py) · router: [`meta_select.py`](systems/superintelligence/scripts/meta_select.py).

<a id="see-it-run"></a>

### A real run

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/si-decide-dark.png">
  <img src="docs/readme/si-decide-light.png" width="100%" alt="Terminal capture of /SI-Decide: Should a 10-person startup move its public REST API to GraphQL this quarter? Sixteen personas, shown as role archetypes from five departments, give positions, react in rounds, and return a conditional no with two named dissenters.">
</picture>

*Built from a real `/SI-Decide` run (Claude Sonnet 5.5, 30 September 2026, US$0.41). Persona names are replaced with role archetypes and the output is trimmed for length; no other words are changed. Full output: [`docs/readme/terminal/si-decide-full.md`](docs/readme/terminal/si-decide-full.md). The run admits two limits: the embedding router was offline, so routing used the keyword fallback, and stances applied beyond their source are marked extrapolated.*

<details>
<summary><strong>All 13 departments as a table</strong></summary>

<br>

**519 expert personas**, organized across 13 specialized departments:

| Department | Experts | Focus |
|---|---:|---|
| **Engineering** | 72 | Backend architecture, distributed systems, reliability, security, CI/CD, cloud cost |
| **AI** | 59 | LLMs, embeddings and retrieval, fine-tuning, alignment and interpretability, serving |
| **Product & Design** | 56 | Product strategy, discovery research, UX and accessibility, design systems, onboarding |
| **Finance** | 47 | Valuation, FP&A, runway and unit economics, macro, payments |
| **Trading** | 46 | Discretionary macro, quant, options and volatility, microstructure, trading risk |
| **Climate & Energy** | 34 | Clean-energy transition, grids and storage, carbon markets, lifecycle assessment |
| **Legal & IP** | 33 | Patents and trade secrets, copyright, open-source licences, privacy law, antitrust |
| **Risk & Compliance (GRC)** | 30 | Audit readiness, privacy impact, vendor risk, AI governance, AML/KYC |
| **Strategy** | 30 | Competitive positioning, platforms and network effects, portfolio, game theory |
| **Data & Analytics** | 30 | Experiments and causal inference, metric design, pipelines, data quality |
| **Healthcare & Life Sciences** | 30 | Clinical trials, patient safety, genomics, drug discovery, medical devices |
| **Education & EdTech** | 29 | Learning science, curriculum, assessment, adaptive tutoring, higher-ed strategy |
| **Sales / GTM / Marketing** | 23 | ICP and positioning, demand generation, sales, pricing and packaging, retention |

Departments are split into 98 expertise cells (`systems/superintelligence/<department>/registry.json`), so routing targets a narrow sub-domain instead of loading every persona. Full roster: [`docs/personas/INDEX.md`](docs/personas/INDEX.md).

</details>

<details>
<summary><strong>How the roster is built and checked</strong></summary>

<br>

The 519-persona roster was compiled with a multi-tier workflow across local Qwen (via LM Studio), a hosted small model, Gemini Flash and Claude research agents, which proved the quality winner for finding cited public sources. A validation gate (`validate_persona.py`) asks for every frontmatter field, at least 4 live URLs, an `evidence_url` on every public stance, recent signals within 12 months (or persistent signals for historical archetypes), and valid pairing slugs. The gate is advisory: it checks that a stance is cited, not that a quotation is authentic, and `scripts/check-personas.py --all` still lists open gaps, such as stances without an evidence link. Quoted text is paraphrase unless it links to a primary source.

Routing was measured once on a held-out split of 104 labelled prompts with `nomic-embed-text`: top-1 accuracy rose from 0.596 to 0.712 (62 to 74 of 104) and top-4 recall from 0.663 to 0.798; keyword matching went from 0.490 to 0.510 (paired: 14 fixed, 2 broken; one-sided bootstrap `p = 0.0008` over 10,000 resamples with seed 0; sign test `p = 0.0021`). The 0.75 target is not met yet. Runs: [`evals/routing/runs/`](evals/routing/runs/).

</details>

---

<a id="daily-use"></a>

## Daily use

Most days you use skills, `/team` and the GSD workflow; you call the board when a decision has real tradeoffs.

| You want to | Run | What happens |
|---|---|---|
| Plan, build, fix, review or ship | `/team:plan Build a CLI for AWS cost monitoring` | A 4-layer team pipeline (research, execute, specialist review, synthesis) with evidence gates. |
| Run a multi-phase project | `/gsd-new-project` → `/gsd-plan-phase` → `/gsd-execute-phase` | Milestones, phases and verification live in `.planning/`, so work survives `/clear`. |
| Keep a goal across sessions | `/coco:goal` | Reads or updates `.goal.md`, so the objective survives context resets and tool switches. |
| Write a PRD first | `"Use the prd-generator skill to write a PRD for a habit-tracking app."` | Builds a structured specification before any code. |
| Pressure-test a hard call | `/SI-Decide "Should we migrate our database to pgvector?"` | Seats a routed panel; add `--debate` for reacting rounds. |
| Find workflows worth a skill | `coco suggest-skills` (or `--draft`) | Reads the local learning store, with no network or model calls, and proposes up to three `SKILL.md` stubs. |
| Use Coco from any MCP client | `coco mcp` | Serves skills, commands, agents, personas and a board builder read-only over local stdio ([`docs/mcp.md`](docs/mcp.md)). `coco connect <tool> --write` adds it to your tool's config. |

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

<a id="skills"></a>

## Skills

Coco ships **239 skills** (87 core + 152 across bundles)[^installed]. A skill is a folder with a `SKILL.md` instruction set, checks and templates, not a one-line prompt. Your agent loads the right one when the task matches. Generated index: [`skills/INDEX.md`](skills/INDEX.md).

| Area | Highlight skills | What they do |
|---|---|---|
| **Plan and architect** | `brainstorming`, `writing-plans`, `spec-driven-development`, `arch-index`, `c4-architecture`, `api-design-principles`, `ultra-think` | Explore requirements, write implementation plans, map a codebase into `.arch/index.json`, design APIs and C4 diagrams. |
| **Build, debug and verify** | `test-driven-development`, `systematic-debugging`, `code-verification`, `generate-tests`, `using-git-worktrees`, `verification-before-completion`, `ponytail` | Test-first work, root-cause debugging, isolated worktrees, a 7-category mechanical check, and a brake on over-engineering. |
| **Product and operations** | `prd-generator`, `project-docs`, `pmstudio`, `arb-review`, `dr-plan`, `irp`, `stakeholder-comms`, `change-log` | PRDs, project document sets, architecture review decks, recovery and incident playbooks, stakeholder updates. |
| **Frontend, design and media** | `frontend-design`, `ui-ux-pro-max`, `tailwind-patterns`, `web-design-guidelines`, `coco-diagram`, `coco-ads`, `visual-explainer` | Production UIs, accessibility audits, architecture diagrams, and launch videos made with HyperFrames. |
| **AI and automation** | `ai-product`, `openai-agents`, `openai-api`, `browser-automation`, `cli-anything`, `context-budget`, `goal`, `coco-loop` | LLM and RAG features, CLIs wrapped as agent skills, context budget audits, governed goal loops. |

<details>
<summary><strong>Full catalog — every one of the 239 skills</strong></summary>

<br>

**Core skills (87)**

`agent-lightning` · `agent-self-eval` · `ai-marketing-videos` · `ai-product` · `api-design-principles` · `arb-review` · `arch-index` · `axiom-liquid-glass` · `brainstorming` · `browser-automation` · `c4-architecture` · `change-log` · `cli-anything` · `clone-website` · `coco` · `coco-ads` · `coco-cli` · `coco-diagram` · `coco-loop` · `coco-ship` · `code-verification` · `context-budget` · `context-degradation` · `design-taste-frontend` · `dispatching-parallel-agents` · `doc-sync` · `dr-plan` · `executing-plans` · `expo-api-routes` · `find-skills` · `finishing-a-development-branch` · `frontend-design` · `generate-tests` · `goal` · `humanizer` · `interview-me` · `irp` · `journey-map` · `karpathy-guidelines` · `local-llm` · `maker-mdap` · `media-memory` · `meeting-notes` · `memory-systems` · `nfr-tracker` · `officecli` · `openai-agents` · `openai-api` · `openai-apps-mcp` · `openai-whisper` · `pmstudio` · `ponytail` · `ponytail-audit` · `ponytail-debt` · `ponytail-gain` · `ponytail-help` · `ponytail-review` · `prd-generator` · `prd-mastery` · `project-docs` · `receiving-code-review` · `recovery-plan` · `redesign-existing-projects` · `requesting-code-review` · `scroll-world` · `skill-creator` · `skill-evolution` · `spec-driven-development` · `stakeholder-comms` · `subagent-driven-development` · `swiftui-liquid-glass` · `systematic-debugging` · `tailwind-patterns` · `task-prd-creator` · `test-driven-development` · `ui-ux-pro-max` · `ultra-think` · `using-git-worktrees` · `using-superpowers` · `vercel-react-best-practices` · `verification-before-completion` · `visual-explainer` · `voice-ai` · `web-design-guidelines` · `workflow-routing` · `writing-plans` · `writing-skills`

**GSD bundle (68)** — phased project orchestration (`gsd-new-project`, `gsd-plan-phase`, `gsd-execute-phase`, `gsd-verify-work`, `gsd-autonomous`, `gsd-debug`, `gsd-ui-phase`, `gsd-secure-phase`, `gsd-workstreams`, `gsd-forensics`, `gsd-milestone-summary`, `gsd-map-codebase`, `gsd-profile-user`, and 55 more in [`systems/gsd/skills/`](systems/gsd/skills/)).

**HyperFrames bundle (20)** — `embedded-captions` · `faceless-explainer` · `figma` · `general-video` · `hyperframes` · `hyperframes-animation` · `hyperframes-cli` · `hyperframes-core` · `hyperframes-creative` · `hyperframes-keyframes` · `hyperframes-registry` · `media-use` · `motion-graphics` · `music-to-video` · `pr-to-video` · `product-launch-video` · `remotion-to-hyperframes` · `slideshow` · `talking-head-recut` · `website-to-video`.

**Super Intelligence bundle (13)** — one orchestration skill per department (`ai`, `engineering`, `product-design`, `finance`, `trading`, `risk-compliance`, `strategy`, `data-analytics`, `gtm`, `climate-energy`, `education-edtech`, `healthcare-life-sciences`, `legal-ip`).

**Brain bundle (6)** — `brain` · `brain-init` · `brain-rescan` · `brain-update` · `brain-export` · `brain-wiki`.

**M0 bundle (4)** — `m0` · `m0-handoff` · `m0-recall` · `m0-remember`.

**Cognee bundle (3)** — `cognee` · `cognee-recall` · `cognee-store`.

**Not installed by default (38)** — the opt-in `reverse-skill` security pack (33 reverse-engineering and security-testing skills, installed only with `--systems reverse-skill`; see [`systems/reverse-skill/`](systems/reverse-skill/)) plus 5 Cursor-only skills (`create-rule` · `create-skill` · `create-subagent` · `migrate-to-skills` · `update-cursor-settings`).

</details>

---

<a id="commands"></a>

## Commands

Coco delivers **389 customer-facing slash commands** on a default install: **47 shipped commands** across 8 namespaces ([`commands/INDEX.md`](commands/INDEX.md)) plus **342 generated `/SI-*` commands** built locally at install time from the department registries.

### `/team`: a product team in one command (core, no flag needed)

`/team` reads your request, picks the roles, and runs four layers: research, execution, specialist review and synthesis. Fixes and tests leave an `EVIDENCE.md` with the exact gate command and its result. Design adapted from [lak7/devildev](https://github.com/lak7/devildev) (Apache-2.0); no upstream code was copied (see [`CREDITS.md`](CREDITS.md)).

| Command | Use it to |
|---|---|
| `/team:research` | Investigate a topic from several angles, with cited sources. |
| `/team:think` | Compare options and get a decision matrix with a recommendation. |
| `/team:plan` | Produce a sequenced, validated plan (a GSD-compatible `PLAN.md` when `.planning/` exists). |
| `/team:develop` | Build or change code through specialist subagents and review gates. |
| `/team:fix` | Find the root cause, write a failing regression test, then fix and prove it. |
| `/team:test` | Find coverage gaps, write the missing tests, and run the suite (a skip counts as unverified). |
| `/team:review` | Review code, docs or a diff through 3-5 specialist lenses, ranked by severity. |
| `/team:verify` | Re-run gates from a clean checkout and grade each requirement met, partial or not met. |
| `/team:ship` | Go from idea to an open pull request: 6 build stages, one approval after the plan, then the verification gates. |
| `/team` | Route any request to the right pipeline. |

<details>
<summary><strong>Other shipped namespaces and the <code>/SI-*</code> family</strong></summary>

<br>

| Namespace | Count | Commands | Purpose |
|---|---:|---|---|
| `team` (extra) | 11 | `/team:arch`, `/team:architecture`, `/team:communicate`, `/team:document`, `/team:evidence`, `/team:feedback`, `/team:present`, `/team:reanalyse`, `/team:roles`, `/team:scrape`, `/team:toolkit` | Architecture maps, PRDs, decks, stakeholder notes, evidence rules, web research, role selection. |
| `coco` | 2 | `/coco:goal`, `/coco:improve` | Persistent `.goal.md` goals and scored single-skill improvement rounds. |
| `eng` | 3 | `/eng:anti-pattern`, `/eng:local-llm`, `/eng:maker-mdap` | Find swallowed errors, manage a local LLM server, apply MAKER/MDAP decomposition. |
| `util` | 9 | `/util:architecture-review`, `/util:context-budget`, `/util:create-architecture-documentation`, `/util:learning-evolve`, `/util:learning-promote`, `/util:learning-status`, `/util:refactor-code`, `/util:self-eval`, `/util:ss` | Architecture audits, token budgets, refactoring, self-evaluation, local learning. |
| `design` / `pm` / `officecli` | 3 | `/design:mermaid`, `/pm:sync-init`, `/officecli` | Mermaid diagrams, project-doc sync, Word/Excel/PowerPoint editing (needs `officecli`). |
| `email` | 9 | `/email`, `/email:read`, `/email:reply`, `/email:save`, `/email:search`, `/email:summary`, `/email:thread`, `/email:today`, `/email:unread` | Read, search, summarize and draft replies in Outlook for Mac. |
| `/SI-*` (generated) | 342 | `/SI`, `/SI-Orchestrate`, 15 cross-team verbs, and 25 commands for each of 13 departments | Cross-team and single-department panels. |

- **15 action verbs** (cross-team `/SI-<Verb>` and per-department `/SI-<Team>-<Verb>`): `Analyse`, `Decide`, `Review`, `Re-Analyse`, `Pre-Mortem`, `Post-Mortem`, `Full-Cycle`, `Tradeoff`, `Plan`, `Design`, `Vote`, `Debug`, `Stress-Test`, `Defend`, `Roast`. `--debate` works on all of them except `Vote` and `Roast`.
- **Per-department extras:** the `<prefix>` dispatcher, `-Orchestrate`, `-Ask`, `-Huddle`, `-Meeting`, `-Read`, `-Recruit`, `-Refresh`, `-Verify`, `-VoiceCheck`.
- **13 prefixes:** `AI`, `Eng`, `PD`, `Fin`, `Trade`, `GRC`, `Strat`, `Data`, `GTM`, `Legal`, `Health`, `Edu`, `Climate`. Generated on your machine at install time from [`systems/superintelligence/registry.json`](systems/superintelligence/registry.json); nothing is uploaded.

</details>

---

<a id="system-bundles"></a>

## System bundles

Six bundles install by default (`--core-only` skips them; `--systems <list>` picks a subset; `reverse-skill` stays opt-in). Full inventory: [`systems/INDEX.md`](systems/INDEX.md).

| Bundle | What you get | Licence |
|---|---|---|
| **Super Intelligence** | The **519-persona advisory board** and its **342 generated `/SI-*` commands** across 13 departments ([above](#the-board)). | Proprietary |
| **GSD** | **68 skills and 24 agents** for phased execution on large codebases, with state in `.planning/` ([`systems/gsd/README.md`](systems/gsd/README.md)). | MIT (vendored) |
| **Brain** | **6 skills** over a local SQLite store of project entities, decisions, tasks and wiki pages. | MIT |
| **HyperFrames** | **20 skills** for video and motion compositions, vendored from HeyGen's `hyperframes`. | Apache-2.0 (vendored) |
| **M0** | **4 skills** for a cross-tool memory thread in one local SQLite file (Python standard library only). | MIT |
| **Cognee** | **3 skills** for a local Cognee knowledge graph, falling back to Brain when `cognee server` is not running. | MIT |

A default Claude Code install delivers **201 skills, 389 commands and 41 agents**, measured by running the installer. The repository holds 239 skills; the difference is the opt-in security pack (`reverse-skill`, 33 skills) and 5 Cursor-only skills.

<details>
<summary><strong>Full technical specifications &amp; FAQ</strong></summary>

<br>

<table align="center">
<tr>
<td align="center" width="20%"><h3>239</h3><sub>Skills</sub><br><small>87 Core + 152 Bundle · 201 install by default</small></td>
<td align="center" width="20%"><h3>389</h3><sub>Slash Commands</sub><br><small>47 Core + 342 Generated</small></td>
<td align="center" width="20%"><h3>41</h3><sub>Specialized Agents</sub><br><small>17 Core + 24 Bundle</small></td>
<td align="center" width="20%"><h3>519</h3><sub>Expert Personas</sub><br><small>Super Intelligence Board</small></td>
<td align="center" width="20%"><h3>15</h3><sub>Cross-IDE Rules</sub><br><small>Cursor MDC Rules</small></td>
</tr>
</table>

<div align="center">
  <sub><strong>Core install:</strong> 166 active assets (87 Skills, 47 Commands, 17 Agents, 15 Rules)</sub>
</div>

<br>

<table>
<tr><td><strong>Spec Version</strong></td><td><a href="https://github.com/coco-research/coco/releases/latest">latest release</a></td></tr>
<tr><td><strong>License</strong></td><td><a href="LICENSE">Apache-2.0</a> core; Super Intelligence is <a href="systems/superintelligence/LICENSE">proprietary</a>. Relicensed from MIT to Apache-2.0 from 2026-11-05. Earlier releases remain under MIT (<a href="LICENSE-MIT-PRIOR">LICENSE-MIT-PRIOR</a>).</td></tr>
<tr><td><strong>Total Skills</strong></td><td>239 in the repository (87 Core + 152 Bundle); 201 install by default on Claude Code</td></tr>
<tr><td><strong>Slash Commands</strong></td><td>389 on a default install — 47 Core (shipped) + 342 Super Intelligence (325 per-team + 17 cross-team, generated at install)</td></tr>
<tr><td><strong>Specialized Agents</strong></td><td>41 (17 Core + 24 Bundle)</td></tr>
<tr><td><strong>Expert Personas</strong></td><td>519 across 13 departments and 98 cells</td></tr>
<tr><td><strong>Adapters</strong></td><td>16 install adapters (<a href="adapters/INDEX.md">adapters/INDEX.md</a>) plus a local stdio MCP server (<a href="docs/mcp.md">docs/mcp.md</a>)</td></tr>
<tr><td><strong>System Bundles</strong></td><td>6 (GSD, Brain, Cognee, HyperFrames, Super Intelligence, M0) installed by default; <code>reverse-skill</code> is opt-in with <code>--systems reverse-skill</code>. <code>/team</code> is core.</td></tr>
<tr><td><strong>Cross-IDE Rules</strong></td><td>15 (.mdc files)</td></tr>
<tr><td><strong>Telemetry / SaaS</strong></td><td>No telemetry, no hosted service. One optional version check against GitHub per day (<code>COCO_NO_UPDATE_CHECK=1</code> turns it off)</td></tr>
</table>

<sub>Core install ships 87 skills + 47 commands + 17 agents + 15 rules (166 active assets). A plain <code>bash install.sh</code> delivers 201 skills, 389 commands and 41 agents on Claude Code: every bundle in the default allow-list (GSD, Brain, Cognee, HyperFrames, Super Intelligence, M0) is installed by default. <code>--core-only</code> installs the core set alone, and <code>--systems &lt;list&gt;</code> installs an explicit subset — including <code>reverse-skill</code>, which stays opt-in. Super Intelligence slash commands are generated locally at install time from the team registries; nothing is transmitted or stored remotely.</sub>

- **Is Coco an AI model or an agent harness?** Neither. It is Markdown and YAML installed into the coding agent you already use. Your tool runs the model and the subagents.
- **How do I edit a skill or switch editors?** Edit `skills/<name>/SKILL.md` and re-run `bash install.sh` to refresh the links. To add another editor, run `bash install.sh --adapter <name>`.

</details>

### Works with your coding tool

One installer, one adapter per tool. Claude Code, Grok, Hermes, Pi Desktop and VS Code get skills, commands and agents; Cursor gets skills, commands and rules; Codex, Aider and other `AGENTS.md` tools get a generated `AGENTS.md` plus the `/SI-*` prompts; Copilot CLI, Windsurf, Continue, Cline, Roo Code, Amazon Q and Zed get the subset each tool can read. What each tool receives is measured by running its installer: [`adapters/INDEX.md`](adapters/INDEX.md).

---

<a id="privacy"></a>

## Privacy and network

Files and state stay on your machine, and your agent keeps its own model provider and privacy policy. Coco has no telemetry and no hosted service.

| When | What connects | How to control it |
|---|---|---|
| Once a day, when you run the `coco` CLI | A read of the published `package.json` version on GitHub, cached for 24 hours; nothing about you or your code is sent | `COCO_NO_UPDATE_CHECK=1` turns it off |
| When you run `scripts/check-update.sh` (git-clone installs) | `git fetch` from GitHub to compare your clone | Run it only when you want to |
| Install, update | `git clone` or `git fetch` of this repository from GitHub | `--dry-run` shows what an install would change |
| Board routing | A local embedding server on your machine (LM Studio or Ollama on loopback), or keyword matching when none is running | `COCO_EMBED_URL` pins the endpoint |
| `coco mcp` | Nothing: a read-only stdio server with no network calls and no file writes | Your MCP client starts and stops it |

---

<a id="docs"></a>

## Docs

| Start here | Reference | Project |
|---|---|---|
| [Getting started](docs/getting-started.md) | [Skills index](skills/INDEX.md) | [Changelog](CHANGELOG.md) |
| [Install and adapters](docs/install.md) | [Commands index](commands/INDEX.md) | [Releases](https://github.com/coco-research/coco/releases) |
| [MCP server](docs/mcp.md) | [Personas index](docs/personas/INDEX.md) | [Contributing](CONTRIBUTING.md) |
| [Troubleshooting](docs/TROUBLESHOOTING.md) | [Systems index](systems/INDEX.md) | [Security](SECURITY.md) |
| [Architecture](docs/architecture.md) | [Adapters index](adapters/INDEX.md) | [All docs](docs/INDEX.md) |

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

Full attributions, including bundled audio ([ende.app](https://ende.app), [Kenney.nl](https://kenney.nl)) and fonts, live in [`CREDITS.md`](CREDITS.md). If an attribution is missing, [open an issue](https://github.com/coco-research/coco/issues/new/choose).

## Contributing

The Apache-2.0 core welcomes contributions. The Super Intelligence system (`systems/superintelligence/`) is proprietary — see [`systems/superintelligence/LICENSE`](systems/superintelligence/LICENSE).

- **Contributor guide:** [`CONTRIBUTING.md`](CONTRIBUTING.md)
- **Good first issues:** [help wanted / good first issue](https://github.com/coco-research/coco/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22)
- **Bugs and feature requests:** [open an issue](https://github.com/coco-research/coco/issues/new/choose)
- **Security and conduct:** [`SECURITY.md`](SECURITY.md) · [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md)

<a id="licence"></a>

## Licence

Relicensed from MIT to Apache-2.0 from 2026-11-05. Earlier releases remain under MIT.

The Apache-2.0 licence in [`LICENSE`](LICENSE) covers the Coco core, which is everything in this repository except `systems/superintelligence/` and the vendored third-party components below. The Super Intelligence System in `systems/superintelligence/` is proprietary, licensed separately for your own use under [`systems/superintelligence/LICENSE`](systems/superintelligence/LICENSE), and the Apache-2.0 grant does not apply to it. The prior MIT text is kept at [`LICENSE-MIT-PRIOR`](LICENSE-MIT-PRIOR). Vendored third-party components keep their upstream licences, which continue to govern them. They include HyperFrames in `systems/hyperframes/` (Apache-2.0), `reverse-skill` in `systems/reverse-skill/` (its upstream licence is documented in its README), and some skills under `skills/`. See [`CREDITS.md`](CREDITS.md) and each component's folder.

[^installed]: 201 of the 239 skills install by default on Claude Code, together with all 389 commands and 41 agents. The other 38 are the opt-in `reverse-skill` security pack (33, installed only with `--systems reverse-skill`) and 5 Cursor-only skills. Measured by running the installer, not by counting files: see [`docs/delivered-counts.json`](docs/delivered-counts.json), and [`adapters/INDEX.md`](adapters/INDEX.md) for every other IDE.

Coco Super Intelligence is built by Coco Research.
