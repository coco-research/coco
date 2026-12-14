# Skills Index

Auto-generated. Run `python3 scripts/build-index.py` to refresh.

**Total: 241 skills** — 89 core, 152 across 8 bundles. A default Claude Code install delivers **203** of these skills (see [`docs/delivered-counts.json`](../docs/delivered-counts.json) and [`adapters/INDEX.md`](../adapters/INDEX.md)).

Related indexes: [Commands](../commands/INDEX.md) · [Personas](../docs/personas/INDEX.md) · [Systems](../systems/INDEX.md) · [Agents](../agents/INDEX.md)

## Design (15)

| Skill | Description |
|-------|-------------|
| [ai-marketing-videos](ai-marketing-videos/SKILL.md) | Create AI marketing videos for ads, promos, product launches, and brand content. Models: Veo, Seedance, Wan, FLUX for visuals, Kokoro for voiceover. Types: prod |
| [axiom-liquid-glass](axiom-liquid-glass/SKILL.md) | Use when implementing, reviewing, or debugging Apple Liquid Glass: iOS 26+ adoption, Regular vs Clear variants, tinting, scroll edge effects, or an iOS-native r |
| [clone-website](clone-website/SKILL.md) | Clone any website into a pixel-perfect single-file HTML prototype. Extracts design tokens, assets, CSS computed styles, interaction patterns, and content via Pl |
| [coco-ads](coco-ads/SKILL.md) | Turn the project you just shipped into a short, polished, shareable launch video (an "ad") using HyperFrames. Use when someone says "/coco-ads", "make a launch  |
| [coco-diagram](coco-diagram/SKILL.md) | Use for architecture, current-state, process, data-flow, medallion, or DP diagrams, including redrawing .drawio and Mermaid sources. Creates branded flowchart,  |
| [design-taste-frontend](design-taste-frontend/SKILL.md) | Use when the user asks for a landing page, marketing site, portfolio, or redesign, not dashboards or data tables. Infers a design read, sets the three dials, pi |
| [frontend-design](frontend-design/SKILL.md) | Create distinctive, production-grade frontend interfaces with high design quality. Use this skill when the user asks to build web components, pages, artifacts,  |
| [journey-map](journey-map/SKILL.md) | Loads full context for a React Flow (@xyflow/react) user journey mapping project. Use when working on, extending, debugging, or building features for the journe |
| [redesign-existing-projects](redesign-existing-projects/SKILL.md) | Use when the user asks to make an existing website or app look premium, remove generic AI-looking design, or polish a UI without changing functionality. Audits  |
| [scroll-world](scroll-world/SKILL.md) | Build an immersive scroll-scrubbed "fly through the world" landing page for any industry or brand using Higgsfield. As the visitor scrolls, a pre-rendered camer |
| [swiftui-liquid-glass](swiftui-liquid-glass/SKILL.md) | Implement, review, or improve SwiftUI features using the iOS 26+ Liquid Glass API. Use when asked to adopt Liquid Glass in new SwiftUI UI, refactor an existing  |
| [tailwind-patterns](tailwind-patterns/SKILL.md) | Tailwind CSS v4 principles. CSS-first configuration, container queries, modern patterns, design token architecture. Use when building with Tailwind v4 or migrat |
| [ui-ux-pro-max](ui-ux-pro-max/SKILL.md) | Use when designing, building or reviewing UI/UX for a web or mobile app: picking styles, color palettes, typography, layout, animation or charts, or checking ac |
| [visual-explainer](visual-explainer/SKILL.md) | Generate self-contained HTML visual explanations for systems, code changes, plans, data, and technical concepts. Use for diagrams, architecture overviews, diff  |
| [web-design-guidelines](web-design-guidelines/SKILL.md) | Review UI code for Web Interface Guidelines compliance. Use when asked to "review my UI", "check accessibility", "audit design", "review UX", or "check my site  |

## Engineering (22)

