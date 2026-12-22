#!/usr/bin/env bash
# Standalone zero-dependency checker: counts repository assets directly from the
# tree and verifies every numeric claim in README.md against disk truth.
# Works with POSIX utilities + bash 3.2+ (zero Python, PyYAML, Node, or jq).
#
# Usage:
#   bash scripts/count-readme-claims.sh [--root DIR] [--readme FILE] [--no-git] [--json]
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
README=""
USE_GIT=1
JSON_ONLY=0

usage() {
  cat <<'EOF'
Usage: bash scripts/count-readme-claims.sh [OPTIONS]

Walk the repository tree directly (no Python/Node/jq required) and compare
every counted metric against the numeric claims in README.md.

Options:
  --root DIR     Repository root to count (default: script parent directory)
  --readme FILE  README file to check (default: <root>/README.md)
  --no-git       Walk the filesystem with find instead of git ls-files
  --json         Print tree counts as JSON only and exit 0
  -h, --help     Show this help message
EOF
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --root)
      shift
      [ "$#" -gt 0 ] || { echo "ERROR: --root requires a directory" >&2; exit 2; }
      ROOT="$1"
      ;;
    --readme)
      shift
      [ "$#" -gt 0 ] || { echo "ERROR: --readme requires a file path" >&2; exit 2; }
      README="$1"
      ;;
    --no-git)
      USE_GIT=0
      ;;
    --json)
      JSON_ONLY=1
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "ERROR: unknown argument: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
  shift
done

[ -d "$ROOT" ] || { echo "ERROR: root directory not found: $ROOT" >&2; exit 2; }
ROOT="$(cd "$ROOT" && pwd)"
if [ -z "$README" ]; then
  README="$ROOT/README.md"
fi

TMPDIR_WORK="$(mktemp -d "${TMPDIR:-/tmp}/coco-count-tree.XXXXXX")"
cleanup() { rm -rf "$TMPDIR_WORK"; }
trap cleanup EXIT

FILES_LIST="$TMPDIR_WORK/files.txt"
DEPT_COUNTS="$TMPDIR_WORK/dept_counts.tsv"
SOURCE_MODE="find"

if [ "$USE_GIT" -eq 1 ] && [ -e "$ROOT/.git" ] && command -v git >/dev/null 2>&1; then
  if git -C "$ROOT" ls-files > "$FILES_LIST" 2>/dev/null && [ -s "$FILES_LIST" ]; then
    SOURCE_MODE="git"
  fi
fi

if [ "$SOURCE_MODE" != "git" ]; then
  (cd "$ROOT" && find . -type f ! -path './.git/*' | sed 's|^\./||' | LC_ALL=C sort) > "$FILES_LIST"
fi

