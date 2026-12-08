# Coco Documentation Index

| Doc | Read when |
|-----|-----------|
| [Getting started](getting-started.md) | First-time install + first skill call |
| [Install matrix](install.md) | Picking an adapter, troubleshooting installs |
| [Architecture](architecture.md) | Understanding the layout + frontmatter spec |
| [Skills index](../skills/INDEX.md) | Full catalog of core and bundle skills |
| [Commands index](../commands/INDEX.md) | All shipped slash commands (including `/team`) and generated `/SI-*` commands |
| [Personas index](personas/INDEX.md) | All 13 Super Intelligence departments, counts, disclaimer, and takedown |
| [Systems index](../systems/INDEX.md) | Default and opt-in system bundles plus adapters |
| [Recommended plugins](recommended-plugins.md) | Adding third-party plugins to complement Coco |
| [Troubleshooting](TROUBLESHOOTING.md) | Common issues and fixes |
| [Contributing](../CONTRIBUTING.md) | Adding skills, commands, agents, adapters |
| [Changelog](../CHANGELOG.md) | What changed in each release |

## By artifact type

- [Skills](../skills/INDEX.md) — 87 core skills (239 including bundles; 201 install by default on Claude Code)
- [Agents](../agents/INDEX.md) — 17 core subagent definitions (41 with the GSD bundle)
- [Commands](../commands/INDEX.md) — 47 shipped slash commands across 8 namespaces (389 with the 342 generated `/SI-*` commands)
- [Personas](personas/INDEX.md) — 518 expert personas across 13 departments (98 cells)
- [Workflows](../workflows/) — multi-step playbooks
- [Templates](../templates/) — memory templates
- [Rules](../rules/) — cross-IDE rules

## By system bundle

Installed by default; `--core-only` skips them and `--systems <list>` picks a subset:

- [GSD](../systems/gsd/) — project orchestration (68 skills, 24 agents)
- [HyperFrames](../systems/hyperframes/) — video and motion suite (20 skills)
- [Superintelligence](../systems/superintelligence/) — 518-persona expert board (13 team skills; generates 342 commands at install)
- [Brain](../systems/brain/) — local knowledge tracker (6 skills)
- [M0](../systems/m0/) — cross-tool agent memory (4 skills)
- [Cognee](../systems/cognee/) — knowledge-graph memory (3 skills)

See [systems/INDEX.md](../systems/INDEX.md) for the generated bundle table with live counts.

`/team` is **not** a bundle — it is core, and its commands are installed by a plain
`bash install.sh`. See [systems/team/](../systems/team/) for the design notes.

## By IDE adapter

- [Claude Code](../adapters/claude-code/)
- [Cursor](../adapters/cursor/)
- [Codex](../adapters/codex/)
- [Generic AGENTS.md](../adapters/generic/)
