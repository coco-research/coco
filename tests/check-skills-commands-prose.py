#!/usr/bin/env python3
"""Assert README.md's freeform skills/commands prose matches docs/asset-counts.json.

The pre-existing checks in tests/check-asset-counts.sh only ever read the shields
badge, the stat-tile <h3> cells, and the "Total Skills" spec-table row. Five
sentences say the same numbers in plain prose and were never covered by anything,
so they drifted independently: the hero line, the Skills Catalog opener (with a
"core + bundle" breakdown), the "Full catalog" summary, and two "Core install"
sentences (one HTML, one prose) each carrying a four-way breakdown.

Each check below is anchored to one specific, known sentence rather than any
"N skills" occurrence in the file. A generic version of that pattern would
false-positive on legitimate per-bundle prose that is correct as written and
not supposed to equal the repo-wide total or the core-only counts — e.g. "An
orchestration engine of **68 skills and 24 agents**" (GSD) or "**6 skills**"
(Brain). This script does not check those, or any other skills/commands mention
in the tree; it covers exactly the five sentences below. New prose claims of the
repo-wide total or the core-only breakdown need a new anchored check added here.

Where a sentence carries a breakdown, this also asserts the parts sum to the
stated total, independent of comparing each part to the source of truth — this
is the exact defect class found here: a total that was updated while its own
parenthetical breakdown was left at a stale sum.

Run from repo root: python3 tests/check-skills-commands-prose.py
"""
import json
import re
import subprocess
import sys

fail = 0


def fail_(msg):
    global fail
    print(f'  FAIL: {msg}')
    fail = 1


def pass_(msg):
    print(f'  PASS: {msg}')


counts = json.load(open('docs/asset-counts.json'))
SKILLS = counts['skills']['total']
SKILLS_CORE = counts['skills']['core']
SKILLS_BUNDLE = counts['skills']['bundle']
COMMANDS = counts['commands']['customer_facing']
COMMANDS_SHIPPED = counts['commands']['shipped']
AGENTS_CORE = counts['agents']['core']
RULES = counts['rules']

print(f'=== truth: skills={SKILLS} (core={SKILLS_CORE}, bundle={SKILLS_BUNDLE}) '
      f'commands.customer_facing={COMMANDS} (shipped={COMMANDS_SHIPPED}) '
      f'agents.core={AGENTS_CORE} rules={RULES} ===')

README = 'README.md'
text = open(README).read()


def check(pattern, label, expect_groups):
    """expect_groups: tuple of expected ints, matched 1:1 against capture groups."""
    m = re.search(pattern, text)
    if not m:
        fail_(f'{README}: could not find {label} (pattern not found)')
        return
    got = tuple(int(g) for g in m.groups())
    if got != expect_groups:
        fail_(f'{README}: {label} claims {got}, truth is {expect_groups}')
    else:
        pass_(f'{README}: {label} {got} matches')


def check_sum(parts, total, label):
    if sum(parts) != total:
        fail_(f'{README}: {label} breakdown {parts} sums to {sum(parts)}, not its own stated total {total}')
    else:
        pass_(f'{README}: {label} breakdown {parts} sums to its own stated total ({total})')


# 1. Hero line: "N personas across D departments, **S skills**[^installed] and **C commands** in the full catalog (coco <version or commit>, <date>)."
PERSONAS = counts['personas']['total']
DEPARTMENTS = counts['departments']['total']
check(r'(\d+) personas across (\d+) departments, \*\*(\d+) skills\*\*\[\^installed\] and \*\*(\d+) commands\*\* in the full catalog \(coco [^)]+\)',
      'hero line', (PERSONAS, DEPARTMENTS, SKILLS, COMMANDS))

# 2. Skills Catalog opener: "Coco ships **N skills** (X core + Y across bundles)."
m = re.search(r'Co[Cc]o ships \*\*(\d+) skills\*\* \((\d+) core \+ (\d+) across bundles\)', text)
if not m:
    fail_(f'{README}: could not find Skills Catalog opener (pattern not found)')
