#!/usr/bin/env python3
"""Rewrite the published persona, department, and skill counts from one source of truth.

Default: the live public text (README.md, package.json, .claude-plugin.json,
agents/README.md, docs/, adapters/pi-desktop/install.sh, HOW-IT-WORKS.html, and
.arch/ANALYSIS.md) takes its numbers from docs/asset-counts.json and
docs/delivered-counts.json, so a persona or skill change moves every count in
the same commit.

--site: only the website files (index.html, coco/index.html,
assets/js/product-motifs-a.js, data/products.json, data/product-pages-public.json), from docs/released-counts.json. The site shows
the last release, so run this in a release change only.

--check: change nothing; print each count that is out of date and exit 1.

Only anchored sentence patterns are rewritten: the claims that
tests/check-persona-counts.py and tests/check-site-counts.py read, plus the
same kind of sentence-anchored claim in docs/prd.md, docs/rules.md and
docs/tasks.md. No other file and no other number is touched (run records, the
SBOM, the painted-in numbers in images and video, the site scripts).

Run from repo root: python3 scripts/sync-counts.py [--check] [--site]
"""
import json
import re
import sys

DEPT_ROWS = {  # README department table row label -> by_department key
    'Engineering': 'engineering', 'AI': 'ai', 'Product & Design': 'product-design',
    'Finance': 'finance', 'Trading': 'trading', 'Legal & IP': 'legal-ip',
    'Risk & Compliance (GRC)': 'risk-compliance', 'Strategy': 'strategy',
    'Data & Analytics': 'data-analytics', 'Climate & Energy': 'climate-energy',
    'Education & EdTech': 'education-edtech',
    'Healthcare & Life Sciences': 'healthcare-life-sciences', 'Sales / GTM / Marketing': 'gtm',
}
SITE_DEPTS = {  # coco/index.html hero diagram label -> by_department key
    'Engineering': 'engineering', 'AI': 'ai', 'Product & design': 'product-design',
    'Finance': 'finance', 'Trading': 'trading', 'Legal & IP': 'legal-ip',
    'Risk & compliance': 'risk-compliance', 'Strategy': 'strategy',
    'Data & analytics': 'data-analytics', 'Climate & energy': 'climate-energy',
    'Education & edtech': 'education-edtech',
    'Healthcare & life sciences': 'healthcare-life-sciences', 'Sales & GTM': 'gtm',
}

P, D, PUB = 'personas', 'departments', 'data/product-pages-public.json'

