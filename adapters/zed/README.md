# Zed adapter

Gives the Zed Agent Coco's rules and skills, in the two places Zed reads: personal instructions in `~/.config/zed/AGENTS.md` and skills in `~/.agents/skills/` ([instructions](https://zed.dev/docs/ai/instructions), [skills](https://zed.dev/docs/ai/skills)).

## Install

```bash
bash install.sh --adapter zed
# or run the adapter directly
bash adapters/zed/install.sh

# preview without writing
bash adapters/zed/install.sh --dry-run
```

Flags: `--dry-run`, `--systems <list>`, `--core-only`. Without `--systems` or `--core-only` the default bundles are included.

## What it does

- `rules/cursor-mdc/*.mdc` → one block in `~/.config/zed/AGENTS.md`, between `<!-- coco:rules-start -->` and `<!-- coco:rules-end -->`. Your own text in the file stays, and a `.coco-bak` copy is kept when the file changes. Override the folder with `ZED_HOME`.
- `skills/*` and the skills of each bundle → links in `~/.agents/skills/`, made by `scripts/link-agents-skills.sh`. Your own folders and links there stay. The 13 Super Intelligence teams arrive as skills (`/ai-super-intelligence`, ...).

Zed picks up both without a restart. In the agent panel, type `/` to run a skill by name.

## Limitations

- **`~/.agents/skills/` is shared.** Other tools read it too, so they see the same skills. A later install with `--core-only` or fewer `--systems` removes the Coco links it does not need, for those tools as well.
- **Zed shows its agent at most 50 KB of skill names and descriptions.** The core set is about 27 KB. The default set is about 54 KB (December 2026), so some skills are missing from that list and Zed says so on its skills page; you can still run them with `/`. Use `--core-only` or fewer `--systems` to stay below the limit.
- **Zed rejects skill names with a colon, a space or a capital letter.** Eight skills do not load for that reason: `brain:*`, `cognee:*` and `OpenAI Apps MCP`.
- Zed has no folder for agents or slash commands, so `agents/*.md` and the generated `/SI-*` commands are not installed.
- `~/.config/zed/AGENTS.md` is the location on macOS and Linux. On Windows Zed reads `%APPDATA%\Zed\AGENTS.md`: set `ZED_HOME` to that folder.
- Zed's external agents, such as Claude Code, read their own files, not these.

## Uninstall

```bash
# Run from the clone root. Match the clone path plus a trailing slash so a
# directory named `coco` cannot also delete links into `coco-research`.
CLONE="$(pwd)"
bash scripts/write-rules-block.sh "${ZED_HOME:-$HOME/.config/zed}/AGENTS.md" --remove </dev/null
bash scripts/link-agents-skills.sh --uninstall

# Left by versions before 0.2.0, which filled two folders Zed does not read:
find "${ZED_HOME:-$HOME/.config/zed}" -type l -lname "${CLONE}/*" -delete
for f in rules/*.md; do old="${ZED_HOME:-$HOME/.config/zed}/rules/$(basename "$f")"; cmp -s "$f" "$old" && rm "$old"; done
```

`link-agents-skills.sh --uninstall` removes every Coco link in `~/.agents/skills/`, so leave it out if another tool uses them.