else:
    total, core, bundle = (int(g) for g in m.groups())
    if (total, core, bundle) != (SKILLS, SKILLS_CORE, SKILLS_BUNDLE):
        fail_(f'{README}: Skills Catalog opener claims total={total} core={core} bundle={bundle}, '
              f'truth is total={SKILLS} core={SKILLS_CORE} bundle={SKILLS_BUNDLE}')
    else:
        pass_(f'{README}: Skills Catalog opener ({total}, {core}, {bundle}) matches')
    check_sum((core, bundle), total, 'Skills Catalog opener')

# 3. Full catalog summary: "every one of the N skills"
check(r'Full catalog — every one of the (\d+) skills', 'full catalog summary', (SKILLS,))

# 4. "Core install:" HTML sub line with a four-way breakdown.
m = re.search(
    r'<sub><strong>Core install:</strong> (\d+) active assets '
    r'\((\d+) Skills, (\d+) Commands, (\d+) Agents, (\d+) Rules\)</sub>', text)
if not m:
    fail_(f'{README}: could not find "Core install:" sub line (pattern not found)')
else:
    total, sk, cm, ag, ru = (int(g) for g in m.groups())
    expect = (SKILLS_CORE, COMMANDS_SHIPPED, AGENTS_CORE, RULES)
    if (sk, cm, ag, ru) != expect:
        fail_(f'{README}: "Core install:" sub line claims {(sk, cm, ag, ru)}, truth is {expect}')
    else:
        pass_(f'{README}: "Core install:" sub line {(sk, cm, ag, ru)} matches')
    check_sum((sk, cm, ag, ru), total, '"Core install:" sub line')

# 5. "Core install ships N skills + M commands + K agents + R rules (Q active assets)." prose sentence.
m = re.search(
    r'Core install ships (\d+) skills \+ (\d+) commands \+ (\d+) agents \+ (\d+) rules '
    r'\((\d+) active assets\)', text)
if not m:
    fail_(f'{README}: could not find "Core install ships" prose sentence (pattern not found)')
else:
    sk, cm, ag, ru, total = (int(g) for g in m.groups())
    expect = (SKILLS_CORE, COMMANDS_SHIPPED, AGENTS_CORE, RULES)
    if (sk, cm, ag, ru) != expect:
        fail_(f'{README}: "Core install ships" prose claims {(sk, cm, ag, ru)}, truth is {expect}')
    else:
        pass_(f'{README}: "Core install ships" prose {(sk, cm, ag, ru)} matches')
    check_sum((sk, cm, ag, ru), total, '"Core install ships" prose')

# 6-10. "Installed by default" figures. These are gated against docs/delivered-counts.json,
# which scripts/build-delivery-index.py writes by running the claude-code installer into a
# throwaway HOME, not against the repository walk above: the two differ by design, and
# for months the README said the repository total was what a plain install delivers.
delivered = json.load(open('docs/delivered-counts.json'))
DS, DC, DA = delivered['skills'], delivered['commands'], delivered['agents']
AGENTS = counts['agents']['total']
print(f'=== measured default install: skills={DS} commands={DC} agents={DA} ===')

m = re.search(r'\[\^installed\]: (\d+) of the (\d+) skills install by default on Claude Code, '
              r'together with all (\d+) commands and (\d+) agents\. The other (\d+) are the opt-in '
              r'`reverse-skill` security pack \((\d+),[^)]*\) and (\d+) Cursor-only skills', text)
if not m:
    fail_(f'{README}: could not find the [^installed] footnote (pattern not found)')
else:
    ds, total, dc, da, other, rev, cur = (int(g) for g in m.groups())
    if (ds, total, dc, da) != (DS, SKILLS, DC, DA):
        fail_(f'{README}: footnote claims {(ds, total, dc, da)}, truth is {(DS, SKILLS, DC, DA)}')
    else:
        pass_(f'{README}: footnote {(ds, total, dc, da)} matches the measured install')
    check_sum((ds, other), total, 'footnote installed + not-installed')
    check_sum((rev, cur), other, 'footnote not-installed')
check(r'A default Claude Code install delivers \*\*(\d+) skills, (\d+) commands and (\d+) agents\*\*',
      'asset library opener', (DS, DC, DA))
