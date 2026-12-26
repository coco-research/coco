#!/usr/bin/env bash
# Every adapter that writes into its own home must have a removal step in the
# Uninstall section of docs/install.md (#210). Windsurf, Cline and Roo Code were
# missing, and their copied rules are not covered by the symlink sweep.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DOC="$ROOT/docs/install.md"
[ -f "$DOC" ] || { echo "FAIL: docs/install.md not found"; exit 1; }

# Extract the Uninstall section up to the next level-2 heading (not to a fixed
# "## Conflicts" heading, which could be missing or renamed).
section=$(awk '/^## Uninstall$/ {f=1; next} /^## / {f=0} f' "$DOC")
[ -n "$section" ] || { echo "FAIL: no Uninstall section in docs/install.md"; exit 1; }

status=0
for home in '~/.codeium/windsurf' '~/.cline' '~/.roo-code'; do
  # A removal step is a line that both names the home and runs find or rm on it.
  # The command may start a line or follow whitespace, a backtick, a quote, '(' or '$(',
  # so inline code and command substitutions count too.
  # The home must end at a path boundary, so '~/.cline' does not match '~/.clinefoo'.
  # Single-pass bash matching avoids a grep -q pipeline (SIGPIPE under pipefail).
  home_re="${home//./\\.}"
  found=0
  while IFS= read -r line; do
    [[ $line =~ (^|[^[:alnum:]_./-])(find|rm)[[:space:]] ]] || continue
    if [[ $line =~ $home_re([^[:alnum:]_.-]|$) ]]; then found=1; break; fi
  done <<<"$section"
  if [ "$found" -eq 0 ]; then
    echo "FAIL: Uninstall section has no removal step for $home"
    status=1
  fi
done
[ "$status" -eq 0 ] || exit 1
echo "PASS: Uninstall section covers windsurf, cline and roo-code homes"