METRICS_SH="$TMPDIR_WORK/metrics.sh"
awk -v root_dir="$ROOT" -v dept_out="$DEPT_COUNTS" '
function is_held(fullpath,    ln, line_no, held_flag) {
  line_no = 0
  held_flag = 0
  while ((getline ln < fullpath) > 0) {
    sub(/\r$/, "", ln)
    line_no++
    if (line_no == 1) {
      if (ln != "---") break
      continue
    }
    if (ln == "---" || ln == "...") break
    if (ln ~ /^[[:space:]]*status:[[:space:]]*["'\'']?held["'\'']?[[:space:]]*(#.*)?$/) {
      held_flag = 1
      break
    }
  }
  close(fullpath)
  return held_flag
}
{
  p = $0
  # Skills: 4 structural shapes, deduplicated by path
  if (p ~ /^skills\/[^\/]+\/SKILL\.md$/) {
    if (!(p in seen_skill)) { seen_skill[p] = 1; core_skills++ }
  } else if (p ~ /^systems\/[^\/]+\/skills\/[^\/]+\/SKILL\.md$/ ||
             p ~ /^systems\/[^\/]+\/[^\/]+\/SKILL\.md$/ ||
             p ~ /^adapters\/[^\/]+\/skills\/[^\/]+\/SKILL\.md$/) {
    if (!(p in seen_skill)) { seen_skill[p] = 1; bundle_skills++ }
  }

  # Shipped commands + namespaces
  if (p ~ /^commands\/[^\/]+\/[^\/]+\.md$/) {
    shipped_cmds++
    n = split(p, parts, "/")
    cmd_ns[parts[2]] = 1
  }

  # Agents (core + bundle)
  if (p ~ /^agents\/[^\/]+\.md$/) {
    n = split(p, parts, "/")
    f = parts[2]
    if (f != "README.md" && f != "INDEX.md" && f != "PROMPT-DEFENSE.md" && f != "THIRD-PARTY.md") {
      core_agents++
    }
  } else if (p ~ /^systems\/[^\/]+\/agents\/[^\/]+\.md$/) {
    n = split(p, parts, "/")
    f = parts[4]
    if (f != "README.md" && f != "INDEX.md") {
      bundle_agents++
    }
  }

  # Cross-IDE Cursor MDC rules
  if (p ~ /^rules\/cursor-mdc\/[^\/]+\.mdc$/) {
    rules_count++
  }

  # Adapters (directories holding >= 1 file)
  if (p ~ /^adapters\/[^\/]+\/.+$/) {
    n = split(p, parts, "/")
    adapters[parts[2]] = 1
  }

  # Super Intelligence departments and active (non-held) personas
  if (p ~ /^systems\/superintelligence\/[^\/]+\/personas\/[^\/]+\.md$/) {
    n = split(p, parts, "/")
    dept = parts[3]
    depts[dept] = 1
    if (!is_held(root_dir "/" p)) {
      dept_personas[dept]++
      total_personas++
    }
  }
}
END {
  ns_count = 0; for (k in cmd_ns) ns_count++
  ad_count = 0; for (k in adapters) ad_count++
  dept_count = 0; for (k in depts) dept_count++

  total_skills = core_skills + bundle_skills
  # Generated /SI-* commands: 17 cross-team (/SI, /SI-Orchestrate, 15 verbs) + 25 per department
  generated_si = (dept_count > 0) ? (17 + 25 * dept_count) : 0
  total_cmds = shipped_cmds + generated_si
  total_agents = core_agents + bundle_agents

  printf "SKILLS_CORE=%d\n", core_skills + 0
  printf "SKILLS_BUNDLE=%d\n", bundle_skills + 0
  printf "SKILLS_TOTAL=%d\n", total_skills + 0
  printf "CMDS_SHIPPED=%d\n", shipped_cmds + 0
  printf "CMDS_NAMESPACES=%d\n", ns_count + 0
  printf "CMDS_GENERATED_SI=%d\n", generated_si + 0
  printf "CMDS_TOTAL=%d\n", total_cmds + 0
  printf "AGENTS_CORE=%d\n", core_agents + 0
  printf "AGENTS_BUNDLE=%d\n", bundle_agents + 0
  printf "AGENTS_TOTAL=%d\n", total_agents + 0
  printf "RULES_TOTAL=%d\n", rules_count + 0
  printf "ADAPTERS_TOTAL=%d\n", ad_count + 0
  printf "DEPTS_TOTAL=%d\n", dept_count + 0
  printf "PERSONAS_TOTAL=%d\n", total_personas + 0

  for (k in depts) {
    printf "%s\t%d\n", k, dept_personas[k] + 0 > dept_out
  }
  close(dept_out)
}
' "$FILES_LIST" > "$METRICS_SH"

# shellcheck disable=SC1090
. "$METRICS_SH"

if [ "$JSON_ONLY" -eq 1 ]; then
  printf '{\n'
  printf '  "source": "%s",\n' "$SOURCE_MODE"
  printf '  "skills": {"total": %d, "core": %d, "bundle": %d},\n' "$SKILLS_TOTAL" "$SKILLS_CORE" "$SKILLS_BUNDLE"
  printf '  "commands": {"total": %d, "shipped": %d, "generated_si": %d, "namespaces": %d},\n' "$CMDS_TOTAL" "$CMDS_SHIPPED" "$CMDS_GENERATED_SI" "$CMDS_NAMESPACES"
  printf '  "agents": {"total": %d, "core": %d, "bundle": %d},\n' "$AGENTS_TOTAL" "$AGENTS_CORE" "$AGENTS_BUNDLE"
  printf '  "rules": %d,\n' "$RULES_TOTAL"
  printf '  "adapters": %d,\n' "$ADAPTERS_TOTAL"
  printf '  "departments": %d,\n' "$DEPTS_TOTAL"
  printf '  "personas": %d\n' "$PERSONAS_TOTAL"
  printf '}\n'
  exit 0
fi

[ -f "$README" ] || { echo "ERROR: README not found: $README" >&2; exit 2; }

echo "=== Tree truth ($SOURCE_MODE walk of $ROOT) ==="
printf "  skills=%d (%d core + %d bundle)\n" "$SKILLS_TOTAL" "$SKILLS_CORE" "$SKILLS_BUNDLE"
printf "  commands=%d (%d shipped across %d namespaces + %d generated /SI-*)\n" "$CMDS_TOTAL" "$CMDS_SHIPPED" "$CMDS_NAMESPACES" "$CMDS_GENERATED_SI"
printf "  agents=%d (%d core + %d bundle) | rules=%d | adapters=%d\n" "$AGENTS_TOTAL" "$AGENTS_CORE" "$AGENTS_BUNDLE" "$RULES_TOTAL" "$ADAPTERS_TOTAL"
printf "  personas=%d across %d departments\n" "$PERSONAS_TOTAL" "$DEPTS_TOTAL"
echo ""
echo "=== Checking README claims ($README) ==="

awk \
  -v skills_total="$SKILLS_TOTAL" \
  -v skills_core="$SKILLS_CORE" \
  -v skills_bundle="$SKILLS_BUNDLE" \
  -v cmds_total="$CMDS_TOTAL" \
  -v cmds_shipped="$CMDS_SHIPPED" \
  -v cmds_ns="$CMDS_NAMESPACES" \
  -v cmds_si="$CMDS_GENERATED_SI" \
  -v agents_total="$AGENTS_TOTAL" \
  -v agents_core="$AGENTS_CORE" \
  -v agents_bundle="$AGENTS_BUNDLE" \
  -v rules_total="$RULES_TOTAL" \
  -v adapters_total="$ADAPTERS_TOTAL" \
  -v depts_total="$DEPTS_TOTAL" \
  -v personas_total="$PERSONAS_TOTAL" \
  -v dept_file="$DEPT_COUNTS" '
BEGIN {
  while ((getline line < dept_file) > 0) {
    split(line, kv, "\t")
    dept_map[kv[1]] = kv[2] + 0
  }
  close(dept_file)

  label_to_slug["Engineering"] = "engineering"
  label_to_slug["AI"] = "ai"
  label_to_slug["Product & Design"] = "product-design"
  label_to_slug["Finance"] = "finance"
  label_to_slug["Trading"] = "trading"
  label_to_slug["Climate & Energy"] = "climate-energy"
  label_to_slug["Legal & IP"] = "legal-ip"
  label_to_slug["Risk & Compliance (GRC)"] = "risk-compliance"
  label_to_slug["Strategy"] = "strategy"
  label_to_slug["Data & Analytics"] = "data-analytics"
  label_to_slug["Healthcare & Life Sciences"] = "healthcare-life-sciences"
  label_to_slug["Education & EdTech"] = "education-edtech"
  label_to_slug["Sales / GTM / Marketing"] = "gtm"

  checked = 0
  failed = 0
}
function check_val(label, line_no, claimed, actual) {
  checked++
  if ((claimed + 0) == (actual + 0)) {
    printf "  PASS  L%-4d %-40s readme=%-4d tree=%-4d\n", line_no, label, claimed, actual
  } else {
    printf "  FAIL  L%-4d %-40s readme=%-4d tree=%-4d\n", line_no, label, claimed, actual
    failed++
  }
}
function extract_after(str, prefix,    pos, tail) {
  pos = index(str, prefix)
  if (pos == 0) return ""
  tail = substr(str, pos + length(prefix))
  if (match(tail, /^[0-9]+/)) {
    return substr(tail, RSTART, RLENGTH)
  }
  return ""
}
{
  ln = NR
  line = $0
  sub(/\r$/, "", line)

  # 1. Hero alt text
  if (index(line, "alt=\"Coco Super Intelligence: ") > 0) {
    v = extract_after(line, "alt=\"Coco Super Intelligence: ")
    if (v != "") check_val("hero-alt personas", ln, v, personas_total)
    v = extract_after(line, "PERSONAS | ")
    if (v != "") check_val("hero-alt skills", ln, v, skills_total)
    v = extract_after(line, "SKILLS | ")
    if (v != "") check_val("hero-alt commands", ln, v, cmds_total)
  }

  # 2. Subtitle & intro prose
  if (index(line, "advisory board of ") > 0 && index(line, " expert personas") > 0) {
    v = extract_after(line, "advisory board of ")
    if (v != "") check_val("subtitle personas", ln, v, personas_total)
  }
  if (index(line, " install adapters)") > 0) {
    if (match(line, /\([0-9]+ install adapters\)/)) {
      s = substr(line, RSTART + 1, RLENGTH - 1)
      sub(/ install adapters\)/, "", s)
      check_val("intro install adapters", ln, s, adapters_total)
    }
  }
  if (index(line, "The full repository holds ") > 0) {
    v = extract_after(line, "The full repository holds ")
    if (v != "") check_val("intro personas", ln, v, personas_total)
    v = extract_after(line, "personas across ")
    if (v != "") check_val("intro departments", ln, v, depts_total)
    if (match(line, /\*\*[0-9]+ skills\*\*/)) {
      s = substr(line, RSTART + 2, RLENGTH - 2)
      sub(/ skills\*\*/, "", s)
      check_val("intro skills", ln, s, skills_total)
    }
    if (match(line, /\*\*[0-9]+ commands\*\*/)) {
      s = substr(line, RSTART + 2, RLENGTH - 2)
      sub(/ commands\*\*/, "", s)
      check_val("intro commands", ln, s, cmds_total)
    }
  }

  # 3. Shields badges
  if (index(line, "img.shields.io/badge/skills-") > 0) {
    v = extract_after(line, "img.shields.io/badge/skills-")
    if (v != "") check_val("badge skills", ln, v, skills_total)
  }
  if (index(line, "img.shields.io/badge/commands-") > 0) {
    v = extract_after(line, "img.shields.io/badge/commands-")
    if (v != "") check_val("badge commands", ln, v, cmds_total)
  }
  if (index(line, "img.shields.io/badge/personas-") > 0) {
    v = extract_after(line, "img.shields.io/badge/personas-")
    if (v != "") check_val("badge personas", ln, v, personas_total)
  }

  # 4. Skills catalog prose
  if (index(line, "Coco ships **") > 0 && index(line, "across bundles)") > 0) {
    v = extract_after(line, "Coco ships **")
    if (v != "") check_val("catalog skills total", ln, v, skills_total)
    if (match(line, /\([0-9]+ core \+ [0-9]+ across bundles\)/)) {
      s = substr(line, RSTART + 1, RLENGTH - 2)
      split(s, parts, " ")
      check_val("catalog skills core", ln, parts[1], skills_core)
      check_val("catalog skills bundle", ln, parts[4], skills_bundle)
    }
  }
  if (index(line, "every one of the ") > 0 && index(line, " skills") > 0) {
    v = extract_after(line, "every one of the ")
    if (v != "") check_val("catalog summary skills", ln, v, skills_total)
  }

  # 5. Commands prose
  if (index(line, "customer-facing slash commands") > 0) {
    v = extract_after(line, "Coco delivers **")
    if (v != "") check_val("commands total", ln, v, cmds_total)
    if (match(line, /\*\*[0-9]+ shipped commands\*\* across [0-9]+ namespaces/)) {
      s = substr(line, RSTART + 2, RLENGTH - 2)
      split(s, parts, " ")
      check_val("commands shipped", ln, parts[1], cmds_shipped)
      check_val("commands namespaces", ln, parts[5], cmds_ns)
    }
    if (match(line, /\*\*[0-9]+ generated/)) {
      s = substr(line, RSTART + 2, RLENGTH - 2)
      sub(/ generated/, "", s)
      check_val("commands generated /SI-*", ln, s, cmds_si)
    }
  }

  # 6. Architecture diagram box (catches drifted Mermaid counts)
  if (match(line, /\([0-9]+ skills, [0-9]+ shipped \+/)) {
    s = substr(line, RSTART + 1, RLENGTH - 1)
    split(s, parts, " ")
    check_val("diagram skills", ln, parts[1], skills_total)
    check_val("diagram commands shipped", ln, parts[3], cmds_shipped)
  }
  if (match(line, />[0-9]+ \/SI-\* commands/)) {
    s = substr(line, RSTART + 1, RLENGTH - 1)
    sub(/ \/SI-\* commands/, "", s)
    check_val("diagram generated /SI-*", ln, s, cmds_si)
  }

  # 7. Stat tiles (<h3>N</h3>)
  if (index(line, "</h3><sub>Skills</sub>") > 0) {
    v = extract_after(line, "<h3>")
    if (v != "") check_val("tile skills total", ln, v, skills_total)
    v = extract_after(line, "<small>")
    if (v != "") check_val("tile skills core", ln, v, skills_core)
    v = extract_after(line, "Core + ")
    if (v != "") check_val("tile skills bundle", ln, v, skills_bundle)
  }
  if (index(line, "</h3><sub>Slash Commands</sub>") > 0) {
    v = extract_after(line, "<h3>")
    if (v != "") check_val("tile commands total", ln, v, cmds_total)
    v = extract_after(line, "<small>")
    if (v != "") check_val("tile commands shipped", ln, v, cmds_shipped)
    v = extract_after(line, "Core + ")
    if (v != "") check_val("tile commands generated", ln, v, cmds_si)
  }
  if (index(line, "</h3><sub>Specialized Agents</sub>") > 0) {
    v = extract_after(line, "<h3>")
    if (v != "") check_val("tile agents total", ln, v, agents_total)
    v = extract_after(line, "<small>")
    if (v != "") check_val("tile agents core", ln, v, agents_core)
    v = extract_after(line, "Core + ")
    if (v != "") check_val("tile agents bundle", ln, v, agents_bundle)
  }
  if (index(line, "</h3><sub>Expert Personas</sub>") > 0) {
    v = extract_after(line, "<h3>")
    if (v != "") check_val("tile personas total", ln, v, personas_total)
  }
  if (index(line, "</h3><sub>Cross-IDE Rules</sub>") > 0) {
    v = extract_after(line, "<h3>")
    if (v != "") check_val("tile rules total", ln, v, rules_total)
  }

  # 8. Spec table rows
  if (index(line, "<strong>Adapters</strong>") > 0) {
    v = extract_after(line, "</td><td>")
    if (v != "") check_val("spec-table adapters", ln, v, adapters_total)
  }
  if (index(line, "adapters total)") > 0 && match(line, /\([0-9]+ adapters total\)/)) {
    s = substr(line, RSTART + 1, RLENGTH - 1)
    sub(/ adapters total\)/, "", s)
    check_val("install-note adapters", ln, s, adapters_total)
  }
  if (index(line, "Core install ships ") > 0) {
    if (match(line, /Core install ships [0-9]+ skills \+ [0-9]+ commands \+ [0-9]+ agents \+ [0-9]+ rules/)) {
      s = substr(line, RSTART, RLENGTH)
      split(s, parts, " ")
      check_val("footnote core skills", ln, parts[4], skills_core)
      check_val("footnote core commands", ln, parts[7], cmds_shipped)
      check_val("footnote core agents", ln, parts[10], agents_core)
      check_val("footnote core rules", ln, parts[13], rules_total)
    }
  }

  # 9. Personas header & all 13 department table rows
  if (index(line, "expert personas**, organized across ") > 0) {
    v = extract_after(line, "**")
    if (v != "") check_val("personas table header total", ln, v, personas_total)
    v = extract_after(line, "organized across ")
    if (v != "") check_val("personas table header depts", ln, v, depts_total)
  }
  if (line ~ /^\| \*\*[^*]+\*\* \| [0-9]+ \|/) {
    s = line
    sub(/^\| \*\*/, "", s)
    split(s, parts, /\*\* \| /)
    lbl = parts[1]
    if (lbl in label_to_slug) {
      slug = label_to_slug[lbl]
      if (match(parts[2], /^[0-9]+/)) {
        claimed = substr(parts[2], RSTART, RLENGTH)
        check_val("dept " slug, ln, claimed, dept_map[slug] + 0)
      }
    }
  }
}
END {
  printf "\nSummary: checked=%d failed=%d\n", checked, failed
  if (checked == 0) {
    print "ERROR: matched 0 numeric claims in README (fail closed)" > "/dev/stderr"
    exit 1
  }
  if (failed > 0) {
    exit 1
  }
}
' "$README"
