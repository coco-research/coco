#!/usr/bin/env bash
# Issue #227: the zed adapter filled ~/.config/zed/rules and ~/.config/zed/agents, which Zed
# does not read. Zed reads personal instructions from ~/.config/zed/AGENTS.md and skills from
# ~/.agents/skills/<name>/ (https://zed.dev/docs/ai/instructions, https://zed.dev/docs/ai/skills).
# Outside a project its agent can open files under ~/.agents/skills only, so the rules have to be
# in AGENTS.md itself, and a path in them has to resolve there.
#
# Run from anywhere: bash tests/check-zed-adapter.sh
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
unset ZED_HOME AGENTS_HOME AGENTS_SKILLS_DIR COCO_HOME CLAUDE_HOME CURSOR_HOME XDG_CONFIG_HOME
fail=0
bad() { echo "  FAIL: $1"; fail=1; }

zed() { # <home> [flags]: install the way a user does
  local home=$1
  shift
  mkdir -p "$home" "$WORK/project"
  (cd "$WORK/project" && HOME="$home" bash "$ROOT/install.sh" --adapter zed "$@") >"$WORK/log" 2>&1 \
    || { tail -n 5 "$WORK/log"; bad "install.sh --adapter zed $* exited non-zero"; }
}

# A user who already has instructions and a skill of their own.
H="$WORK/home"
mkdir -p "$H/.config/zed" "$H/.agents/skills/mine"
printf 'My own instructions.\n' > "$H/.config/zed/AGENTS.md"
printf -- '---\nname: mine\ndescription: Mine.\n---\n' > "$H/.agents/skills/mine/SKILL.md"
zed "$H"
agents_md="$H/.config/zed/AGENTS.md"
skills="$H/.agents/skills"

grep -qxF 'My own instructions.' "$agents_md" || bad "the user's own instructions are gone from AGENTS.md"
[[ -f "$skills/mine/SKILL.md" && ! -L "$skills/mine" ]] || bad "the user's own skill is gone"

for rule in "$ROOT"/rules/cursor-mdc/*.mdc; do
  title="$(grep -m1 '^# ' "$rule")"
  n=$(grep -cxF -- "$title" "$agents_md" || true)
  [[ "$n" -eq 1 ]] || bad "AGENTS.md holds the rule $(basename "$rule") $n times, not once"
done

for skill in "$ROOT"/skills/*/SKILL.md "$ROOT"/systems/superintelligence/*/SKILL.md; do
  found=0
  for link in "$skills"/*/SKILL.md; do
    [[ "$link" -ef "$skill" ]] && { found=1; break; }
  done
  [[ $found -eq 1 ]] || bad "no link in ~/.agents/skills to ${skill#"$ROOT"/}"
done

# Every skill path in the rules opens in Zed, and none names Cursor's folder.
grep -n '\.cursor/skills' "$agents_md" && bad "AGENTS.md names ~/.cursor/skills"
grep -nF "$ROOT/skills" "$agents_md" && bad "AGENTS.md names skills in the checkout, which Zed cannot open"
grep -nE '`skills/[a-z]' "$agents_md" && bad "AGENTS.md names a skill relative to the user's project"
grep -nE '^(alwaysApply|globs):' "$agents_md" && bad "front matter of a rule is in AGENTS.md"
paths=$(grep -oE '~/\.agents/skills/[A-Za-z0-9._/-]*' "$agents_md" | sed 's/[.]$//' | sort -u)
[[ -n "$paths" ]] || bad "the rules name no skill path"
for p in $paths; do
  [[ -e "$H/${p#\~/}" ]] || bad "AGENTS.md names $p, which does not exist"
done

# A dropped line must not leave an empty code block behind.
awk '/^```/ { if (!open) { open = NR; next } if (NR == open + 1) exit 1; open = 0 }' "$agents_md" \
  || bad "AGENTS.md has an empty code block"

for dead in rules agents; do
  [[ ! -e "$H/.config/zed/$dead" ]] || bad "~/.config/zed/$dead was created; Zed does not read it"
done

# A second run changes nothing.
cp "$agents_md" "$WORK/first"
zed "$H"
cmp -s "$WORK/first" "$agents_md" || bad "a second install changed AGENTS.md"

# --dry-run writes nothing, --core-only leaves the bundles out.
zed "$WORK/dry" --dry-run
[[ -z "$(find "$WORK/dry" -type f -o -type l)" ]] || bad "--dry-run wrote files"
zed "$WORK/core" --core-only
[[ -e "$WORK/core/.agents/skills/prd-generator" ]] || bad "--core-only linked no core skill"
[[ ! -e "$WORK/core/.agents/skills/ai-super-intelligence" ]] || bad "--core-only linked a bundle skill"

zed "$WORK/one" --systems superintelligence
[[ -e "$WORK/one/.agents/skills/ai-super-intelligence" && ! -e "$WORK/one/.agents/skills/gsd-add-tests" ]] || bad "--systems superintelligence did not link that bundle alone"

# Run directly, the adapter delivers what install.sh delivers.
mkdir -p "$WORK/direct"
HOME="$WORK/direct" bash "$ROOT/adapters/zed/install.sh" >"$WORK/log" 2>&1 || { tail -n 5 "$WORK/log"; bad "adapters/zed/install.sh exited non-zero"; }
diff <(ls "$WORK/direct/.agents/skills") <(ls "$skills" | grep -vx mine) >/dev/null || bad "a direct run links other skills than install.sh"

[[ $fail -eq 0 ]] || exit 1
echo "PASS: zed gets the rules in AGENTS.md and the skills in ~/.agents/skills, and the user's own stay"
