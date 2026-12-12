# System Bundles Index

Auto-generated. Run `python3 scripts/build-index.py` to refresh.

**6 bundles install by default** (`brain`, `cognee`, `gsd`, `hyperframes`, `m0`, `superintelligence`). Pass `--core-only` to skip all bundles, or `--systems <list>` to select an explicit subset (including opt-in bundles such as `reverse-skill`). `/team` is part of core and needs no flag. Directories under `adapters/` ship with their adapter instead and are not selectable with `--systems`.

Related indexes: [Skills](../skills/INDEX.md) · [Commands](../commands/INDEX.md) · [Personas](../docs/personas/INDEX.md) · [Adapters](../adapters/INDEX.md)

| Bundle | Location | Install | Skills | Agents | Commands | Files | Summary |
|--------|----------|---------|-------:|-------:|---------:|------:|---------|
| brain | [`systems/brain/`](brain/README.md) | default | 6 | 0 | 0 | 20 | Local knowledge base that remembers each project |
| cognee | [`systems/cognee/`](cognee/README.md) | default | 3 | 0 | 0 | 5 | Knowledge-graph memory through a local Cognee server |
| gsd | [`systems/gsd/`](gsd/README.md) | default | 68 | 24 | 0 | 400 | Plan, build and verify work in tracked phases |
| hyperframes | [`systems/hyperframes/`](hyperframes/README.md) | default | 20 | 0 | 0 | 957 | Make videos and motion graphics from HTML |
| learning | `systems/learning/` | docs only | 0 | 0 | 0 | 12 |  |
| m0 | [`systems/m0/`](m0/README.md) | default | 4 | 0 | 0 | 10 | Shared memory thread that carries work between tools |
| reverse-skill | [`systems/reverse-skill/`](reverse-skill/README.md) | opt-in (`--systems reverse-skill`) | 33 | 0 | 0 | 130 | Reverse-engineering and security reference skills |
| superintelligence | [`systems/superintelligence/`](superintelligence/README.md) | default | 13 | 0 | 0 | 1436 | Expert persona panels for reviews and decisions |
| team | [`systems/team/`](team/README.md) | docs only | 0 | 0 | 0 | 8 |  |
| aider | `adapters/aider/` | adapter | 0 | 0 | 0 | 2 |  |
| amazon-q | `adapters/amazon-q/` | adapter | 0 | 0 | 0 | 2 |  |
| antigravity | [`adapters/antigravity/`](../adapters/antigravity/README.md) | adapter | 0 | 0 | 0 | 3 |  |
| claude-code | [`adapters/claude-code/`](../adapters/claude-code/README.md) | adapter | 0 | 0 | 0 | 3 |  |
| cline | `adapters/cline/` | adapter | 0 | 0 | 0 | 2 |  |
| codex | [`adapters/codex/`](../adapters/codex/README.md) | adapter | 0 | 0 | 0 | 3 |  |
| cursor | [`adapters/cursor/`](../adapters/cursor/README.md) | adapter | 5 | 0 | 0 | 8 |  |
| generic | [`adapters/generic/`](../adapters/generic/README.md) | adapter | 0 | 0 | 0 | 3 |  |
| github-copilot-cli | `adapters/github-copilot-cli/` | adapter | 0 | 0 | 0 | 2 |  |
| grok | [`adapters/grok/`](../adapters/grok/README.md) | adapter | 0 | 0 | 0 | 3 |  |
| hermes | [`adapters/hermes/`](../adapters/hermes/README.md) | adapter | 0 | 0 | 0 | 3 |  |
| pi-desktop | [`adapters/pi-desktop/`](../adapters/pi-desktop/README.md) | adapter | 0 | 0 | 0 | 3 |  |
| roo-code | `adapters/roo-code/` | adapter | 0 | 0 | 0 | 2 |  |
| vscode | [`adapters/vscode/`](../adapters/vscode/README.md) | adapter | 0 | 0 | 0 | 3 |  |
| vscode-continue | `adapters/vscode-continue/` | adapter | 0 | 0 | 0 | 2 |  |
| windsurf | `adapters/windsurf/` | adapter | 0 | 0 | 0 | 2 |  |
| zed | [`adapters/zed/`](../adapters/zed/README.md) | adapter | 0 | 0 | 0 | 3 |  |

> **Documentation-only directories under `systems/`:** `learning`, `team`. These directories hold design notes and documentation only, so passing them to `--systems` has no effect.