# (file, pattern, one key per capture group)
PLACES = [
    ('README.md', r'alt="Coco Super Intelligence: (\d+) PERSONAS \| (\d+) SKILLS \| (\d+) COMMANDS', (P, 'skills', 'commands')),
    ('README.md', r'### Agent skills, slash commands, and an advisory board of (\d+) expert personas', (P,)),
    ('README.md', r'(\d+) personas across (\d+) departments, \*\*(\d+) skills\*\*\[\^installed\]', (P, D, 'skills')),
    ('README.md', r'badge/personas-(\d+)-', (P,)),
    ('README.md', r'shields\.io/badge/skills-(\d+)-', ('skills',)),
    ('README.md', r'cross-team board of (\d+) personas, each modeled on the public writing', (P,)),
    ('README.md', r'`/SI-Decide` seats 16-32 of (\d+) personas across (\d+) departments\.', (P, D)),
    ('README.md', r'The orchestrator scores (\d+) personas across (\d+) departments on domain fit', (P, D)),
    ('README.md', r'a default Claude Code install delivers (\d+) of the (\d+) skills', ('delivered_skills', 'skills')),
    ('README.md', r'\*\*(\d+) expert personas\*\*, organized across (\d+) specialized departments:', (P, D)),
    ('README.md', r'The (\d+)-persona roster was compiled', (P,)),
    ('README.md', r'The \*\*(\d+)-persona advisory board\*\*', (P,)),
    ('README.md', r'Co[Cc]o ships \*\*(\d+) skills\*\* \((\d+) core \+ (\d+) across bundles\)', ('skills', 'skills_core', 'skills_bundle')),
    ('README.md', r'Full catalog — every one of the (\d+) skills', ('skills',)),
    ('README.md', r'A default Claude Code install delivers \*\*(\d+) skills, \d+ commands and \d+ agents\*\*[^.]*\. The repository holds (\d+) skills;', ('delivered_skills', 'skills')),
    ('README.md', r'<h3>(\d+)</h3><sub>Skills</sub><br><small>(\d+) Core \+ (\d+) Bundle · (\d+) install by default</small>', ('skills', 'skills_core', 'skills_bundle', 'delivered_skills')),
    ('README.md', r'<h3>(\d+)</h3><sub>Expert Personas</sub>', (P,)),
    ('README.md', r'<sub><strong>Core install:</strong> (\d+) active assets \((\d+) Skills, \d+ Commands, \d+ Agents, \d+ Rules\)</sub>', ('core_active_assets', 'skills_core')),
    ('README.md', r'<tr><td><strong>Total Skills</strong></td><td>(\d+) in the repository \((\d+) Core \+ (\d+) Bundle\); (\d+) install by default on Claude Code</td></tr>', ('skills', 'skills_core', 'skills_bundle', 'delivered_skills')),
    ('README.md', r'<strong>Expert Personas</strong></td><td>(\d+) across (\d+) departments', (P, D)),
    ('README.md', r'Core install ships (\d+) skills \+ \d+ commands \+ \d+ agents \+ \d+ rules \((\d+) active assets\)', ('skills_core', 'core_active_assets')),
    ('README.md', r'A plain <code>bash install\.sh</code> delivers (\d+) skills,', ('delivered_skills',)),
    ('README.md', r'\[\^installed\]: (\d+) of the (\d+) skills install by default on Claude Code, together with all \d+ commands and \d+ agents\. The other (\d+) are the opt-in', ('delivered_skills', 'skills', 'skills_not_installed')),
    ('README.md', r'Skills &amp; commands<br/>\((\d+) skills, (\d+) shipped \+<br/>(\d+) /SI-\* commands\)', ('skills', 'commands_shipped', 'commands_generated')),
] + [
    ('README.md', r'\| \*\*' + re.escape(label) + r'\*\* \| (\d+) \|', ('dept:' + key,))
    for label, key in DEPT_ROWS.items()
] + [
    ('package.json', r'advisory board of (\d+) world-class minds', (P,)),
    ('package.json', r'(\d+) skills \((\d+) installed by default\)', ('skills', 'delivered_skills')),
    ('.claude-plugin.json', r'A default install delivers (\d+) of its (\d+) skills,', ('delivered_skills', 'skills')),
    ('agents/README.md', r'the \*\*(\d+) Super Intelligence personas\*\*', (P,)),
    ('docs/install.md', r'`superintelligence` \| (\d+)-persona expert board', (P,)),
    ('docs/getting-started.md', r'On Claude Code your AI now has (\d+) skills,', ('delivered_skills',)),
    ('docs/getting-started.md', r'\(\.\./skills/\) \((\d+) core skills,', ('skills_core',)),
    ('docs/distribution/claude-code-marketplace.md', r'Install (\d+) skills, \d+ commands, \d+ specialized agents', ('delivered_skills',)),
    ('docs/INDEX.md', r'(\d+)-persona expert board \(', (P,)),
    ('docs/INDEX.md', r'— (\d+) core skills \((\d+) including bundles; (\d+) install by default', ('skills_core', 'skills', 'delivered_skills')),
    ('docs/INDEX.md', r'— (\d+) core subagent definitions \((\d+) with the GSD bundle\)', ('agents_core', 'agents')),
    ('docs/INDEX.md', r'— (\d+) shipped slash commands across \d+ namespaces \((\d+) with the (\d+) generated', ('commands_shipped', 'commands', 'commands_generated')),
    ('docs/INDEX.md', r'— (\d+) expert personas across (\d+) departments', (P, D)),
    ('docs/prd.md', r'\| Personas \| (\d+) \| Across (\d+) Super Intelligence departments \|', (P, D)),
    ('docs/rules.md', r'15 rules, (\d+) personas across (\d+) departments', (P, D)),
    ('docs/tasks.md', r'Persona scale toward 1000 \| [^|\n]*the roster is at (\d+) \|', (P,)),
    ('adapters/pi-desktop/install.sh', r'framework advertises (\d+) skills and \d+ commands', ('skills',)),
    ('systems/superintelligence/HOW-IT-WORKS.html',
     r'<div class="stat"><b>(\d+)</b><span>modeled experts</span></div>', (P,)),
    ('.arch/ANALYSIS.md', r'Super Intelligence\n\((\d+) skills over (\d+) personas\)', (D, P)),
]

