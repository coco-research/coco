#!/usr/bin/env bash
# The codex adapter (generic and aider run it too) pastes rules/cursor-mdc/*.mdc into AGENTS.md.
# Every line below a rule's front matter must get there. It did not: each `---` line in a body
# switched the text off until the next one. The other codex tests compare adapters with each
# other or look at titles and paths, so they passed.
#
# Two changes are expected: a skill or memory path the install does not have points into the
# checkout, and a line that names a skill file Coco does not ship is left out (with its code
# block, if that empties it).
#
# Run from anywhere: bash tests/check-codex-rules-body.sh
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
unset CDPATH COCO_HOME COCO_ADAPTER_LABEL COCO_AUTODETECTED

mkdir -p "$WORK/home" "$WORK/proj"
if ! (cd "$WORK/proj" && HOME="$WORK/home" bash "$ROOT/adapters/codex/install.sh" >"$WORK/log" 2>&1); then
  tail -n 5 "$WORK/log"
  echo "FAIL: the codex install exited non-zero"
  exit 1
fi

python3 - "$ROOT" "$WORK/proj/AGENTS.md" <<'PY'
import glob, os, re, sys

root, agents = sys.argv[1:]

def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read().splitlines()

def body(lines):
    if lines and lines[0] == "---" and "---" in lines[1:]:
        lines = lines[lines.index("---", 1) + 1:]
    return lines

def same(line):
    # One spelling for a path, before and after the adapter rewrites it.
    for name, template in (("~/.claude/CLAUDE.md", "global"), ("./ProjectName/CLAUDE.local.md", "project"),
                           ("./CLAUDE.local.md", "project")):
        line = line.replace(name, "%s/templates/memory/%s-memory-template.md" % (root, template))
    for prefix in (root + "/skills/", "~/.cursor/skills/[skill-name]/", "~/.cursor/skills/"):
        line = line.replace(prefix, "skills/")
    # The adapter quotes a path that it rewrites inside a command.
    return re.sub(r'"((?:%s/templates|skills)/[^"]*)"' % re.escape(root), r"\1", line)

def not_shipped(line):
    for rel in re.findall(r"(?:~/\.cursor/|`)skills/([^\s`]*)", line):
        rel = rel.rstrip(".,;:)")
        if rel.startswith("[skill-name]"):
            continue
        if any(c in rel for c in "[]<>{}*") or "..." in rel:
            return True
        if not os.path.exists(os.path.join(root, "skills", rel)):
            return True
    return False

def expected(lines):
    out = []
    for line in body(lines):
        if not_shipped(line):
            continue
        if line.strip() == "```" and out and out[-1].lstrip().startswith("```") \
                and sum(l.lstrip().startswith("```") for l in out) % 2:
            out.pop()
            continue
        out.append(same(line))
    return out

def trim(lines):
    while lines and not lines[-1]:
        lines = lines[:-1]
    return lines

output = read(agents)
rules = sorted(glob.glob(os.path.join(root, "rules", "cursor-mdc", "*.mdc")))
if not rules:
    sys.exit("FAIL: no rule files")

starts, at = [], output.index("## Rules")
for rule in rules:
    at = output.index("### " + os.path.basename(rule)[:-4], at + 1)
    starts.append(at)

bad = 0
for rule, start, end in zip(rules, starts, starts[1:] + [len(output)]):
    want = trim(expected(read(rule)))
    got = trim([same(l) for l in output[start + 1:end]])
    if want == got:
        continue
    bad += 1
    i = next((i for i, (a, b) in enumerate(zip(want, got)) if a != b), min(len(want), len(got)))
    print("FAIL: %s: AGENTS.md has %d of its %d body lines; first difference at body line %d"
          % (os.path.basename(rule), len(got), len(want), i + 1))
    print("  rule:      %r" % (want[i] if i < len(want) else "<end>"))
    print("  AGENTS.md: %r" % (got[i] if i < len(got) else "<end>"))
if bad:
    sys.exit(1)
print("PASS: AGENTS.md holds every body line of all %d rules" % len(rules))
PY
