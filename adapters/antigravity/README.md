# Antigravity adapter

Places Coco's skills and agents in Google Antigravity's global config folder, `~/.gemini/config/`. Antigravity's App and CLI both read it.

## Install

```bash
bash install.sh --adapter antigravity
# or run the adapter directly
bash adapters/antigravity/install.sh

# preview without writing
bash adapters/antigravity/install.sh --dry-run
```

Flags: `--dry-run`, `--systems <list>`, `--core-only`. Run directly, the adapter installs the default bundles; `--core-only` installs the core set alone and `--systems gsd,brain` picks a subset.

## What it does

Target root: `~/.gemini/config/` (override with `ANTIGRAVITY_HOME`).

- `skills/<name>/` → `~/.gemini/config/skills/<name>/` (symlinks into the clone). Antigravity scans one level deep, so each skill sits directly under `skills/`. Bundle team front doors (`systems/<bundle>/<team>/SKILL.md`) are linked by their frontmatter name.
- `agents/*.md` → `~/.gemini/config/agents/` (symlinks into the clone). The `README.md`, `INDEX.md` and `PROMPT-DEFENSE.md` files that sit beside the agents are not agents and are not linked.
- `--systems <list>` adds each listed bundle's skills and agents the same way.

An existing real file or folder at a target path is skipped, not overwritten. Re-runs replace the symlinks.

## Limitations

- No slash commands and no rules are delivered. Antigravity rules need a `trigger` frontmatter key that Coco's rule files do not carry, and its documentation tells users to replace workflows with skills.
- The CLI-only folders `~/.gemini/antigravity-cli/skills/` and `~/.gemini/skills/` are not written; `~/.gemini/config/` covers both the App and the CLI.
- To connect Coco's MCP server, use `coco connect antigravity`.

## Uninstall

```bash
# Run from the clone root. Match the clone path plus a trailing slash so a
# directory named `coco` cannot also delete links into `coco-research`.
CLONE="$(pwd)"
find ~/.gemini/config -type l -lname "${CLONE}/*" -delete
```

Use `$ANTIGRAVITY_HOME` in place of `~/.gemini/config` if you set it. Empty `skills/` and `agents/` folders are left behind.