SITE_PLACES = [
    ('index.html', r'Coco (\d+\.\d+\.\d+) <span', ('version',)),
    ('index.html', r'Available now, v(\d+\.\d+\.\d+), on npm', ('version',)),
    ('index.html', r'data-count="(\d+)">(\d+)</span> <span class="unit">experts\.', (P, P)),
    ('index.html', r'data-count="(\d+)">(\d+)</span> <span class="unit">departments\.', (D, D)),
    ('index.html', r'<span class="nw">(\d+) skills, (\d+) commands\.</span>', ('skills', 'commands')),
    ('data/products.json', r'"Available now, v(\d+\.\d+\.\d+), on npm"', ('version',)),
    ('coco/index.html', r'(\d+) expert personas across (\d+) departments, (\d+) skills, and (\d+) commands inside Claude Code, Cursor, Codex, and (\d+) more coding tools\.', (P, D, 'skills', 'commands', 'adapters_more_3')),
    ('coco/index.html', r'"softwareVersion": "(\d+\.\d+\.\d+)"', ('version',)),
    ('coco/index.html', r'(?:Install Coco Super Intelligence \(v|Open-core, v|Available now (?:·|,) v|pinned v|releases/tag/v|Release v|GitHub release v|latest: v)(\d+\.\d+\.\d+)', ('version',)),
    ('coco/index.html', r'seats 16 to 32 of (\d+) personas across (\d+) departments;', (P, D)),
    ('coco/index.html', r'Ships (\d+) skills, (\d+) commands and (\d+) agents; a default Claude Code install delivers (\d+) of the skills\.', ('skills', 'commands', 'agents', 'delivered_skills')),
    ('coco/index.html', r'One command, (\d+) coding tools', ('adapters',)),
    ('coco/index.html', r'VS Code and (\d+) other coding tools \((\d+) (?:install )?adapters\)', ('adapters_other_4', 'adapters')),
    ('coco/index.html', r'<span class="kn-num">(\d+)</span><span class="kn-lbl">Expert personas across (\d+) departments</span>', (P, D)),
    ('coco/index.html', r'<span class="kn-num">(\d+)</span><span class="kn-lbl">Skills \((\d+) core \+ (\d+) bundle\)</span>', ('skills', 'skills_core', 'skills_bundle')),
    ('coco/index.html', r'<span class="kn-num">(\d+)</span><span class="kn-lbl">Commands across (\d+) adapters</span>', ('commands', 'adapters')),
    ('coco/index.html', r'<tr><th>Version</th><td>(\d+\.\d+\.\d+) \(\d+ GitHub releases\)</td></tr>', ('version',)),
    ('coco/index.html', r'<tr><th>Skills</th><td>(\d+) in the repository \((\d+) core \+ (\d+) bundle; (\d+) delivered by default on Claude Code\)\.', ('skills', 'skills_core', 'skills_bundle', 'delivered_skills')),
    ('coco/index.html', r'<tr><th>Commands</th><td>(\d+) customer-facing \((\d+) shipped \+ (\d+) generated at install\)\.', ('commands', 'commands_shipped', 'commands_generated')),
    ('coco/index.html', r'<tr><th>Agents</th><td>(\d+)\. (\d+) core, plus (\d+) in the GSD bundle\.', ('agents', 'agents_core', 'agents_bundle')),
    ('coco/index.html', r'<tr><th>Personas</th><td>(\d+) across (\d+) departments', (P, D)),
    ('coco/index.html', r'<tr><th>Adapters &amp; MCP</th><td>(\d+) install adapters', ('adapters',)),
    ('coco/index.html', r'registry maintenance across all (\d+) departments\.', (D,)),
] + [
    ('assets/js/product-motifs-a.js', r"\['" + re.escape(label) + r"', (\d+)\]", ('dept:' + key,))
    for label, key in SITE_DEPTS.items()
] + [
    (PUB, r'"(\d+) expert personas across (\d+) departments, (\d+) skills, and (\d+) commands inside Claude Code, Cursor, Codex, and (\d+) more coding tools\."', (P, D, 'skills', 'commands', 'adapters_more_3')),
    (PUB, r'"og_image_alt": "Coco Super Intelligence[^"]*",\s*"version": "(\d+\.\d+\.\d+)"', ('version',)),
    (PUB, r'"(\d+)",\s*"Expert personas across (\d+) departments"', (P, D)),
    (PUB, r'"(\d+)",\s*"Skills \((\d+) core \+ (\d+) bundle\)"', ('skills', 'skills_core', 'skills_bundle')),
    (PUB, r'"(\d+)",\s*"Commands across (\d+) adapters"', ('commands', 'adapters')),
    (PUB, r'Open-core, v(\d+\.\d+\.\d+)\.', ('version',)),
    (PUB, r'seats 16 to 32 of (\d+) personas across (\d+) departments;', (P, D)),
    (PUB, r'Ships (\d+) skills, (\d+) commands and (\d+) agents; a default Claude Code install delivers (\d+) of the skills\.', ('skills', 'commands', 'agents', 'delivered_skills')),
    (PUB, r'"One command, (\d+) coding tools",\s*"One command, npx cocosuperintelligence, installs into Claude Code, Cursor, Codex, VS Code and (\d+) other coding tools \((\d+) adapters\)\."', ('adapters', 'adapters_other_4', 'adapters')),
    (PUB, r'Available now, v(\d+\.\d+\.\d+), on npm', ('version',)),
    (PUB, r'VS Code and (\d+) other coding tools \((\d+) install adapters\)', ('adapters_other_4', 'adapters')),
    (PUB, r'"(\d+\.\d+\.\d+) \(\d+ GitHub releases\)"', ('version',)),
    (PUB, r'"(\d+) in the repository \((\d+) core \+ (\d+) bundle; (\d+) delivered by default on Claude Code\)\."', ('skills', 'skills_core', 'skills_bundle', 'delivered_skills')),
    (PUB, r'"(\d+) customer-facing \((\d+) shipped \+ (\d+) generated at install\)\."', ('commands', 'commands_shipped', 'commands_generated')),
    (PUB, r'"(\d+)\. (\d+) core, plus (\d+) in the GSD bundle\."', ('agents', 'agents_core', 'agents_bundle')),
    (PUB, r'"(\d+) across (\d+) departments, modeled on public writing', (P, D)),
    (PUB, r'"(\d+) install adapters plus a local stdio MCP server', ('adapters',)),
    (PUB, r'tagged releases shipped \(latest: v(\d+\.\d+\.\d+)\)', ('version',)),
    (PUB, r'registry maintenance across all (\d+) departments\.', (D,)),
    (PUB, r'"(?:GitHub r|R)elease v(\d+\.\d+\.\d+)",\s*"https://github\.com/coco-research/coco/releases/tag/v(\d+\.\d+\.\d+)"', ('version', 'version')),
    (PUB, r'pinned v(\d+\.\d+\.\d+) release tag into \./coco', ('version',)),
    (PUB, r'Install Coco Super Intelligence \(v(\d+\.\d+\.\d+)\)', ('version',)),
]

