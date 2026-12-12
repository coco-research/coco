#!/usr/bin/env bash
# Issue #458. Embedded rule bodies must not add top-level `##` headings to AGENTS.md:
# each top-level section (## Commands, ## Rules, ...) appears exactly once, so an
# outline reader or script that counts `##` sections gets the right answer.
# Checks both the core-only and the default install. Run from anywhere:
#   bash tests/check-codex-agents-md-sections.sh
set -euo pipefail

cd "$(dirname "$0")/.."
ROOT=$(pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Unit check for the demotion filter: a ```bash line inside a ```markdown example is
# content, so only the bare fence after it closes the example; the heading after that
# close is outside the fence and must be demoted.
sed -n '/^demote_headings() {/,/^}/p' "$ROOT/adapters/codex/install.sh" > "$tmp/demote.sh"
printf '%s\n' '```markdown' '```bash' 'echo hi' '```' '## Outside' > "$tmp/fence.md"
got=$(bash -c 'source "$1"; demote_headings < "$2"' _ "$tmp/demote.sh" "$tmp/fence.md")
want=$(printf '%s\n' '```markdown' '```bash' 'echo hi' '```' '#### Outside')
if [[ "$got" != "$want" ]]; then
  echo "FAIL: demote_headings mishandled a nested fence in a markdown example:" >&2
  printf '%s\n' "$got" >&2
  exit 1
fi

check_install() {
  local label=$1; shift
  local dir="$tmp/$label"
  mkdir -p "$dir/proj" "$dir/home"
  if ! (cd "$dir/proj" && env -u CLAUDE_HOME -u CURSOR_HOME -u COCO_HOME -u XDG_CONFIG_HOME \
      HOME="$dir/home" bash "$ROOT/adapters/codex/install.sh" "$@" >"$dir/log" 2>&1); then
    echo "FAIL: codex install ($label) exited non-zero" >&2
    cat "$dir/log" >&2
    exit 1
  fi

  local agents="$dir/proj/AGENTS.md"
  if [[ ! -s "$agents" ]]; then
    echo "FAIL: codex install ($label) wrote no AGENTS.md" >&2
    exit 1
  fi

  # A file with no `## ` sections at all must not pass, and the core sections must exist.
  local heading
  for heading in '## Commands' '## Rules' '## Skills'; do
    if ! grep -qxF "$heading" "$agents"; then
      echo "FAIL: ($label) expected section '$heading' is missing from AGENTS.md" >&2
      exit 1
    fi
  done

  local dups
  dups=$(grep '^## ' "$agents" | sort | uniq -c | awk '$1 > 1 { $1 = $1; print }' || true)
  if [[ -n "$dups" ]]; then
    echo "FAIL: ($label) duplicate top-level AGENTS.md sections (count, heading):" >&2
    printf '%s\n' "$dups" >&2
    exit 1
  fi

  # The demoted rule heading must still be there, so the check cannot pass by dropping text.
  if ! grep -qxF '#### Commit Message Format' "$agents"; then
    echo "FAIL: ($label) expected rule heading '#### Commit Message Format' is missing from AGENTS.md" >&2
    exit 1
  fi
}

check_install core --core-only
check_install default

echo "ok: each top-level AGENTS.md section appears once (core-only and default install)"
