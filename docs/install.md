# Install

Canonical path from a clone:

```bash
bash install.sh
bash install.sh --agents-skills
bash install.sh --adapter cursor
bash install.sh --adapter claude-code
bash install.sh --systems gsd,brain
bash install.sh --systems superintelligence
```

`install.sh` auto-detects the active tool. `--adapter` forces one; `--systems` replaces the default bundle set; `--agents-skills` opt-in links Coco's skills into `~/.agents/skills/` with a marker file (never replacing user folders) for tools that read the shared `~/.agents/skills` convention. Per-adapter wiring is below. For the 30-second version, see [`README.md`](../README.md).

---

## At a glance

| Adapter | Mechanism | Target | Re-runs idempotent | Best for |
|---------|-----------|--------|---------------------|----------|
| `claude-code` | symlink | `~/.claude/{skills,commands,agents}` | yes | Anthropic CLI |
| `cursor` | symlink + copy | `~/.cursor/{skills,rules}` | yes | Cursor IDE |
| `grok` | symlink | `~/.grok/{skills,commands,agents,rules,hooks}` | yes | Grok Build / Grok CLI |
| `vscode` | symlink + file generation | `~/.copilot/{skills,agents,instructions}` + VS Code `prompts/` | yes | VS Code chat, Copilot CLI |
| `pi-desktop` | marker-tagged copy | `~/.pi/agent/prompts` + `~/.agents/{skills,subagents}` | yes | PI-Desktop |
| `hermes` | symlink + generated files | `~/.hermes/profiles/<profile>/{skills,home/.claude}` | yes | Hermes Agent |
| `zed` | symlink + rules block | `~/.config/zed/AGENTS.md`, `~/.agents/skills/` | yes | Zed |
| `codex` | file generation | `./AGENTS.md` (cwd) | yes (unchanged file kept) | Codex CLI |
| `generic` | file generation | `./AGENTS.md` (cwd) | yes (unchanged file kept) | Continue |
| `windsurf` | symlink + copy | `~/.codeium/windsurf/{skills,rules,agents}` | yes | Windsurf IDE |
| `cline` | symlink + copy | `~/.cline/{rules,agents}` | yes | Cline (VS Code extension) |
| `roo-code` | symlink + copy | `~/.roo-code/{rules,agents}` | yes | Roo Code (VS Code extension) |
| `aider` | file generation | `./AGENTS.md` + `./.aider.conf.yml` (cwd) | backs up edited files first | Aider |
| `vscode-continue` | symlink + copy | `~/.continue/{skills,agents,rules}` | yes | VS Code with the Continue extension |

Windsurf, Cline and Roo Code install with their own adapter, from the clone root:

```bash
bash install.sh --adapter windsurf
bash install.sh --adapter cline
bash install.sh --adapter roo-code
```

---

## Common flags

| Flag | Effect |
|------|--------|
| `--adapter <name>` | Force an adapter (`cursor`, `claude-code`, …) instead of auto-detect. Root `install.sh` only; equivalent to `bash adapters/<name>/install.sh`. |
| `--dry-run` | Print what would happen, don't write |
| `--help` | Show usage |
| `--systems gsd,brain` | Install one or more system bundles. Accepted by every adapter, including cursor (`~/.cursor/commands` for generated SI-* files) |
| `--workflow` | Claude Code only. Also links `bin/coco-gate` and the three `hooks/coco-workflow-*.sh` files, then prints the hook lines to add to a repo's `.claude/settings.local.json`. It never writes that file. |
| `--workflow-only` | Claude Code only. Installs or removes just the `<target>/coco/` workflow pieces, with no skills, commands, agents or rules. On a full install it keeps the other manifest rows. |

---

## Claude Code

```bash
bash adapters/claude-code/install.sh
```

Wires:
- `skills/<name>/` → `~/.claude/skills/<name>/`
- `commands/<ns>/<name>.md` → `~/.claude/commands/<ns>:<name>.md`
- `commands/<ns>/_index.md` → `~/.claude/commands/<ns>.md`
- `agents/*.md` → `~/.claude/agents/*.md`

Verify:

```bash
ls ~/.claude/skills/ | head
ls ~/.claude/commands/ | head
```

You should see symlinks pointing back into the cloned repo.

---

## Cursor

```bash
bash adapters/cursor/install.sh
bash adapters/cursor/install.sh --systems superintelligence
# equivalent flagship path:
# bash install.sh --adapter cursor --systems superintelligence
```