VALUE_GETTERS = {
    P: lambda c: c['personas']['total'], D: lambda c: c['departments']['total'],
    'skills': lambda c: c['skills']['total'], 'skills_core': lambda c: c['skills']['core'],
    'skills_bundle': lambda c: c['skills']['bundle'], 'delivered_skills': lambda c: c['delivered']['skills'],
    'skills_not_installed': lambda c: c['skills']['total'] - c['delivered']['skills'],
    'core_active_assets': lambda c: c['skills']['core'] + c['commands']['shipped'] + c['agents']['core'] + c['rules'],
    'commands': lambda c: c['commands']['customer_facing'], 'commands_shipped': lambda c: c['commands']['shipped'],
    'commands_generated': lambda c: c['commands']['generated_si'], 'agents': lambda c: c['agents']['total'],
    'agents_core': lambda c: c['agents']['core'], 'agents_bundle': lambda c: c['agents']['total'] - c['agents']['core'],
    'adapters': lambda c: c['adapters']['total'], 'adapters_more_3': lambda c: c['adapters']['total'] - 3,
    'adapters_other_4': lambda c: c['adapters']['total'] - 4, 'version': lambda c: c['version'],
}


def value(counts, key):
    if key.startswith('dept:'):
        return counts['personas']['by_department'][key[5:]]
    return VALUE_GETTERS[key](counts)


