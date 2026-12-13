# Commands Index

Auto-generated. Run `python3 scripts/build-index.py` to refresh.

**Total: 389 customer-facing commands** — **47 shipped** across 8 namespaces + **342 generated `/SI-*` commands** built locally at install time.

Namespaces: [`/coco` (2)](#coco) · [`/design` (1)](#design) · [`/email` (9)](#email) · [`/eng` (3)](#eng) · [`/officecli` (1)](#officecli) · [`/pm` (1)](#pm) · [`/team` (21)](#team) · [`/util` (9)](#util) · [`/SI-*` (342)](#generated-si-commands)

Related indexes: [Skills](../skills/INDEX.md) · [Personas](../docs/personas/INDEX.md) · [Systems](../systems/INDEX.md) · [Adapters](../adapters/INDEX.md)

## coco

| Slash | Description |
|-------|-------------|
| [`/coco:goal`](coco/goal.md) | Set, check, or complete the persistent project goal stored in .goal.md. Trigger as /coco-goal or /coco:goal. |
| [`/coco:improve`](coco/improve.md) | Run one scored improvement round on one skill and show the proposed SKILL.md diff. Trigger as /coco-improve or /coco:improve. |

## design

| Slash | Description |
|-------|-------------|
| [`/design:mermaid`](design/mermaid.md) | Use when the user asks for a diagram or chart: flowchart, sequence, state, class, ER, or XY chart, as SVG, HTML, or terminal ASCII. Builds beautiful-mermaid dia |

## email

| Slash | Description |
|-------|-------------|
| [`/email`](email/_index.md) | Read, search, and manage Outlook emails. Auto-detects Legacy Outlook (AppleScript) vs New Outlook (MIME/HxStore extraction). Subcommands: read, unread, search,  |
| [`/email:read`](email/read.md) | Show latest emails from a specific person. Usage: /email-read alice |
| [`/email:reply`](email/reply.md) | Draft a reply to a specific email. Usage: /email-reply Project Phase 2 Contract Data |
| [`/email:save`](email/save.md) | Save matching emails to a project folder for sync processing. Usage: /email-save alice to emails/ |
| [`/email:search`](email/search.md) | Search emails by subject keywords. Usage: /email-search github webhook |
| [`/email:summary`](email/summary.md) | AI summary of today's emails — key decisions, action items, meetings. No arguments needed. |
| [`/email:thread`](email/thread.md) | Show full email thread by subject. Usage: /email-thread Project Phase 2 |
| [`/email:today`](email/today.md) | Show all emails received today grouped by hour. |
| [`/email:unread`](email/unread.md) | Show all unread emails with count and top 20 list. No arguments needed. |

## eng

| Slash | Description |
|-------|-------------|
| [`/eng:anti-pattern`](eng/anti-pattern.md) | Use when the user asks to audit or fix swallowed errors, empty catch blocks, or catch-and-continue. Triages findings by severity and fixes one at a time with lo |
| [`/eng:local-llm`](eng/local-llm.md) | Check status, change context window, restart, or troubleshoot this machine's local LLM setup (LM Studio + mlx-dspark). Usage: /eng-local-llm [status\|set-contex |
| [`/eng:maker-mdap`](eng/maker-mdap.md) | Load the MAKER/MDAP knowledge base (arXiv:2511.09030) — Maximal Agentic Decomposition, first-to-ahead-by-k voting, red-flagging, cost scaling. Usage: /maker-mda |

## officecli

| Slash | Description |
|-------|-------------|
| [`/officecli`](officecli/_index.md) | Read, edit, and render a Word, Excel, or PowerPoint file with officecli |

## pm

| Slash | Description |
|-------|-------------|
| [`/pm:sync-init`](pm/sync-init.md) | Set up automated sync for a new project folder: email monitoring (Outlook), file change detection, and auto-update of all documents (PRD, presentations, etc.) e |

## team

`/team` is part of the core install and needs no flag. See [`systems/team/`](../systems/team/) for the pipeline design.

| Slash | Description |
|-------|-------------|
| [`/team`](team/_index.md) | Use when the user types /team or wants work handed to the cross-functional 4-layer team (research, develop, review, verify, document, ship). Parses the action a |
| [`/team:arch`](team/arch.md) | Use when asked which files implement a component, to build or refresh .arch/index.json, or to check whether the architecture map drifted. Pins the index to a co |
| [`/team:architecture`](team/architecture.md) | Use when any /team pipeline claims a component owns a path, that module boundaries hold, or that a deliverable follows the architecture. Defines the .arch/index |
| [`/team:communicate`](team/communicate.md) | Use when the user asks for a stakeholder email, launch announcement, status update, incident notice, or onboarding note. Runs the /team communicate pipeline: au |
| [`/team:develop`](team/develop.md) | Use when the user runs /team develop, or the team router picks action develop, to build or fix code through a multi-agent pipeline. Shards files across L2 agent |
| [`/team:document`](team/document.md) | Use when the user asks for a PRD, guide, runbook, API docs, or incident report, or when the team router action is document. Runs the 4-layer documentation pipel |
| [`/team:evidence`](team/evidence.md) | Use when a /team pipeline or PR body makes a quality claim such as tests pass, lint clean, or N% coverage. Defines the evidence protocol (CI-pinned commands, pr |
| [`/team:feedback`](team/feedback.md) | Use when running /team and Layer 2 needs past findings inlined, or when appending Layer 4 learnings after a run. Registry of feedback entries with status lifecy |
| [`/team:fix`](team/fix.md) | Use when the user reports a bug, pastes a failing test or an error log, or asks to debug and fix an issue. Diagnoses root cause, writes a failing regression tes |
| [`/team:plan`](team/plan.md) | Use when the user asks for a plan, roadmap, phase breakdown, or task sequencing, or the /team router picks plan. Runs the L1-L4 research/plan/validate/approve p |
| [`/team:present`](team/present.md) | Use when the user asks for a deck, architecture review board slides, keynote, or demo. Runs the /team present pipeline in the Consulting or Apple format with na |
| [`/team:reanalyse`](team/reanalyse.md) | Use when the user runs /team reanalyse, or already-approved work must be re-checked against current code for regressions. Diffs since the last review, re-verifi |
| [`/team:research`](team/research.md) | Use when the user wants a multi-angle investigation on a topic with sources, or the team router action is research. Runs a research-heavy pipeline across domain |
| [`/team:review`](team/review.md) | Use when the /team router routes action=review, or the user asks for existing code, docs, or a diff reviewed. Scope mapping, 3-5 specialist lenses, cross-review |
| [`/team:roles`](team/roles.md) | Use when selecting roles for a /team run, validating --roles IDs, or adding a new role. Roster of role definitions with layer, category, domain tags, and the sy |
| [`/team:scrape`](team/scrape.md) | Use when the user asks to research URLs or topics across the web, compare sources, or produce a sourced research report. Fans out up to 6 parallel researchers,  |
| [`/team:ship`](team/ship.md) | Use when the user wants an idea taken from concept to a shipped, reviewed product, or when the /team router picks ship. Runs six build stages, seven hard verifi |
| [`/team:test`](team/test.md) | Use when the user asks to add missing tests, close coverage gaps, or prove a suite runs. Runs the /team test pipeline: coverage analysis, test writing, then a r |
| [`/team:think`](team/think.md) | Use when the user runs /team think, asks for options analysis, or wants a brainstorm before deciding. Generates structured options, stress-tests them across rev |
| [`/team:toolkit`](team/toolkit.md) | Use when a /team run must pick the best tool or skill for a capability, or when adding a discovered tool to the registry. Maps each capability to its best tool, |
| [`/team:verify`](team/verify.md) | Use when built work must be checked against its spec, plan, or PRD before shipping, or the team router action is verify. Re-runs the gate from a clean checkout  |

## util

| Slash | Description |
|-------|-------------|
| [`/util:architecture-review`](util/architecture-review.md) | Comprehensive architecture review with design patterns analysis and improvement recommendations |
| [`/util:context-budget`](util/context-budget.md) | Audit context window token consumption across all loaded components and recommend optimizations |
| [`/util:create-architecture-documentation`](util/create-architecture-documentation.md) | Generate comprehensive architecture documentation with diagrams, ADRs, and interactive visualization |
| [`/util:learning-evolve`](util/learning-evolve.md) | Run pattern detection on session observations to extract and reinforce instincts |
| [`/util:learning-promote`](util/learning-promote.md) | Promote a project-scoped instinct to global scope for cross-project reuse |
| [`/util:learning-status`](util/learning-status.md) | Show Coco learning system status — instinct counts, observation stats, and detection summary |
| [`/util:refactor-code`](util/refactor-code.md) | Use when the user asks to refactor a file, module, or scope while preserving behaviour, for example /util refactor-code src/auth. Fills test gaps first, refacto |
| [`/util:self-eval`](util/self-eval.md) | Run post-output self-evaluation scoring on correctness, clarity, actionability, and conciseness |
| [`/util:ss`](util/ss.md) | View the latest N screenshots from Desktop (default 1) |

## Generated SI commands

At install time, the Super Intelligence generators write **342 slash commands** locally on your machine from [`systems/superintelligence/registry.json`](../systems/superintelligence/registry.json) (nothing is uploaded):

- **Cross-team meta commands (17):** `/SI` (dispatcher), `/SI-Orchestrate`, plus 15 cross-team action verbs generated by [`build_meta_commands.py`](../systems/superintelligence/scripts/build_meta_commands.py): `/SI-Analyse`, `/SI-Decide`, `/SI-Review`, `/SI-Re-Analyse`, `/SI-Pre-Mortem`, `/SI-Post-Mortem`, `/SI-Full-Cycle`, `/SI-Tradeoff`, `/SI-Plan`, `/SI-Design`, `/SI-Vote`, `/SI-Debug`, `/SI-Stress-Test`, `/SI-Defend`, `/SI-Roast`.
- **Per-team commands (325 = 13 teams × 25):** for each team prefix below, [`build_commands.py`](../systems/superintelligence/ai/scripts/build_commands.py) generates the dispatcher (`/SI-<Prefix>`), `-Orchestrate`, 15 action verbs (`-Analyse`, `-Decide`, `-Review`, `-Re-Analyse`, `-Pre-Mortem`, `-Post-Mortem`, `-Full-Cycle`, `-Tradeoff`, `-Plan`, `-Design`, `-Vote`, `-Debug`, `-Stress-Test`, `-Defend`, `-Roast`), 4 identity verbs (`-Ask`, `-Huddle`, `-Meeting`, `-Read`), 1 roster verb (`-Recruit`), and 3 maintenance verbs (`-Refresh`, `-VoiceCheck`, `-Verify`).
- **Debate mode:** append `--debate` to run reacting rounds with named dissent.

| Department | Prefix | Commands | Skill |
|------------|--------|---------:|-------|
| AI Super Intelligence Team | `/SI-AI-*` | 25 | [`ai`](../systems/superintelligence/ai/SKILL.md) |
| Climate & Energy Super Intelligence Team | `/SI-Climate-*` | 25 | [`climate-energy`](../systems/superintelligence/climate-energy/SKILL.md) |
| Data & Analytics Super Intelligence Team | `/SI-Data-*` | 25 | [`data-analytics`](../systems/superintelligence/data-analytics/SKILL.md) |
| Education & EdTech Super Intelligence Team | `/SI-Edu-*` | 25 | [`education-edtech`](../systems/superintelligence/education-edtech/SKILL.md) |
| Engineering Super Intelligence Team | `/SI-Eng-*` | 25 | [`engineering`](../systems/superintelligence/engineering/SKILL.md) |
| Finance Super Intelligence Team | `/SI-Fin-*` | 25 | [`finance`](../systems/superintelligence/finance/SKILL.md) |
| Sales, GTM & Marketing Super Intelligence Team | `/SI-GTM-*` | 25 | [`gtm`](../systems/superintelligence/gtm/SKILL.md) |
| Healthcare & Life Sciences Super Intelligence Team | `/SI-Health-*` | 25 | [`healthcare-life-sciences`](../systems/superintelligence/healthcare-life-sciences/SKILL.md) |
| Legal & IP Super Intelligence Team | `/SI-Legal-*` | 25 | [`legal-ip`](../systems/superintelligence/legal-ip/SKILL.md) |
| Product & Design Super Intelligence Team | `/SI-PD-*` | 25 | [`product-design`](../systems/superintelligence/product-design/SKILL.md) |
| Risk & Compliance (GRC) Super Intelligence Team | `/SI-GRC-*` | 25 | [`risk-compliance`](../systems/superintelligence/risk-compliance/SKILL.md) |
| Strategy Super Intelligence Team | `/SI-Strat-*` | 25 | [`strategy`](../systems/superintelligence/strategy/SKILL.md) |
| Trading Super Intelligence Team | `/SI-Trade-*` | 25 | [`trading`](../systems/superintelligence/trading/SKILL.md) |

Department persona counts and disclaimer: [`docs/personas/INDEX.md`](../docs/personas/INDEX.md).