| Skill | Description |
|-------|-------------|
| [agent-lightning](agent-lightning/SKILL.md) | Train and optimize AI agents using Microsoft's Agent Lightning framework with reinforcement learning. Use when setting up agent training, instrumenting agents w |
| [api-design-principles](api-design-principles/SKILL.md) | Use when designing a new REST or GraphQL API, reviewing an API spec before implementation, setting team API standards, or migrating REST to GraphQL. Covers reso |
| [arch-index](arch-index/SKILL.md) | Build and validate .arch/index.json — a committed map from each architectural component of this repository to the real directories and files that implement it,  |
| [browser-automation](browser-automation/SKILL.md) | Use when the agent must open a URL, fill a form, click through a flow, screenshot a page, or extract data from a live page. Covers two providers (agent-browser  |
| [c4-architecture](c4-architecture/SKILL.md) | Generate architecture documentation using C4 model Mermaid diagrams. Use when asked to create architecture diagrams, document system architecture, visualize sof |
| [coco-ship](coco-ship/SKILL.md) | Use when finished work needs to reach a coco-managed repository (coco-research/coco or similar) — verifies branch state, commits, pushes through the corporate D |
| [code-verification](code-verification/SKILL.md) | Use after every code change, after writing tests, or before marking a task complete, and when the user says verify, quality gate, or audit code. Runs a 7-catego |
| [expo-api-routes](expo-api-routes/SKILL.md) | Use when adding server-side API routes to an Expo Router app (+api.ts files) for secrets, database access, third-party proxies, webhooks, CORS, or EAS Hosting d |
| [finishing-a-development-branch](finishing-a-development-branch/SKILL.md) | Use when implementation is done and tests pass and the user must choose to merge locally, open a PR, keep the branch, or discard it. Presents those four options |
| [generate-tests](generate-tests/SKILL.md) | Use when asked to generate tests for a file, module or component, to raise coverage, or to bootstrap a suite for untested code. Detects the project's test frame |
| [maker-mdap](maker-mdap/SKILL.md) | Knowledge base from "Solving a Million-Step LLM Task with Zero Errors" (Meyerson, Paolo, Dailey, Shahrzad, Francon, Hayes, Qiu, Hodjat, Miikkulainen — arXiv:251 |
| [media-memory](media-memory/SKILL.md) | Use when the user sends or generates an image, screenshot, video, audio or file and wants it saved, or asks to find past media (that diagram, the mockup from la |
| [openai-agents](openai-agents/SKILL.md) | Build AI applications with OpenAI Agents SDK - text agents, voice agents, multi-agent handoffs, tools with Zod schemas, guardrails, and streaming. Prevents 11 d |
| [openai-api](openai-api/SKILL.md) | Use when implementing GPT chat, streaming, function calling, embeddings for RAG, images, audio or batch jobs, or troubleshooting 429 rate limits and API or Type |
| [OpenAI Apps MCP](openai-apps-mcp/SKILL.md) | Build ChatGPT apps with MCP servers on Cloudflare Workers. Extend ChatGPT with custom tools and interactive widgets (HTML/JS UI).  Use when: developing ChatGPT  |
| [openai-whisper](openai-whisper/SKILL.md) | Speech-to-text transcription via OpenAI Whisper. Supports two modes — Local CLI (no API key, runs on-device) and Cloud API (fast, scalable, requires OPENAI_API_ |
| [receiving-code-review](receiving-code-review/SKILL.md) | Use when receiving code review feedback, before implementing suggestions, especially if feedback seems unclear or technically questionable - requires technical  |
| [requesting-code-review](requesting-code-review/SKILL.md) | Use when completing tasks, implementing major features, or before merging to verify work meets requirements |
| [test-driven-development](test-driven-development/SKILL.md) | Use when implementing any feature or bugfix, before writing implementation code |
| [using-git-worktrees](using-git-worktrees/SKILL.md) | Use when starting feature work that needs isolation from current workspace or before executing implementation plans - creates isolated git worktrees with smart  |
| [vercel-react-best-practices](vercel-react-best-practices/SKILL.md) | Pointer to the upstream skill for React and Next.js performance work (data fetching, bundle size, re-renders), installed from upstream. |
| [voice-ai](voice-ai/SKILL.md) | Pointer to the upstream skill for building voice agents with speech-to-speech and STT-LLM-TTS pipelines, installed from upstream. |

## Foundational (12)

| Skill | Description |
|-------|-------------|
| [brainstorming](brainstorming/SKILL.md) | You MUST use this before any creative work - creating features, building components, adding functionality, or modifying behavior. Explores user intent, requirem |
| [coco](coco/SKILL.md) | Use when the user invokes /coco or /coco!, says catch me up, or asks what needs attention, a project status, their todos, decisions or people. Renders the PM da |
| [dispatching-parallel-agents](dispatching-parallel-agents/SKILL.md) | Use when facing 2+ independent tasks that can be worked on without shared state or sequential dependencies |
| [executing-plans](executing-plans/SKILL.md) | Use when you have a written implementation plan to execute in a separate session with review checkpoints |
| [karpathy-guidelines](karpathy-guidelines/SKILL.md) | Pointer to the upstream skill for behavioural guidelines that reduce common LLM coding mistakes, installed from upstream. |
| [subagent-driven-development](subagent-driven-development/SKILL.md) | Use when executing implementation plans with independent tasks in the current session |
| [systematic-debugging](systematic-debugging/SKILL.md) | Use when encountering any bug, test failure, or unexpected behavior, before proposing fixes |
| [ultra-think](ultra-think/SKILL.md) | Use when facing architectural decisions, complex trade-offs, strategic technology choices, or scaling and migration questions that deserve more than a quick ans |
| [using-superpowers](using-superpowers/SKILL.md) | Use when starting any conversation - establishes how to find and use skills, requiring Skill tool invocation before ANY response including clarifying questions |
| [verification-before-completion](verification-before-completion/SKILL.md) | Use when about to claim work is complete, fixed, or passing, before committing or creating PRs - requires running verification commands and confirming output be |
| [workflow-routing](workflow-routing/SKILL.md) | Use when starting any task, before invoking any other skill or GSD command, to route between Superpowers skills and GSD commands from project state and task sco |
| [writing-plans](writing-plans/SKILL.md) | Use when you have a spec or requirements for a multi-step task, before touching code |

## Meta (10)

| Skill | Description |
|-------|-------------|
| [agent-self-eval](agent-self-eval/SKILL.md) | Post-run self-evaluation system that scores agent output on correctness, clarity, actionability, and conciseness. Use after /team runs, skill executions, or whe |
| [cli-anything](cli-anything/SKILL.md) | Wrap any command-line tool into a JSON-emitting agent skill. Use when you want to make a CLI reliably callable and parseable by an AI agent — introspect its --h |
| [coco-cli](coco-cli/SKILL.md) | Install, update, version-check, or uninstall the Coco open-core AI workflow framework via bin/coco.js. Use when setting up Coco on a machine, checking out the p |
| [coco-loop](coco-loop/SKILL.md) | Start a safe, governed autonomous loop from a plain-language goal. Use when the user says /coco-loop, "run an autonomous loop", "keep my build green for N hours |
| [context-budget](context-budget/SKILL.md) | Audit token consumption across agents, skills, MCP servers, and rules. Identifies bloat, redundant components, and produces prioritized token-savings recommenda |
| [find-skills](find-skills/SKILL.md) | Helps users discover and install agent skills when they ask questions like "how do I do X", "find a skill for X", "is there a skill that can...", or express int |
| [goal](goal/SKILL.md) | Persistent project goal that survives across sessions and tools, with continuous-execution loop semantics. Use when someone asks to "set a goal", "what is my go |
| [skill-creator](skill-creator/SKILL.md) | Use when the user asks to create, scaffold, update or package a skill, or asks how skill frontmatter, progressive disclosure or bundled resources should be stru |
| [skill-evolution](skill-evolution/SKILL.md) | Use when running, reviewing or changing coco's self-evolution cycle: the 30-day loop that observes how skills are actually used, proposes evidence-backed edits  |
| [writing-skills](writing-skills/SKILL.md) | Use when creating new skills, editing existing skills, or verifying skills work before deployment |

## Ops (7)

| Skill | Description |
|-------|-------------|
| [pmstudio-arb](arb-review/SKILL.md) | Generate an Architecture Review Board (ARB) presentation in a standard 11-slide format. Use when someone asks to "create an ARB deck", "architecture review pres |
| [pmstudio-dr](dr-plan/SKILL.md) | Generate a Disaster Recovery plan with RTO/RPO targets. Use when someone asks to "create a DR plan", "disaster recovery", "business continuity", or "RTO RPO". D |
| [pmstudio-irp](irp/SKILL.md) | Use when the user asks for an incident response plan, IRP, escalation matrix or incident playbook. Writes an offline HTML plan with severities, escalation conta |
| [local-llm](local-llm/SKILL.md) | Use when working with this machine's local LLM setup (LM Studio + mlx-dspark) -- checking status, changing context window, diagnosing a reasoning hang or dead r |
| [pmstudio-nfr](nfr-tracker/SKILL.md) | Detailed completeness audit of all project documents. Use when someone asks "are we ready for production", "audit our docs", "readiness check", "nfr tracker", o |
| [publish-safety-check](publish-safety-check/SKILL.md) | Use when checking a PR description, commit message, release note, README, or issue comment before it goes public to catch secrets, machine paths, emails, intern |
| [pmstudio-recovery](recovery-plan/SKILL.md) | Generate detailed service restoration runbooks with step-by-step procedures. Use when someone asks to "create recovery procedures", "restoration runbook", "reco |

## PM (10)

| Skill | Description |
|-------|-------------|
| [ai-product](ai-product/SKILL.md) | Use when building AI features into a product: LLM integration, RAG pipelines, guardrails, streaming, AI UX, prompt engineering, or AI cost control. Treats promp |
| [pmstudio-changelog](change-log/SKILL.md) | Create or update a structured change log for a product or platform. Use when someone asks to "create a change log", "log this change", "what changed", "update t |
| [pmstudio-sync](doc-sync/SKILL.md) | Use when linked docs drift, when a source file changes and downstream PRDs, decks, or notes must follow, or when a .sync-report.md exists. Diffs the proposed ed |
| [pmstudio-meeting-notes](meeting-notes/SKILL.md) | Generate structured meeting notes from transcripts or pasted text. Use when someone says "meeting notes", "process this transcript", "summarize this call", "not |
| [pmstudio](pmstudio/SKILL.md) | PM Studio command center. Use for a quick overview of available commands and document inventory. Use when someone says "pmstudio", "show commands", "what can I  |
| [prd-generator](prd-generator/SKILL.md) | Generate comprehensive Product Requirements Documents (PRDs) for product managers. Use this skill when users ask to "create a PRD", "write product requirements" |
| [prd-mastery](prd-mastery/SKILL.md) | Pointer to the upstream skill for writing PRDs grounded in the existing repo, with a fixed output folder, installed from upstream. |
| [project-docs](project-docs/SKILL.md) | Use when starting a new project, onboarding to an existing product, or auditing an existing folder structure against the standard. Scaffolds the 16-document set |
| [pmstudio-comms](stakeholder-comms/SKILL.md) | Generate templated stakeholder communications from project context. Use when someone asks to "write a go-live email", "create a status update", "onboard someone |
| [task-prd-creator](task-prd-creator/SKILL.md) | Use when the user says I want to add X, implement Y, create a task for Z, or plan this feature. Writes a task file plus a PRD under .agent/, links them, and wai |

## Unspecified (13)

| Skill | Description |
|-------|-------------|
| [context-degradation](context-degradation/SKILL.md) | This skill should be used for diagnosing and mitigating context degradation: lost-in-middle failures, context poisoning, context clash, context confusion, atten |
| [humanizer](humanizer/SKILL.md) | Rewrite AI-sounding text so it reads like the writer without changing what it says. Use when editing or reviewing prose for AI tells: not-X-but-Y contrasts, one |
| [impeccable](impeccable/SKILL.md) | Use when the user wants to design, redesign, shape, critique, audit, polish, clarify, distill, harden, optimize, adapt, animate, colorize, extract, or otherwise |
| [interview-me](interview-me/SKILL.md) | Extracts what the user actually wants instead of what they think they should want. Achieves this through one-question-at-a-time interview until ~95% confidence  |
| [memory-systems](memory-systems/SKILL.md) | This skill should be used for persistent semantic memory in agent systems: cross-session knowledge retention, entity tracking, temporal validity, graph or vecto |
| [officecli](officecli/SKILL.md) | Create, analyze, proofread, and modify Office documents (.docx, .xlsx, .pptx) using the officecli CLI tool. Use when the user wants to create, inspect, check fo |
| [ponytail](ponytail/SKILL.md) | Forces the laziest solution that actually works, simplest, shortest, most minimal. Channels a senior dev who has seen everything: question whether the task need |
| [ponytail-audit](ponytail-audit/SKILL.md) | Whole-repo audit for over-engineering. Like ponytail-review, but scans the entire codebase instead of a diff: a ranked list of what to delete, simplify, or repl |
| [ponytail-debt](ponytail-debt/SKILL.md) | Harvest every `ponytail:` comment in the codebase into a debt ledger, so the deliberate shortcuts and deferrals ponytail leaves behind get tracked instead of ro |
| [ponytail-gain](ponytail-gain/SKILL.md) | Show ponytail's measured impact as a compact scoreboard: less code, less cost, more speed, from the benchmark medians. One-shot display, not a persistent mode,  |
| [ponytail-help](ponytail-help/SKILL.md) | Quick-reference card for all ponytail modes, skills, and commands. One-shot display, not a persistent mode. Trigger: /ponytail-help, "ponytail help", "what pony |
| [ponytail-review](ponytail-review/SKILL.md) | Code review focused exclusively on over-engineering. Finds what to delete: reinvented standard library, unneeded dependencies, speculative abstractions, dead fl |
| [spec-driven-development](spec-driven-development/SKILL.md) | Creates specs before coding. Use when starting a new project, feature, or significant change and no specification exists yet. Use when drafting a PRD or require |

## Bundle: brain (6 skills)

| Skill | Description |
|-------|-------------|
| [brain](../systems/brain/skills/brain/SKILL.md) | Use when the user says brain, project knowledge, what do we know about, open tasks, or recent decisions, or runs /brain or /brain-update. SQLite project_brain.d |
| [brain:export](../systems/brain/skills/brain-export/SKILL.md) | Use when the user asks to refresh CLAUDE.local.md, regenerate project context, or after a brain-update session flush. Rewrites only the sentinel-delimited auto- |
| [brain:init](../systems/brain/skills/brain-init/SKILL.md) | Use when setting up project memory in a new folder or on the first brain:init in a project. Creates project_brain.db, registers the project, and bootstraps it f |
| [brain:rescan](../systems/brain/skills/brain-rescan/SKILL.md) | Use when project files changed since the last brain scan, CLAUDE.local.md was updated, or a periodic refresh is due. Rescans incrementally, writes new entities, |
| [brain:update](../systems/brain/skills/brain-update/SKILL.md) | End-of-session brain flush. Scans the full conversation, extracts all new entities, decisions, tasks, events, relationships, and updates, presents a summary, an |
| [brain:wiki](../systems/brain/skills/brain-wiki/SKILL.md) | Use when the user asks for a knowledge article, wiki page, or entity summary from the brain, or wants to search, list, or review merges across brain DB articles |

## Bundle: cognee (3 skills)

| Skill | Description |
|-------|-------------|
| [cognee](../systems/cognee/skills/cognee/SKILL.md) | Use when the user says 'cognee', asks about knowledge graph or graph memory, wants to switch memory backends, or needs a status check, dataset init, or graph vi |
| [cognee:recall](../systems/cognee/skills/cognee-recall/SKILL.md) | Use when the user says 'cognee recall', 'search memory', 'what do we know about', 'find related', or 'graph search'. Runs semantic, graph, and lexical search ac |
| [cognee:store](../systems/cognee/skills/cognee-store/SKILL.md) | Use when the user says 'cognee store', 'push to cognee', 'save to graph', 'remember this' or 'log this decision', or when session decisions must be stored. Writ |

## Bundle: cursor (5 skills)

| Skill | Description |
|-------|-------------|
| [create-rule](../adapters/cursor/skills/create-rule/SKILL.md) | Create Cursor rules for persistent AI guidance. Use when the user wants to create a rule, add coding standards, set up project conventions, configure file-speci |
| [create-skill](../adapters/cursor/skills/create-skill/SKILL.md) | Guides users through creating effective Agent Skills for Cursor. Use when the user wants to create, write, or author a new skill, or asks about skill structure, |
| [create-subagent](../adapters/cursor/skills/create-subagent/SKILL.md) | Create custom subagents for specialized AI tasks. Use when the user wants to create a new type of subagent, set up task-specific agents, configure code reviewer |
| [migrate-to-skills](../adapters/cursor/skills/migrate-to-skills/SKILL.md) | Convert 'Applied intelligently' Cursor rules (.cursor/rules/*.mdc) and slash commands (.cursor/commands/*.md) to Agent Skills format (.cursor/skills/). Use when |
| [update-cursor-settings](../adapters/cursor/skills/update-cursor-settings/SKILL.md) | Modify Cursor/VSCode user settings in settings.json. Use when the user wants to change editor settings, preferences, configuration, themes, font size, tab size, |

## Bundle: gsd (68 skills)

| Skill | Description |
|-------|-------------|
| [gsd-add-backlog](../systems/gsd/skills/gsd-add-backlog/SKILL.md) | Use when the user wants to park an idea or feature request that is not ready for active planning, or says add it to the backlog. Writes a 999.x entry to ROADMAP |
| [gsd-add-phase](../systems/gsd/skills/gsd-add-phase/SKILL.md) | Use when the user asks to add a phase, feature, or scope to the end of the current milestone roadmap. Adds the next sequential phase directory, updates ROADMAP. |
| [gsd-add-tests](../systems/gsd/skills/gsd-add-tests/SKILL.md) | Use when a completed phase needs unit or E2E tests, or the user asks to add tests for phase N. Classifies implementation files into TDD, E2E, or skip, gets plan |
| [gsd-add-todo](../systems/gsd/skills/gsd-add-todo/SKILL.md) | Use when an idea, task, or issue surfaces mid-session and the user wants it captured as a todo instead of doing it now. Infers the area, checks duplicates, and  |
| [gsd-analyze-dependencies](../systems/gsd/skills/gsd-analyze-dependencies/SKILL.md) | Use before /gsd-manager to fill in missing Depends on fields in ROADMAP.md. Analyzes file overlap, semantic dependencies and data flow between phases, then sugg |
| [gsd-audit-fix](../systems/gsd/skills/gsd-audit-fix/SKILL.md) | Use after /gsd-audit-uat when the user wants the findings fixed, not just listed. Classifies each issue as auto-fixable or manual and fixes the auto-fixable one |
| [gsd-audit-milestone](../systems/gsd/skills/gsd-audit-milestone/SKILL.md) | Use before archiving a milestone, or when the user asks whether a milestone met its definition of done. Aggregates phase VERIFICATION.md files, tech debt and de |
| [gsd-audit-uat](../systems/gsd/skills/gsd-audit-uat/SKILL.md) | Use when the user asks what UAT or verification items are still outstanding across phases, or wants a prioritized manual test plan. Scans every phase for pendin |
| [gsd-autonomous](../systems/gsd/skills/gsd-autonomous/SKILL.md) | Use when the user says run the rest autonomously, overnight, or hands-off through the remaining phases. Runs discuss, plan, execute per phase, pausing only for  |
| [gsd-check-todos](../systems/gsd/skills/gsd-check-todos/SKILL.md) | Use when the user asks what is pending, what to do next, or to list todos (optionally filtered by area). Lists pending todos, loads full context for the selecte |
| [gsd-cleanup](../systems/gsd/skills/gsd-cleanup/SKILL.md) | Use when .planning/phases/ has accumulated directories from completed milestones. Shows a dry-run of what moves to .planning/milestones/v{X.Y}-phases/ and archi |
| [gsd-code-review](../systems/gsd/skills/gsd-code-review/SKILL.md) | Use after a phase's code is written, or when the user asks to review changed files for bugs, security issues, or quality. Spawns the gsd-code-reviewer agent at  |
| [gsd-code-review-fix](../systems/gsd/skills/gsd-code-review-fix/SKILL.md) | Use after gsd-code-review has written REVIEW.md, when you want its Critical and Warning findings fixed. Spawns the fixer agent, commits each fix atomically and  |
| [gsd-complete-milestone](../systems/gsd/skills/gsd-complete-milestone/SKILL.md) | Use when every phase in a milestone is complete and the user wants to archive it, tag the release, and start the next version. Archives roadmap and requirements |
| [gsd-debug](../systems/gsd/skills/gsd-debug/SKILL.md) | Use when a bug, failing test, or unexpected behaviour needs investigation, especially across sessions or context resets. Isolates it in a debugger subagent with |
| [gsd-discuss-phase](../systems/gsd/skills/gsd-discuss-phase/SKILL.md) | Use when a phase has unresolved decisions before planning and no CONTEXT.md exists. Asks adaptive questions on the phase's gray areas and writes {phase_num}-CON |
| [gsd-do](../systems/gsd/skills/gsd-do/SKILL.md) | Use when you know what you want but not which /gsd-* command to run. Routes freeform text to the best matching GSD command, confirms the match, then hands off w |
| [gsd-docs-update](../systems/gsd/skills/gsd-docs-update/SKILL.md) | Use when the user asks to generate, update, refresh or verify project documentation, or to check that docs still match the codebase. Writes up to 9 doc files, e |
| [gsd-execute-phase](../systems/gsd/skills/gsd-execute-phase/SKILL.md) | Use when the user wants to execute a phase's plans, resume the remaining plans, or run only one wave. Discovers plans, groups them into dependency waves, spawns |
| [gsd-explore](../systems/gsd/skills/gsd-explore/SKILL.md) | Use when the user wants to think through an idea before committing to a plan, e.g. /gsd-explore auth strategy. Runs a Socratic session, optionally spawns resear |
| [gsd-fast](../systems/gsd/skills/gsd-fast/SKILL.md) | Use for a trivial task the user can describe in one sentence: a typo, config change, small refactor or forgotten commit. Executes inline with no subagents and n |
| [gsd-forensics](../systems/gsd/skills/gsd-forensics/SKILL.md) | Use when a GSD run failed, stalled, or produced the wrong result and the cause is unclear. Reads git history and .planning/ state and phase artifacts to diagnos |
| [gsd-health](../systems/gsd/skills/gsd-health/SKILL.md) | Use when .planning/ looks inconsistent, files are missing, or state seems wrong. Validates .planning/ integrity, reports missing files, bad config, and orphaned |
| [gsd-help](../systems/gsd/skills/gsd-help/SKILL.md) | Use when the user asks what GSD commands exist or how to use GSD. Outputs the complete GSD command reference verbatim, with no project analysis, status, or next |
| [gsd-import](../systems/gsd/skills/gsd-import/SKILL.md) | Use when the user wants to bring an external plan file into GSD planning, or passes --from <filepath>. Detects conflicts against PROJECT.md decisions, writes it |
| [gsd-insert-phase](../systems/gsd/skills/gsd-insert-phase/SKILL.md) | Use when urgent work surfaces mid-milestone and must land between two planned phases without renumbering the roadmap. Inserts it as a decimal phase such as 72.1 |
| [gsd-intel](../systems/gsd/skills/gsd-intel/SKILL.md) | Use when the user asks what the codebase intel knows, or runs /gsd-intel query, status, diff, or refresh. Queries or rebuilds the .planning/intel/ files, and st |
| [gsd-join-discord](../systems/gsd/skills/gsd-join-discord/SKILL.md) | Use when the user asks where to get help, how to join the GSD community, or where to report a problem. Displays the Discord invite link and what the server is f |
| [gsd-list-phase-assumptions](../systems/gsd/skills/gsd-list-phase-assumptions/SKILL.md) | Use when the user wants to see what the agent assumes about a phase's approach, order, scope, risks and dependencies before planning starts, instead of running  |
| [gsd-list-workspaces](../systems/gsd/skills/gsd-list-workspaces/SKILL.md) | Use when the user asks which GSD workspaces exist, or where their isolated work lives. Scans the workspaces root for WORKSPACE.md manifests and prints name, pat |
| [gsd-manager](../systems/gsd/skills/gsd-manager/SKILL.md) | Use when the user wants a dashboard of all phases or to run more than one phase in parallel. Shows phase status with recommended next actions, runs discuss inli |
| [gsd-map-codebase](../systems/gsd/skills/gsd-map-codebase/SKILL.md) | Use when onboarding to an unfamiliar codebase, before a major refactor, on a brownfield project before /gsd-new-project, or to refresh .planning/codebase/. Spaw |
| [gsd-milestone-summary](../systems/gsd/skills/gsd-milestone-summary/SKILL.md) | Use when onboarding someone to a finished milestone or preparing a team review. Reads ROADMAP, REQUIREMENTS, CONTEXT, SUMMARY, and VERIFICATION artifacts into o |
| [gsd-new-milestone](../systems/gsd/skills/gsd-new-milestone/SKILL.md) | Use when the current milestone has shipped and it is time to scope the next one, or when the user asks to start a new milestone. Updates PROJECT.md, then runs q |
| [gsd-new-project](../systems/gsd/skills/gsd-new-project/SKILL.md) | Use when starting GSD in a repo that has no .planning/ yet, or the user wants a new project set up. Questioning, optional research, requirements, and roadmap pr |
| [gsd-new-workspace](../systems/gsd/skills/gsd-new-workspace/SKILL.md) | Use when you need an isolated copy of one or more repos with its own .planning/, or want to work on several repos in parallel. Creates worktrees or clones plus  |
| [gsd-next](../systems/gsd/skills/gsd-next/SKILL.md) | Use to keep moving without inspecting progress, or when the user asks what is next in the GSD workflow. Reads STATE.md, ROADMAP.md and phase dirs to invoke the  |
| [gsd-note](../systems/gsd/skills/gsd-note/SKILL.md) | Use when the user says note this, jot this down, asks to list my notes, or wants a note promoted to a todo. Appends a timestamped note file in one Write with on |
| [gsd-pause-work](../systems/gsd/skills/gsd-pause-work/SKILL.md) | Use when the user wants to pause work mid-phase or hand it off to a new session. Writes .continue-here.md with position, completed and remaining work, decisions |
| [gsd-plan-milestone-gaps](../systems/gsd/skills/gsd-plan-milestone-gaps/SKILL.md) | Use when a milestone audit reported gaps and you want the fix phases created in one pass. Reads MILESTONE-AUDIT.md, groups gaps into phases, adds them to ROADMA |
| [gsd-plan-phase](../systems/gsd/skills/gsd-plan-phase/SKILL.md) | Use after a phase has been discussed, or when the user asks for a PLAN.md for a roadmap phase. Researches, spawns gsd-planner, verifies with gsd-plan-checker, a |
| [gsd-plant-seed](../systems/gsd/skills/gsd-plant-seed/SKILL.md) | Capture a forward-looking idea with trigger conditions — surfaces automatically at the right milestone |
| [gsd-pr-branch](../systems/gsd/skills/gsd-pr-branch/SKILL.md) | Use when opening a pull request and the diff is cluttered with .planning/ commits. Creates a clean branch filtered of GSD planning artifacts so reviewers see on |
| [gsd-profile-user](../systems/gsd/skills/gsd-profile-user/SKILL.md) | Use when the user asks to profile how they work, adapt assistant responses to them, or refresh an existing developer profile. Generates USER-PROFILE.md from ses |
| [gsd-progress](../systems/gsd/skills/gsd-progress/SKILL.md) | Use when the user asks where the project stands, what to do next, or to resume after a break. Summarizes recent work and what is ahead, then routes to executing |
| [gsd-quick](../systems/gsd/skills/gsd-quick/SKILL.md) | Use when the user wants a small, ad-hoc change handled with GSD guarantees (atomic commits, STATE.md) but without the full pipeline. Tasks land in .planning/qui |
| [gsd-reapply-patches](../systems/gsd/skills/gsd-reapply-patches/SKILL.md) | Use after a GSD update, when local modifications were backed up to gsd-local-patches/ and must be merged back. Three-way compares the pristine baseline, the bac |
| [gsd-remove-phase](../systems/gsd/skills/gsd-remove-phase/SKILL.md) | Use when a planned but unstarted phase should come off the roadmap. Removes the phase, renumbers the phases after it into a clean sequence, and commits the chan |
| [gsd-remove-workspace](../systems/gsd/skills/gsd-remove-workspace/SKILL.md) | Use when a finished GSD workspace and its worktrees should be deleted. Confirms first, runs git worktree remove for each member repo, and refuses if any repo ha |
| [gsd-research-phase](../systems/gsd/skills/gsd-research-phase/SKILL.md) | Use when you want phase research without planning: to investigate before deciding a phase is feasible, or to re-research after a plan already exists. Standalone |
| [gsd-resume-work](../systems/gsd/skills/gsd-resume-work/SKILL.md) | Use when you resume work and the last session ended mid-phase, a .continue-here checkpoint exists, or a PLAN has no SUMMARY. Restores STATE.md context, shows st |
| [gsd-review](../systems/gsd/skills/gsd-review/SKILL.md) | Use when a phase plan should be peer-reviewed by other AI CLIs before execution, or the user asks for a cross-AI review. Invokes Gemini, Claude, Codex, or OpenC |
| [gsd-review-backlog](../systems/gsd/skills/gsd-review-backlog/SKILL.md) | Use when 999.x backlog items need triage, or the user asks to review, promote, or prune the backlog. Shows each item with its accumulated context, promotes chos |
| [gsd-scan](../systems/gsd/skills/gsd-scan/SKILL.md) | Use when you need a quick read on one subsystem instead of a full /gsd-map-codebase run, or the user asks to scan tech, arch, quality, or concerns. Spawns one m |
| [gsd-secure-phase](../systems/gsd/skills/gsd-secure-phase/SKILL.md) | Use to re-verify the threat mitigations of a phase that already shipped, or when the user asks to audit SECURITY.md. Audits an existing SECURITY.md, runs from a |
| [gsd-session-report](../systems/gsd/skills/gsd-session-report/SKILL.md) | Use when a session ends and the user wants a summary of what was done and what it cost. Writes a shareable SESSION_REPORT.md with outcomes, work performed and e |
| [gsd-set-profile](../systems/gsd/skills/gsd-set-profile/SKILL.md) | Use when the user wants to switch the GSD model profile for agents: quality, balanced, budget, or inherit. Runs the gsd-tools config-set-model-profile command a |
| [gsd-settings](../systems/gsd/skills/gsd-settings/SKILL.md) | Use when the user wants to turn GSD workflow steps on or off or to change the model profile. Prompts for model, research, plan_check, verifier, and branching, t |
| [gsd-ship](../systems/gsd/skills/gsd-ship/SKILL.md) | Use after /gsd-verify-work passes, when the work should become a PR. Pushes the branch, creates the PR with an auto-generated body, optionally triggers review,  |
| [gsd-stats](../systems/gsd/skills/gsd-stats/SKILL.md) | Use when the user asks how big the project is, what has shipped, or for project statistics. Reports phase progress, plan execution, requirements completion, git |
| [gsd-thread](../systems/gsd/skills/gsd-thread/SKILL.md) | Use when work spans sessions and does not belong to any specific phase, or when the user wants to create, list or resume a context thread. Keeps lightweight thr |
| [gsd-ui-phase](../systems/gsd/skills/gsd-ui-phase/SKILL.md) | Use before planning a frontend phase, or when a UI contract must be locked before implementation. Orchestrates gsd-ui-researcher and gsd-ui-checker to validate, |
| [gsd-ui-review](../systems/gsd/skills/gsd-ui-review/SKILL.md) | Use when the user asks for a visual or UI quality review of frontend code that already shipped, or passes a phase number. Produces {phase_num}-UI-REVIEW.md with |
| [gsd-undo](../systems/gsd/skills/gsd-undo/SKILL.md) | Use when the user wants to roll back GSD commits: the last N, a whole phase, or one plan. Reverts through the phase manifest with dependency checks and a confir |
| [gsd-update](../systems/gsd/skills/gsd-update/SKILL.md) | Use when the user asks whether GSD is up to date or wants to upgrade it. Checks the local and global install against npm, shows the changelog, warns before a cl |
| [gsd-validate-phase](../systems/gsd/skills/gsd-validate-phase/SKILL.md) | Use when validation or test coverage is missing on a phase that already shipped. Audits or reconstructs VALIDATION.md, fills the gaps and generates the missing  |
| [gsd-verify-work](../systems/gsd/skills/gsd-verify-work/SKILL.md) | Use after a phase executes, when the user wants to test the built features themselves. Runs one conversational UAT test at a time into {phase}-UAT.md and, when  |
| [gsd-workstreams](../systems/gsd/skills/gsd-workstreams/SKILL.md) | Use when the user runs /gsd-workstreams or asks to list, create, switch, status, progress, complete, or resume parallel workstreams for concurrent milestone wor |

## Bundle: hyperframes (20 skills)

| Skill | Description |
|-------|-------------|
| [embedded-captions](../systems/hyperframes/skills/embedded-captions/SKILL.md) | Add captions or subtitles to an existing single-subject talking-head video without editing the footage. Use for plain verbatim captions, cinematic captions embe |
| [faceless-explainer](../systems/hyperframes/skills/faceless-explainer/SKILL.md) | Turn arbitrary text — an article, notes, a topic, a brief — into a faceless explainer video: there is no site or footage to capture, so the visuals are invented |
| [figma](../systems/hyperframes/skills/figma/SKILL.md) | Import Figma content into a HyperFrames composition — rendered assets, brand tokens, components, storyboard sections → reconstructed motion (frames read as stat |
| [general-video](../systems/hyperframes/skills/general-video/SKILL.md) | Author or edit a custom HyperFrames composition when no specialized workflow fits, or when BRIEF.md sets flow: companion. Use for longer or multi-scene pieces,  |
| [hyperframes](../systems/hyperframes/skills/hyperframes/SKILL.md) | Mandatory entry point: read this first for any request to make, create, edit, animate, or render a video, animation, or motion graphic, including a promo, expla |
| [hyperframes-animation](../systems/hyperframes/skills/hyperframes-animation/SKILL.md) | All animation knowledge for HyperFrames — atomic motion rules, multi-phase scene blueprints, scene transitions, broader motion-design techniques, AND the seven  |
| [hyperframes-cli](../systems/hyperframes/skills/hyperframes-cli/SKILL.md) | Use the HyperFrames CLI development loop: init, add, catalog, capture, lint, check, snapshot, compare, grade-compare, preview, play, present, beats, keyframes,  |
| [hyperframes-core](../systems/hyperframes/skills/hyperframes-core/SKILL.md) | The HyperFrames composition contract — build one renderable project. Use for composition structure, the `data-*` timing attributes, `class="clip"`, tracks, sub- |
| [hyperframes-creative](../systems/hyperframes/skills/hyperframes-creative/SKILL.md) | Non-animation creative direction for HyperFrames videos. Use for design spec (frame.md / design.md) handling, palettes, typography, narration, beat planning, au |
| [hyperframes-keyframes](../systems/hyperframes/skills/hyperframes-keyframes/SKILL.md) | Use when a HyperFrames composition needs seek-safe 2D/3D keyframes, GSAP timelines, CSS keyframes, Anime.js, WAAPI, FLIP, paths, masks, SVG morph/draw, text tra |
| [hyperframes-registry](../systems/hyperframes/skills/hyperframes-registry/SKILL.md) | Install, discover, and wire registry blocks and components into HyperFrames compositions. Use when running hyperframes add or hyperframes catalog, installing on |
| [media-use](../systems/hyperframes/skills/media-use/SKILL.md) | Agent Media OS, the single skill for every media need in a HyperFrames project. Resolve BGM, SFX, image, icon, brand logo, voice, color grade, or LUT into a fro |
| [motion-graphics](../systems/hyperframes/skills/motion-graphics/SKILL.md) | Use when the user wants a short, design-led, unnarrated motion graphic: kinetic type, stat count-up, chart hit, logo sting, lower-third, animated map, or UI ani |
| [music-to-video](../systems/hyperframes/skills/music-to-video/SKILL.md) | Use when the user supplies a music track, a video to pull audio from, or a mood brief, and wants a beat-synced video: lyric video, slideshow, or kinetic promo.  |
| [pr-to-video](../systems/hyperframes/skills/pr-to-video/SKILL.md) | Use when the user wants a GitHub PR (URL, owner/repo#N, or 'this PR') made into a code-change explainer video from its diff and commits: changelog, feature reve |
| [product-launch-video](../systems/hyperframes/skills/product-launch-video/SKILL.md) | Turn a product or marketing URL, pasted script, or brief into a product launch / promo video — SaaS promos, feature reveals, product demos, app and company laun |
| [remotion-to-hyperframes](../systems/hyperframes/skills/remotion-to-hyperframes/SKILL.md) | Use when the user explicitly asks to port, convert or migrate a Remotion source to HyperFrames HTML: one-way, Remotion-only. A passing mention or a lookalike re |
| [slideshow](../systems/hyperframes/skills/slideshow/SKILL.md) | Use when the user asks for a slideshow, presentation, pitch deck, or interactive deck, or to convert an existing page into a deck. Authors a HyperFrames deck wi |
| [talking-head-recut](../systems/hyperframes/skills/talking-head-recut/SKILL.md) | Package an existing talking-head / interview / podcast video with timed, designed GRAPHIC OVERLAY cards — kinetic titles, lower-thirds, data callouts, quotes, s |
| [website-to-video](../systems/hyperframes/skills/website-to-video/SKILL.md) | Use when the user wants a video of a website (site tour, portfolio, docs or landing-page showcase) captured from a URL. Deprecated upstream since v0.7.59: folde |

## Bundle: m0 (4 skills)

| Skill | Description |
|-------|-------------|
| [m0](../systems/m0/skills/m0/SKILL.md) | Use when the user says 'm0', 'm0 status', 'start m0', 'cross-tool memory', 'operational thread', or 'where is my memory stored', or when the M0 daemon or MCP wi |
| [m0-handoff](../systems/m0/skills/m0-handoff/SKILL.md) | Use when the user says m0 handoff, before I compact, end of session, save session state, resume where we left off, or continue in Cursor or Claude Code. Writes  |
| [m0-recall](../systems/m0/skills/m0-recall/SKILL.md) | Use when the user asks m0 recall, where were we, what did we do last time, catch me up, what is next, or to resume context from another tool. Reads the recent M |
| [m0-remember](../systems/m0/skills/m0-remember/SKILL.md) | Use when the user says 'm0 remember', 'record what we did', 'note for next session' or 'write a checkpoint', or after finishing a step worth handing to the next |

## Bundle: reverse-skill (33 skills)

| Skill | Description |
|-------|-------------|
| [api-security](../systems/reverse-skill/skills/api-security/SKILL.md) | Use for authorized security assessment of REST, GraphQL, WebSocket, or SOAP APIs, including discovery, authentication, authorization, rate-limit, and CI/CD test |
| [apk-reverse](../systems/reverse-skill/skills/apk-reverse/SKILL.md) | 在 CLI 环境下做 Android APK 逆向时使用。适用于 APK 解包、Java 反编译、smali 修改、重打包、Frida 动态 Hook，以及按需切换到 so/native 分析。优先使用本机已安装的 jadx、apktool、frida、adb、ida-reverse、radare2。 |
| [binary-diff](../systems/reverse-skill/skills/binary-diff/SKILL.md) | 跨版本符号迁移与二进制差分。当你有旧版本的符号/逆向结果，需要快速迁移到新版本时使用。 适用场景：内核缺 PDB 用旧版符号推导、程序更新后批量迁移函数名、应用更新后快速定位新偏移。 核心方法：用 LLM 做结构化差异比对，程序化输入输出，成本极低（200 函数 ~1 元）。 触发关键词：符号迁移、bindiff、跨版 |
| [browser-automation](../systems/reverse-skill/skills/browser-automation/SKILL.md) | 统一自动化入口。覆盖浏览器自动化（Playwright）和 Windows 桌面应用自动化（OpenReverse）。 浏览器场景：打开网页、点击、填表、爬取、截图、自动化登录、渗透页面交互。 桌面场景：操作 IDA/x64dbg 等 GUI 工具、Windows UI Automation、视觉驱动交互、桌面应用网络 |
| [browser-extension-reverse](../systems/reverse-skill/skills/browser-extension-reverse/SKILL.md) | Use for authorized reverse engineering of browser extensions (Chrome/Firefox) including manifest analysis, background workers, and extension-based credential or |
| [cloud-k8s](../systems/reverse-skill/skills/cloud-k8s/SKILL.md) | Use for authorized cloud, container, and Kubernetes security assessment including metadata SSRF, IAM misconfig, container escape paths, and cluster RBAC review. |
| [code-audit](../systems/reverse-skill/skills/code-audit/SKILL.md) | Use for authorized source-code security review and SAST workflows including Semgrep, CodeQL patterns, dangerous API hunting, and fix verification. |
| [database-security](../systems/reverse-skill/skills/database-security/SKILL.md) | Use for authorized database security assessment covering PostgreSQL/MySQL/MSSQL/Mongo/Redis exposure, authz, UDF/command paths, and misconfiguration review. |
| [digital-forensics](../systems/reverse-skill/skills/digital-forensics/SKILL.md) | Use for authorized digital forensics including memory dumps, disk timelines, PCAP investigation, artifact triage, and IR evidence preservation. |
| [docs-generator](../systems/reverse-skill/skills/docs-generator/SKILL.md) | Creates task-oriented technical documentation with progressive disclosure. Use when writing READMEs, API docs, architecture docs, or markdown documentation. Als |
| [dotnet-reverse](../systems/reverse-skill/skills/dotnet-reverse/SKILL.md) | .NET / C# 二进制逆向。当目标是 .NET assembly（PE 头含 CLR、.exe/.dll 托管程序）、C# 编译产物（含 NativeAOT）、红队 Sharp* 工具（Rubeus / SharpHound / SharpHound 等）、.NET 混淆程序（ConfuserEx / SmartA |
| [email-security](../systems/reverse-skill/skills/email-security/SKILL.md) | Use for authorized email security review including phishing analysis, header authentication (SPF/DKIM/DMARC), BEC patterns, and mailbox token abuse research. |
| [firmware-pentest](../systems/reverse-skill/skills/firmware-pentest/SKILL.md) | 固件 / IoT 渗透链。从拿到一坨 .bin / .img 开始，闭环走完逆向 → 提取 → 模拟 → 利用。 方法论遵循 OWASP FSTM 九阶段；工具链以 binwalk v3、unblob、EMBA、Firmadyne、AFL++ 为主。 适用场景：路由器/摄像头/智能家居固件审计、固件升级包逆向、IoT  |
| [ghidra-reverse](../systems/reverse-skill/skills/ghidra-reverse/SKILL.md) | Use for free/open reverse engineering with Ghidra (headless or GUI), including decompile, cross-refs, and optional Ghidra MCP workflows when IDA is unavailable. |
| [go-rust-reverse](../systems/reverse-skill/skills/go-rust-reverse/SKILL.md) | Use for reverse engineering stripped Go and Rust binaries including runtime recognition, pclntab/moduel data recovery, panic strings, and idiomatic decompilatio |
| [hardware-security](../systems/reverse-skill/skills/hardware-security/SKILL.md) | Use for authorized hardware and embedded interface security research including UART/JTAG discovery, debug pad triage, secure boot overview, and offline firmware |
| [identity-federation](../systems/reverse-skill/skills/identity-federation/SKILL.md) | Use for authorized assessment of federated identity systems including SAML, OIDC, OAuth2 flows, SSO misconfiguration, and token confusion issues. |
| [js-reverse](../systems/reverse-skill/skills/js-reverse/SKILL.md) | 在使用 js-reverse-mcp 做前端 JavaScript 逆向时使用，适用于签名链路定位、页面观察取证、运行时采样、本地补环境复现与证据化输出。优先适配当前环境里的 js-reverse_* 工具，需要更强的浏览器/CDP/Hook 面时联动 jshookmcp。 |
| [llm-security](../systems/reverse-skill/skills/llm-security/SKILL.md) | Use for authorized security assessment of LLM applications and AI agents, including prompt injection, tool abuse, RAG exposure, memory poisoning, and model supp |
| [macos-reverse](../systems/reverse-skill/skills/macos-reverse/SKILL.md) | Use for authorized macOS and Mach-O reverse engineering including codesign, Objective-C/Swift recovery, endpoint security surfaces, and Apple platform malware a |
| [malware-analysis](../systems/reverse-skill/skills/malware-analysis/SKILL.md) | Use when analyzing suspected malware through static, dynamic, and behavioral techniques, including IOC extraction, YARA or Sigma rules, sandboxing, and anti-ana |
| [mobile-reverse](../systems/reverse-skill/skills/mobile-reverse/SKILL.md) | Use for authorized Android or iOS application reverse engineering and security testing, including APK or IPA analysis, runtime instrumentation, SSL pinning, and |
| [ot-ics](../systems/reverse-skill/skills/ot-ics/SKILL.md) | Use for authorized OT/ICS security assessment covering Purdue model zoning, PLC/SCADA exposure, industrial protocol discovery, and safe passive-first evaluation |
| [pentest-tools](../systems/reverse-skill/skills/pentest-tools/SKILL.md) | 主动渗透测试工具链。覆盖信息收集、端口扫描、漏洞扫描、Web 渗透、SQL 注入、目录爆破、密码破解等场景。 通过 MCP server（pentestMCP / mcp-security-hub）将 20+ 安全工具暴露给 AI agent。 触发关键词：渗透测试、端口扫描、Nmap、漏洞扫描、Nuclei、SQL  |
| [protocol-reverse](../systems/reverse-skill/skills/protocol-reverse/SKILL.md) | Use for authorized reverse engineering of custom binary protocols, Protobuf/gRPC, WebSocket frames, and PCAP-driven protocol recovery. |
| [radare2](../systems/reverse-skill/skills/radare2/SKILL.md) | Use this skill whenever the user wants to analyze binaries with radare2/r2 from the command line, including reverse engineering, disassembly, function analysis, |
| [radio-sdr](../systems/reverse-skill/skills/radio-sdr/SKILL.md) | Use for authorized RF/SDR security research including signal identification, replay feasibility study in shielded labs, and wireless protocol analysis outside c |
| [reverse-engineering](../systems/reverse-skill/skills/reverse-engineering/SKILL.md) | Provides reverse engineering techniques. Use when the main job is to understand how a compiled, obfuscated, packed, or virtualized target works before exploitin |
| [supply-chain-security](../systems/reverse-skill/skills/supply-chain-security/SKILL.md) | Use for software supply-chain security assessment covering SBOM, SCA, CI/CD pipelines, container images, build integrity, dependency provenance, and vulnerabili |
| [thick-client](../systems/reverse-skill/skills/thick-client/SKILL.md) | Use for authorized security testing of desktop thick clients including local storage, update channels, IPC, traffic, and client-side trust boundaries. |
| [threat-hunting](../systems/reverse-skill/skills/threat-hunting/SKILL.md) | Use for blue-team threat hunting, detection engineering with Sigma/YARA, SIEM query design, and incident detection validation. |
| [wifi-wireless](../systems/reverse-skill/skills/wifi-wireless/SKILL.md) | Use for authorized wireless security assessment including Wi-Fi capture, WPA handshake analysis, rogue AP detection research, and lab-only deauth testing. |
| [windows-ad](../systems/reverse-skill/skills/windows-ad/SKILL.md) | Use for authorized Active Directory and Windows identity attacks including Kerberos, AD CS, BloodHound paths, NTLM relay, and domain privilege escalation resear |

## Bundle: superintelligence (13 skills)

| Skill | Description |
|-------|-------------|
| [ai-super-intelligence](../systems/superintelligence/ai/SKILL.md) | Your AI research and engineering brain trust. 59 named personas across 8 cells covering frontier labs, applied product, model architecture, reasoning/RL/agents, |
| [climate-energy-super-intelligence](../systems/superintelligence/climate-energy/SKILL.md) | Your climate and energy brain trust. 34 named personas across 7 cells covering energy transition, carbon markets, climate modeling, sustainability, grid infrast |
| [data-analytics-super-intelligence](../systems/superintelligence/data-analytics/SKILL.md) | Data & Analytics Super Intelligence Team. Named real-world personas across 7 cells. Built local-first (LM Studio) and validator-gated. Illustrative composites;  |
| [education-edtech-super-intelligence](../systems/superintelligence/education-edtech/SKILL.md) | Your education and edtech brain trust. 25 named personas across 7 cells covering learning science, curriculum design, AI tutoring, higher-ed strategy, edtech pl |
| [engineering-super-intelligence](../systems/superintelligence/engineering/SKILL.md) | Your software-engineering brain trust. Named personas across 11 cells covering cloud architecture, reliability/SRE/observability, data and storage, security, Fi |
| [finance-super-intelligence](../systems/superintelligence/finance/SKILL.md) | Your finance brain trust and decision partner. Named personas across 7 cells: valuation/corporate finance, investing, accounting/FP&A, macro, fintech, behaviora |
| [gtm-super-intelligence](../systems/superintelligence/gtm/SKILL.md) | Sales, GTM & Marketing Super Intelligence Team. Named real-world personas across 7 cells. Built local-first (LM Studio) and validator-gated. Illustrative compos |
| [healthcare-life-sciences-super-intelligence](../systems/superintelligence/healthcare-life-sciences/SKILL.md) | Your healthcare and life sciences brain trust. 30 named personas across 7 cells covering drug discovery, medtech, biotech strategy, health policy, genomics, cli |
| [legal-ip-super-intelligence](../systems/superintelligence/legal-ip/SKILL.md) | Your legal, IP, and regulatory brain trust. 29 named personas across 7 cells covering patent strategy, tech licensing, regulatory litigation, AI governance, ope |
| [product-design-super-intelligence](../systems/superintelligence/product-design/SKILL.md) | Your product + design brain trust and decision partner. Named personas across 8 cells spanning product strategy, discovery/research, growth/metrics, design foun |
| [risk-compliance-super-intelligence](../systems/superintelligence/risk-compliance/SKILL.md) | Risk & Compliance (GRC) Super Intelligence Team. Named real-world personas across 7 cells. Built local-first (LM Studio) and validator-gated. Illustrative compo |
| [strategy-super-intelligence](../systems/superintelligence/strategy/SKILL.md) | Strategy Super Intelligence Team. Named real-world personas across 7 cells. Built local-first (LM Studio) and validator-gated. Illustrative composites; see DISC |
| [trading-super-intelligence](../systems/superintelligence/trading/SKILL.md) | Trading Super Intelligence Team. Named real-world personas across 8 cells. Built local-first (LM Studio) and validator-gated. Illustrative composites; see DISCL |