Wires:
- `skills/<name>/` → `~/.cursor/skills/<name>/`
- `rules/cursor-mdc/*.mdc` → `~/.cursor/rules/*.mdc`
- `adapters/cursor/skills/*` → `~/.cursor/skills/*` (Cursor-specific helpers)
- `commands/<ns>/<name>.md` → `~/.cursor/commands/<ns>:<name>.md`
- `--systems superintelligence` generates SI-* command files (including `SI-Decide.md`) into `~/.cursor/commands` via `COCO_SI_COMMANDS_DIR`. Same generators as claude-code; Cursor is not a claude-code install in disguise.

Verify: `ls ~/.cursor/commands/SI-Decide.md`

---

## Grok Build / Grok CLI

```bash
bash adapters/grok/install.sh
bash adapters/grok/install.sh --systems gsd,brain,cognee,hyperframes,superintelligence,m0
```

Wires:
- `skills/<name>/` → `~/.grok/skills/<name>/`
- `commands/<ns>/<name>.md` → `~/.grok/commands/<ns>:<name>.md`
- `commands/<ns>/_index.md` → `~/.grok/commands/<ns>.md`
- `agents/*.md` → `~/.grok/agents/*.md` (skips INDEX.md / README.md)
- `rules/cursor-mdc/*.mdc` → `~/.grok/rules/*.md` (Grok scans `*.md`, not `*.mdc`)
- `workflows/*.md` → `~/.grok/commands/workflow:<name>.md`
- Super Intelligence team `SKILL.md` folders → `~/.grok/skills/si-<team>/`
- If `~/.coco/bin/coco-platform-mcp` exists, registers it in `~/.grok/config.toml` (native Grok config wins over Cursor's relative `./backend` MCP entry)
- If `~/.coco/bin/coco-m0-hook` exists, writes `~/.grok/hooks/coco-m0.json`

Verify:

```bash
ls ~/.grok/skills | head
ls ~/.grok/commands | head
```

Start a new Grok session (or reload) so MCP and hooks pick up `config.toml`.

---

## VS Code with Continue

```bash
bash install.sh --adapter vscode-continue
bash adapters/vscode-continue/install.sh --dry-run    # preview, writes nothing
```

Writes into `~/.continue/` (override the root with `CONTINUE_HOME`). Skills and agents are symlinked into the clone; the markdown files directly under `rules/` are copied. Skills come with the default bundles (176 skills and 41 agents on a plain run; `--core-only` installs the core set alone, `--systems gsd,brain` an explicit subset).

| Coco source | Destination |
|-------------|-------------|
| `skills/<name>/` | `~/.continue/skills/<name>` (symlink) |
| `agents/*.md` | `~/.continue/agents/<name>.md` (symlink) |
| `rules/*.md` | `~/.continue/rules/` (copy) |

Two things to know. The only markdown file directly under `rules/` is `rules/README.md`, so that is the only rule file copied; the Cursor `.mdc` rules are not. And the adapter does not generate slash commands, so the `/SI-*` commands are not part of this install. An existing real file or folder at a skill or agent path is skipped, not overwritten. This adapter only places the files; check that your Continue version loads these folders.

---

## VS Code (and Copilot CLI)

```bash
bash adapters/vscode/install.sh
```

Wires:
- `skills/<name>/` → `~/.copilot/skills/<name>/`
- `agents/*.md` → `~/.copilot/agents/*.md`
- `commands/<ns>/<name>.md` → `<VS Code User>/prompts/<ns>-<name>.prompt.md`
- `commands/<ns>/_index.md` → `<VS Code User>/prompts/<ns>.prompt.md`
- `rules/cursor-mdc/*.mdc` → `~/.copilot/instructions/*.instructions.md` (generated, with `applyTo` globs)

`~/.copilot/{skills,agents,instructions}` are VS Code's own default discovery locations and
are also read by the Copilot CLI agent runtime, so one install serves the editor and the
terminal. Prompt files have no user-level default outside the VS Code profile, so commands
are linked into `<User>/prompts` and every `<User>/profiles/*/prompts` found — for VS Code,
VS Code Insiders and VSCodium alike.

Commands are named `<ns>-<name>` rather than Claude's `<ns>:<name>`, because VS Code takes
the slash-command name from the filename and a colon is not portable.

Adapter-specific flags:

| Flag | Effect |
|------|--------|
| `--source /path/to/coco` | Link artifacts from another checkout — useful when running from a git worktree that may later be removed |
| `--user-dir "<dir>"` | Add a VS Code `User` folder the detector missed |

Verify:

```bash
ls ~/.copilot/skills | head
ls "$HOME/Library/Application Support/Code/User/prompts" | head   # macOS
```

Then reload VS Code (**Developer: Reload Window**); type `/` in chat to see the commands,
and open **Chat: Configure Agent Skills** to see the skills.

---

## Aider

```bash
cd path/to/your/project
bash /path/to/coco/install.sh --adapter aider
bash /path/to/coco/adapters/aider/install.sh --dry-run    # preview, writes nothing
```

Writes two files into the current directory. With the `superintelligence` bundle it also generates the Super Intelligence command files under `~/.coco/si-commands`, as the Codex adapter does.

| File | Contents |
|------|----------|
| `./AGENTS.md` | The same compiled file the [Codex adapter](#codex--generic-agentsmd) writes: Skills, Commands (including `/team` and `/team:*`), Super Intelligence Commands, Agents and Rules, for every bundle that ships something. `--systems <list>` narrows the bundles; `--core-only` keeps the core set only |
| `./.aider.conf.yml` | `auto-commits: true` and a `read:` list naming `AGENTS.md` and `.aider.conf.yml`, so Aider loads them as read-only context when started from this directory |

Aider has no custom slash commands, so ask for a workflow by name ("run team:ship"); `AGENTS.md` lists them all. The receipt prints how many skills, commands, Super Intelligence commands, agents and rules the written `AGENTS.md` holds.

Aider sends read-only files with every message and this `AGENTS.md` is large, so `--core-only` gives a smaller one.

Like the Codex adapter, it refuses to write inside the Coco checkout itself; run it from your project directory.

Existing files are protected. A file that is still exactly what Coco last wrote (its first line carries a `coco-generated sha256=` checksum that matches the rest of the file) is overwritten in place. Anything else, such as your own `.aider.conf.yml` or an edited copy, is copied first to `<file>.coco-backup`; that first backup is never overwritten, so later backups get a timestamped name (`<file>.coco-backup-<YYYYMMDD-HHMMSS>`, then `-1`, `-2` if needed). Your settings are not merged into the new file: copy any you want back from the backup.

---

## Codex / Generic (AGENTS.md)

```bash
cd path/to/your/project
bash /path/to/coco/adapters/codex/install.sh
```

Generates `./AGENTS.md` in the project root. Codex picks it up automatically.

Re-running is safe. If the newly generated content is identical to the `AGENTS.md` already there, the file is left as it is: nothing is written and no backup is made (`AGENTS.md unchanged`). If the content changed, the old file is backed up once as `AGENTS.md.backup-<timestamp>` before the new one is written.

The `generic` adapter is the same script under a different name — for tools that read `AGENTS.md`, such as Continue.

Aider does **not** load `AGENTS.md` by itself. Use the dedicated adapter, which also writes a `.aider.conf.yml` that loads it:

```bash
cd path/to/your/project
bash /path/to/coco/install.sh --adapter aider
```

If you already ran `generic` and want to keep that file, tell Aider to read it: `aider --read AGENTS.md`, or add `read: AGENTS.md` to your `.aider.conf.yml`. The generic `AGENTS.md` is large (over a thousand lines), so expect it to take a good share of the model context.

---

## PI-Desktop

```bash
bash install.sh --adapter pi-desktop
bash adapters/pi-desktop/install.sh --dry-run    # preview, writes nothing
```

Auto-detected when `~/.pi/agent` or `~/.agents` exists and Claude Code is not. It copies, rather than links, so PI-Desktop reads real files:

| Coco source | Destination |
|-------------|-------------|
| `commands/<ns>/<name>.md` | `~/.pi/agent/prompts/<ns>-<name>.md` |
| `skills/<name>/` | `~/.agents/skills/<name>/` |
| `agents/*.md` | `~/.agents/subagents/coco-<name>.md` |
| Super Intelligence `/SI-*` commands (generated) | `~/.pi/agent/prompts/` |

Every file the adapter writes carries a `Coco PI-Desktop adapter` marker; it only replaces or deletes marked files and reports anything else as untouched (`--force` replaces those). Skill descriptions are clipped to PI-Desktop's 240-character cap. `PI_AGENT_HOME` and `AGENTS_HOME` override the two roots. Restart PI-Desktop or open a new session afterwards. More: [`adapters/pi-desktop/README.md`](../adapters/pi-desktop/README.md).

---

## Hermes

```bash
bash install.sh --adapter hermes                         # profile from HERMES_PROFILE, default "dev"
bash adapters/hermes/install.sh --profile tester         # explicit profile
bash adapters/hermes/install.sh --all-profiles           # every profile under ~/.hermes/profiles
```

Writes into `~/.hermes/profiles/<profile>/` (override the root with `HERMES_PROFILES`); a missing profile is created. Skills are symlinked into `<profile>/skills/`. Agents, commands and rules go into the Claude-compatible home `<profile>/home/.claude/`: agents and commands are symlinked, the rules go into an idempotent block between `<!-- coco:rules-start -->` and `<!-- coco:rules-end -->` in `CLAUDE.md`, and the Super Intelligence `/SI-*` commands are generated there as real files. A real file already at a target is not overwritten; it is reported as `STALE` and left for you to remove. Restart any running Hermes gateway afterwards. More: [`adapters/hermes/README.md`](../adapters/hermes/README.md).

---

## Zed

```bash
bash install.sh --adapter zed
bash adapters/zed/install.sh --dry-run
```

Pastes the rules into a marked block in `~/.config/zed/AGENTS.md` (override the folder with `ZED_HOME`) and links the skills, bundles included, into `~/.agents/skills/`. Your own instructions and skills stay. Zed has no folder for agents or slash commands, so those are not installed. Limits and uninstall: [`adapters/zed/README.md`](../adapters/zed/README.md).

---

## System bundles

| Bundle | What | Install |
|--------|------|---------|
| `gsd` | 68-skill project orchestration | `--systems gsd` |
| `brain` | 6-skill local knowledge tracker | `--systems brain` |
| `cognee` | 3-skill knowledge-graph memory | `--systems cognee` |
| `hyperframes` | 20-skill video and motion suite | `--systems hyperframes` |
| `superintelligence` | 611-persona expert board, generates 342 commands at install | `--systems superintelligence` |
| `m0` | 4-skill cross-tool agent memory | `--systems m0` |

Combine freely:

```bash
bash install.sh --systems gsd,brain
```

---

## Optional: semantic routing for Super Intelligence

Super Intelligence picks which teams to seat with `systems/superintelligence/scripts/meta_select.py`. It embeds your prompt against each team's profile by calling an OpenAI-compatible embeddings endpoint on this machine.

The router tries LM Studio on port 1234 first, then Ollama on port 11434:

- LM Studio: `http://127.0.0.1:1234/v1/embeddings`, model `text-embedding-nomic-embed-text-v1.5`
- Ollama: `http://127.0.0.1:11434/v1/embeddings`, model `nomic-embed-text` (`ollama pull nomic-embed-text`)

`COCO_EMBED_URL` and `COCO_EMBED_MODEL` pin a single endpoint. That URL is the only one tried, and the model name replaces the default.

With neither server running, routing falls back to keyword matching and prints `router: no embedding server, using keyword matching` on stderr. Output is `"method": "keyword"` and `"degraded": true` (`keyword fallback active`): scores are not commensurate with embed cosine, and the script never auto-delegates to a single team. Routing still works, but team selection is coarser.

`python3 systems/superintelligence/scripts/meta_select.py --doctor` shows which endpoint is in use. It prints `router: embedding via <url> (<model>)` and exits 0 when one answers, or the stderr line above and exits 1 when neither does.

To use embeddings, load `text-embedding-nomic-embed-text-v1.5` in LM Studio and start its local server, or run `ollama pull nomic-embed-text`. Then check:

```bash
curl -s -m 3 http://127.0.0.1:1234/v1/models   # any JSON reply means the LM Studio endpoint is up
python3 systems/superintelligence/scripts/meta_select.py --doctor
python3 systems/superintelligence/scripts/meta_select.py -- "should we ship an AI compliance product?"   # "method": "embed" when it is used
```

---

## Updating

From an `npx` install (a detached release-tag checkout):

```bash
npx cocosuperintelligence@latest update
bash ~/coco/install.sh
```

`coco update` queries `origin` for the newest released `vX.Y.Z` tag and checks it out (refusing if the clone has uncommitted changes, a stash, or unpushed local commits). From a branch checkout (`git clone`), pull and re-run the installer instead:

```bash
git -C ~/coco pull --ff-only && bash ~/coco/install.sh
```

---

## Uninstall

Claude Code records the install in `~/.claude/.coco/manifest.jsonl`. This undoes that record and writes nothing in the dry run:

```bash
bash adapters/claude-code/install.sh --uninstall
bash adapters/claude-code/install.sh --uninstall --dry-run --json
```

Files you edited after install stay. The steps below cover adapters that do not write this manifest.

Symlink-based adapters (`claude-code`, `cursor`, `grok`, `vscode`):

```bash
# Run from the clone root. Match the clone path plus a trailing slash so a
# directory named `coco` cannot also delete links into `coco-research`.
CLONE="$(pwd)"
find ~/.claude ~/.cursor ~/.grok ~/.copilot -type l -lname "${CLONE}/*" -delete
bash adapters/cursor/install.sh --uninstall   # generated SI-* commands are regular files; only the generator marker is removed
bash adapters/grok/install.sh --uninstall   # grok also wrote generated commands, a config block and a hooks file
for app in "Code" "Code - Insiders" "VSCodium" "VSCodium - Insiders"; do for base in "$HOME/Library/Application Support" "${XDG_CONFIG_HOME:-$HOME/.config}"; do
  [ -d "$base/$app/User" ] && find "$base/$app/User" -type l -lname "${CLONE}/*" -delete
  # prompt files are links into ~/.copilot/coco-generated, so they outlive the clone-path match
  [ -d "$base/$app/User" ] && find "$base/$app/User" -type l -lname "$HOME/.copilot/coco-generated/*" -delete
done; done
grep -rl "Generated by the Coco VS Code adapter" ~/.copilot/instructions | xargs rm -f  # generated rules only
rm -rf ~/.copilot/coco-generated
grep -rlE 'Generated by `build_(meta_)?commands\.py`' ~/.claude/commands/SI*.md 2>/dev/null | xargs rm -f
sed -i.bak '/<!-- coco:rules-start -->/,/<!-- coco:rules-end -->/d' ~/.claude/CLAUDE.md 2>/dev/null || true
rm -f ~/.claude/CLAUDE.md.bak 2>/dev/null || true
```

`~/.copilot/instructions` is a VS Code default folder that may also hold your own
instruction files, so match on the generated-by marker rather than deleting the folder.

The `find` above removes symlinks only. Cursor's SI commands are ordinary files, so
`adapters/cursor/install.sh --uninstall` deletes `SI.md` and `SI-*.md` in
`~/.cursor/commands` (or `CURSOR_HOME/commands`) only when the file contains the
generator marker from `build_commands.py` or `build_meta_commands.py`.
A command you wrote yourself, including one named `SI-*.md`, stays.

PI-Desktop:

```bash
bash adapters/pi-desktop/install.sh --uninstall
rm -f ~/.pi/agent/prompts/SI*.md   # generated /SI-* commands are not marker-tagged, so --uninstall leaves them
```

`--uninstall` removes only files carrying the adapter's marker; skills you wrote yourself stay. Check that no `SI*.md` in that folder is your own before the `rm`.

Hermes (links from the clone root; generated files and the rules block by hand):

```bash
CLONE="$(pwd)"
find ~/.hermes/profiles -type l -lname "${CLONE}/*" -delete
grep -rlE 'Generated by `build_(meta_)?commands\.py`' ~/.hermes/profiles/*/home/.claude/commands/SI*.md 2>/dev/null | xargs rm -f
sed -i.bak '/<!-- coco:rules-start -->/,/<!-- coco:rules-end -->/d' ~/.hermes/profiles/*/home/.claude/CLAUDE.md 2>/dev/null || true
rm -f ~/.hermes/profiles/*/home/.claude/CLAUDE.md.bak 2>/dev/null || true
```

The `grep` deletes only SI command files that carry the generator marker, and the `sed` removes only the Coco rules block. The installer also leaves a `CLAUDE.md.coco-bak` copy beside the file it edited.

Zed (the rules block and the skill links; the last two lines are for installs older than adapter version 0.2.0):

```bash
CLONE="$(pwd)"
bash scripts/write-rules-block.sh "${ZED_HOME:-$HOME/.config/zed}/AGENTS.md" --remove </dev/null
bash scripts/link-agents-skills.sh --uninstall
find "${ZED_HOME:-$HOME/.config/zed}" -type l -lname "${CLONE}/*" -delete
for f in rules/*.md; do old="${ZED_HOME:-$HOME/.config/zed}/rules/$(basename "$f")"; cmp -s "$f" "$old" && rm "$old"; done
```

`link-agents-skills.sh --uninstall` removes every Coco link in `~/.agents/skills/`, so leave it out if another tool uses them. The `cmp` guard removes a copied rule only if it is still identical to the one in the clone.

Windsurf (links from the clone root, plus the copied `.mdc` rules; use `$WINDSURF_HOME` in place of `~/.codeium/windsurf` if you set it):

```bash
CLONE="$(pwd)"
find ~/.codeium/windsurf -type l -lname "${CLONE}/*" -delete
for f in rules/cursor-mdc/*.mdc; do cmp -s "$f" ~/.codeium/windsurf/rules/"$(basename "$f")" && rm ~/.codeium/windsurf/rules/"$(basename "$f")"; done
```

Cline (links from the clone root, plus the copied rules; use `$CLINE_HOME` in place of `~/.cline` if you set it):

```bash
CLONE="$(pwd)"
find ~/.cline -type l -lname "${CLONE}/*" -delete
for f in rules/*.md; do cmp -s "$f" ~/.cline/rules/"$(basename "$f")" && rm ~/.cline/rules/"$(basename "$f")"; done
```

Roo Code (links from the clone root, plus the copied rules; use `$ROO_CODE_HOME` in place of `~/.roo-code` if you set it):

```bash
CLONE="$(pwd)"
find ~/.roo-code -type l -lname "${CLONE}/*" -delete
for f in rules/*.md; do cmp -s "$f" ~/.roo-code/rules/"$(basename "$f")" && rm ~/.roo-code/rules/"$(basename "$f")"; done
```

Each `cmp` guard removes a copied rule only if it is still identical to the one in the clone. The Cline installer also writes an MCP server entry to `~/.cline/data/settings/cline_mcp_settings.json`; the steps above do not remove it, so delete that entry by hand if you added the server.

File-generation adapters (`codex`, `generic`):

```bash
rm path/to/project/AGENTS.md
```

This removes `AGENTS.md` but not the `AGENTS.md.backup-*` files earlier installs created. Delete any you no longer need: `rm path/to/project/AGENTS.md.backup-*`.

VS Code with Continue (links from the clone root, plus the copied rules file):

```bash
CLONE="$(pwd)"
find ~/.continue -type l -lname "${CLONE}/*" -delete
for f in rules/*.md; do cmp -s "$f" ~/.continue/rules/"$(basename "$f")" && rm ~/.continue/rules/"$(basename "$f")"; done
```

The `cmp` guard removes a copied rule only if it is still identical to the one in the clone, and the `find` touches only links that point into the clone. Use `$CONTINUE_HOME` in place of `~/.continue` if you set it. Empty `skills/`, `agents/` and `rules/` folders are left behind; remove them if you like.

Aider (per project, plus the shared Super Intelligence command files):

```bash
cd path/to/your/project
for f in AGENTS.md .aider.conf.yml; do
  head -n 1 "$f" 2>/dev/null | grep -q 'coco-generated sha256=' && rm "$f"
done
ls -a | grep 'coco-backup'      # backups from earlier installs; restore or delete by hand
```

The Super Intelligence command files in `~/.coco/si-commands` are shared with the `codex` and `generic` adapters; remove that folder only when none of them is in use. The loop removes only files that still carry Coco's header, so a `.aider.conf.yml` you replaced is left alone. It checks the header, not the checksum: if you edited a generated file, copy your edits out first. The installer never deletes backups. To restore your own config, move the first backup back: `mv .aider.conf.yml.coco-backup .aider.conf.yml`.

---

## Conflicts

Existing target files are handled like this:

- Symlink adapters — non-symlink files are skipped (won't overwrite)
- File-generation adapters — an existing `AGENTS.md` is replaced only when the content changed, and the old one is backed up first as `AGENTS.md.backup-<timestamp>`; a re-run that produces the same content leaves the file untouched (the `aider` adapter backs up a file you edited first; see [Aider](#aider))

Use `--dry-run` to preview before any destructive action.