def label(key):
    return key[5:] + ' personas' if key.startswith('dept:') else key


def main(argv):
    check, site = '--check' in argv, '--site' in argv
    unknown = [a for a in argv if a not in ('--check', '--site')]
    if unknown:
        print(f'sync-counts: unknown argument {unknown[0]}; usage: sync-counts.py [--check] [--site]',
              file=sys.stderr)
        return 2
    source = 'docs/released-counts.json' if site else 'docs/asset-counts.json'
    run = 'python3 scripts/sync-counts.py' + (' --site' if site else '')
    counts = json.load(open(source))
    if not site and 'delivered' not in counts:
        counts['delivered'] = json.load(open('docs/delivered-counts.json'))
    places = SITE_PLACES if site else PLACES

    stale, missing, changed = [], [], set()
    texts = {}
    for path, pattern, keys in places:
        if path not in texts:
            with open(path, encoding='utf-8') as fh:
                texts[path] = fh.read()
        text = texts[path]
        matches = list(re.finditer(pattern, text))
        if not matches:
            missing.append(f'{path}: could not find the claim /{pattern}/ (pattern not found)')
            continue
        # Rewrite back to front so earlier offsets stay valid.
        for m in reversed(matches):
            for g in range(len(keys), 0, -1):
                want = value(counts, keys[g - 1])
                got = m.group(g) if isinstance(want, str) else int(m.group(g))
                if got == want:
                    continue
                line = text.count('\n', 0, m.start(g)) + 1
                stale.append((path, line, f'{path}:{line}: {label(keys[g - 1])} says {got}, '
                              f'{source} says {want}. Run: {run}'))
                text = text[:m.start(g)] + str(want) + text[m.end(g):]
                changed.add(path)
        texts[path] = text

    for msg in missing:
        print(msg, file=sys.stderr)
    if check:
        for _, _, msg in sorted(stale):
            print(msg)
        files = len({path for path, _, _ in stale})
        if files:
            print(f'check-count-sync: {files} file{"s" if files != 1 else ""} out of date')
        elif not missing:
            print(f'check-count-sync: all {len(places)} places match {source}')
        return 1 if stale or missing else 0

    for path in sorted(changed):
        with open(path, 'w', encoding='utf-8') as fh:
            fh.write(texts[path])
    print(f'sync-counts: {len(stale)} count(s) rewritten in {len(changed)} file(s) from {source}')
    return 1 if missing else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
