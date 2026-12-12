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

# Unit checks for the demotion filter. install.sh runs its generator when sourced, so the
# function is extracted by its exact header and closing brace; if that finds nothing
# (the function was moved or reformatted), fail with a clear message instead of a
# "command not found" from a later step.
demote_src="$tmp/demote.sh"
sed -n '/^demote_headings() {$/,/^}$/p' "$ROOT/adapters/codex/install.sh" > "$demote_src"
if ! grep -qx 'demote_headings() {' "$demote_src" || ! bash -n "$demote_src"; then
  echo "FAIL: could not extract demote_headings from adapters/codex/install.sh (moved or reformatted?)" >&2
  exit 1
fi

# demote_case NAME INPUT WANT: feeds INPUT (printf format lines) through the filter.
demote_case() {
  local name=$1 input=$2 want=$3 got
  got=$(bash -c 'source "$1"; demote_headings < "$2"' _ "$demote_src" "$input")
  if [[ "$got" != "$want" ]]; then
    echo "FAIL: demote_headings ($name) produced the wrong output:" >&2
    printf '%s\n' "$got" >&2
    exit 1
  fi
}

# A ```bash line inside a ```markdown example is content; only the bare fence closes the
# example, and the heading after that close is outside the fence and must be demoted.
printf '%s\n' '```markdown' '```bash' 'echo hi' '```' '## Outside' > "$tmp/fence.md"
demote_case nested-fence "$tmp/fence.md" "$(printf '%s\n' '```markdown' '```bash' 'echo hi' '```' '#### Outside')"

# A longer opener needs a closer at least as long: a bare ``` does not close a ````
# block, so the heading before the ```` close is inside the example and is demoted.
printf '%s\n' '````markdown' '```' '## Inside' '````' '## Outside' > "$tmp/len.md"
demote_case longer-fence "$tmp/len.md" "$(printf '%s\n' '````markdown' '```' '#### Inside' '````' '#### Outside')"

# Tilde fences are code too: a heading in a ~~~ block is left alone.
printf '%s\n' '~~~sh' '## comment' '~~~' '## Outside' > "$tmp/tilde.md"
demote_case tilde-fence "$tmp/tilde.md" "$(printf '%s\n' '~~~sh' '## comment' '~~~' '#### Outside')"

# H1 must land below the `### <rule-name>` level, not at it.
printf '%s\n' '# Security Rules' '### Sub' > "$tmp/h1.md"
demote_case h1-floor "$tmp/h1.md" "$(printf '%s\n' '#### Security Rules' '##### Sub')"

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