check(r'<small>(\d+) Core \+ (\d+) Bundle · (\d+) install by default</small>',
      'skills tile', (SKILLS_CORE, SKILLS_BUNDLE, DS))
check(r'<h3>(\d+)</h3><sub>Specialized Agents</sub><br><small>(\d+) Core \+ (\d+) Bundle</small>',
      'agents tile', (AGENTS, AGENTS_CORE, AGENTS - AGENTS_CORE))
check(r'A plain <code>bash install\.sh</code> delivers (\d+) skills, (\d+) commands and (\d+) agents on Claude Code',
      'spec note', (DS, DC, DA))
check(r'; (\d+) install by default on Claude Code</td>', 'spec table skills row', (DS,))
# Every agent in the repository installs, so the published agent total must be the measured one.
if AGENTS != DA:
    fail_(f'docs/asset-counts.json agents.total={AGENTS} but a default install delivers {DA}')
else:
    pass_(f'agents.total {AGENTS} equals the measured install')

# 11. docs/getting-started.md "Where things live". Anchored to the three bullets (#244):
# skills count, command namespaces and the systems list. Truth is the tree itself.
import glob
import os
import subprocess

GS = 'docs/getting-started.md'
gs = open(GS).read()
tree_skills = len(glob.glob('skills/*/SKILL.md'))
tree_ns = sorted(os.path.basename(d.rstrip('/')) for d in glob.glob('commands/*/'))
tree_sys = sorted(os.path.basename(d.rstrip('/')) for d in glob.glob('systems/*/'))
default_n = len(subprocess.check_output(['bash', 'scripts/installable-bundles.sh', '--one-per-line']).split())

m = re.search(r'\(\.\./skills/\) \((\d+) core skills', gs)
if not m or int(m.group(1)) != tree_skills or tree_skills != SKILLS_CORE:
    fail_(f'{GS}: skills count claims {m and m.group(1)}, tree has {tree_skills} SKILL.md (asset-counts core={SKILLS_CORE})')
else:
    pass_(f'{GS}: skills count {tree_skills} matches')

m = re.search(r'\(\.\./commands/\) \(([^)]*)\)', gs)
claimed = sorted(re.findall(r'`([a-z]+)/`', m.group(1))) if m else []
if claimed != tree_ns:
    fail_(f'{GS}: command namespaces claim {claimed}, tree has {tree_ns}')
else:
    pass_(f'{GS}: command namespaces {tree_ns} match')

m = re.search(r'\(\.\./systems/\) \(([^;)]*); (\d+) install by default', gs)
claimed = sorted(x.strip() for x in m.group(1).split(',')) if m else []
if claimed != tree_sys or int(m.group(2)) != default_n:
    fail_(f'{GS}: systems claim {claimed} / {m and m.group(2)} default, tree has {tree_sys} / {default_n} default')
else:
    pass_(f'{GS}: systems {tree_sys}, {default_n} default match')

# 12. docs/getting-started.md orchestration section (#243): gsd is a default bundle, so the
# doc must not tell users to "add" it with --systems, and its default-bundle count must
# match scripts/installable-bundles.sh.
GS = 'docs/getting-started.md'
gs = open(GS).read()
default_n = len(subprocess.check_output(['bash', 'scripts/installable-bundles.sh', '--one-per-line']).split())
if 'Add an orchestration system' in gs or re.search(r'Adds \d+ skills for project orchestration', gs):
    fail_(f'{GS}: still tells users to add GSD with --systems, but gsd is a default bundle')
else:
    pass_(f'{GS}: no stale "add an orchestration system" step')
m = re.search(r'installs all (\d+) default bundles', gs)
if not m or int(m.group(1)) != default_n or '`--systems <list>` replaces the default bundle set' not in gs:
    fail_(f'{GS}: default bundle claim is {m and m.group(1)}, allow-list has {default_n}, or the --systems "replaces" note is missing')
else:
    pass_(f'{GS}: {default_n} default bundles and the --systems "replaces" note match')

print()
if fail == 0:
    print('  all README skills/commands prose claims agree with docs/asset-counts.json '
          'and docs/delivered-counts.json')
    sys.exit(0)
sys.exit(1)
