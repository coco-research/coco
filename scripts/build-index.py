#!/usr/bin/env python3
"""Auto-generate INDEX.md files from frontmatter.

Generates:
  skills/INDEX.md                    — full skill catalog (core, grouped by domain,
                                       then one section per bundle)
  commands/INDEX.md                  — full command catalog (shipped + generated /SI-*)
  agents/INDEX.md                    — agent catalog
  systems/INDEX.md                   — system bundle catalog
  docs/personas/INDEX.md             — Super Intelligence persona departments index
  docs/by-domain/<domain>.md         — domain-filtered skill listings

Run from repo root:
  python3 scripts/build-index.py

Counting rule: the only trustworthy oracle for "how many skills exist" is a walk of
the whole tree. Narrow globs have twice produced undercounts here, because skills live
in four structurally different places:

  skills/<name>/SKILL.md                     core
  systems/<bundle>/skills/<name>/SKILL.md    conventional bundle
  systems/<bundle>/<name>/SKILL.md           superintelligence (no skills/ subdir)
  adapters/<adapter>/skills/<name>/SKILL.md  adapter-specific

If you add a fifth shape, add it to SKILL_SOURCES below, and check the printed total
against `find . -name 'SKILL.md' -not -path './.git/*' | wc -l`.
"""

import json
import os
import subprocess
import sys
import pathlib
import yaml
from collections import defaultdict

ROOT = pathlib.Path(__file__).parent.parent.resolve()


def _tracked_paths():
    """POSIX paths of every git-tracked file, or None when this is not a checkout.

    Discovery walks the filesystem, which makes the generated indexes a function of
    whatever happens to be in the working tree. An untracked leftover directory — a
    stale `systems/<name>/` from an experiment, say — was then indexed as if it
    shipped, and the next person to run the "Verify INDEX is up to date" gate saw
    drift they had not caused and could not explain. Reading git's index instead
    makes the output a function of the commit.

    Returns None outside a git checkout (a tarball or npm install), where the
    filesystem walk is the only thing available.
    """
    try:
        proc = subprocess.run(['git', '-C', str(ROOT), 'ls-files', '-z'],
                              capture_output=True, check=True)
    except (OSError, subprocess.CalledProcessError):
        print('WARNING: not a git checkout — falling back to a filesystem walk, so '
              'untracked directories will be indexed.', file=sys.stderr)
        return None
    return {p for p in proc.stdout.decode('utf-8', 'replace').split('\0') if p}


TRACKED = _tracked_paths()
TRACKED_DIRS = set()
if TRACKED is not None:
    for _p in TRACKED:
        _parts = _p.split('/')
        for _i in range(1, len(_parts)):
            TRACKED_DIRS.add('/'.join(_parts[:_i]))


def _rel(path):
    return path.relative_to(ROOT).as_posix()


def _shipped(path):
    """True when a file should count towards an index.

    Outside git this is every file, which is the old behaviour.
    """
    return TRACKED is None or _rel(path) in TRACKED


def _shipped_dir(path):
    """True when a directory holds at least one tracked file."""
    return TRACKED is None or _rel(path) in TRACKED_DIRS

# (glob, index of the parent directory that names the bundle, or None for core skills)
# Depths differ per shape, so the bundle index is declared alongside its glob rather
# than assumed. Assuming one depth for all shapes is what produced a bundle literally
# named "systems".
SKILL_SOURCES = [
    ('skills/*/SKILL.md', None),
    ('systems/*/skills/*/SKILL.md', 2),
    ('systems/*/*/SKILL.md', 1),
    ('adapters/*/skills/*/SKILL.md', 2),
]


# Display names for the six declared domains. `str.title()` renders "pm" as "Pm",
# which is wrong for an initialism and is user-facing in every generated index.
DOMAIN_LABELS = {
    'foundational': 'Foundational',
    'pm': 'PM',
    'engineering': 'Engineering',
    'design': 'Design',
    'ops': 'Ops',
    'meta': 'Meta',
}


def domain_label(slug):
    return DOMAIN_LABELS.get(slug, slug.replace('-', ' ').title())


def parse_frontmatter(path, strict=True):
    """Return the frontmatter mapping, or None when there is no frontmatter block.

    A YAML syntax error is reported rather than swallowed. Returning None on a parse
    error is indistinguishable from "this file has no frontmatter", which silently
    produced blank description rows in the generated catalogs.
    """
    text = path.read_text()
    if not text.startswith('---'):
        return None
    parts = text.split('---', 2)
    if len(parts) < 3:
        return None
    try:
        return yaml.safe_load(parts[1]) or {}
    except yaml.YAMLError as exc:
        rel = path.relative_to(ROOT)
        msg = str(exc).replace('\n', ' ')
        if strict:
            print(f'ERROR: {rel}: malformed YAML frontmatter: {msg}', file=sys.stderr)
            raise SystemExit(1)
        print(f'WARNING: {rel}: malformed YAML frontmatter: {msg}', file=sys.stderr)
        return None


def link_from(index_dir, target_path):
    """Relative link from a generated index to a repo-relative target path."""
    return os.path.relpath(target_path, index_dir)


def collect_skills():
    skills = []
    seen = set()
    for glob, bundle_at in SKILL_SOURCES:
        for p in sorted(ROOT.glob(glob)):
            if not _shipped(p):
                continue
            if p in seen:
                continue
            seen.add(p)
            fm = parse_frontmatter(p) or {}
            directory = p.parent.name
            entry = {
                # `name` is display text only, never a path. 26 skills have a
                # frontmatter name that differs from their directory and 3 have none,
                # which is what produced dead links when name was used as the href.
                'name': fm.get('name') or directory,
                'dir': directory,
                'desc': (fm.get('description') or '').strip().strip('"').strip("'"),
                'domain': fm.get('domain', 'unspecified'),
                'path': p.relative_to(ROOT),
            }
            if bundle_at is not None:
                entry['bundle'] = p.parents[bundle_at].name
            skills.append(entry)
    return skills


def collect_commands():
    commands = []
    for p in sorted(ROOT.glob('commands/*/*.md')):
        if not _shipped(p):
            continue
        fm = parse_frontmatter(p) or {}
        ns = p.parent.name
        cname = p.stem
        slash = f'/{ns}' if cname == '_index' else f'/{ns}:{cname}'
        desc = (fm.get('description') or '').strip().strip('"').strip("'") if fm else ''
        commands.append({'slash': slash, 'namespace': ns, 'name': cname,
                         'desc': desc, 'path': p.relative_to(ROOT)})
    return commands


def collect_personas():
    """Persona counts by department, keyed by department directory name.

    A department is any `systems/superintelligence/<dept>/personas/` directory; a
    persona is a `*.md` file directly inside it. Held personas (`status: held`
    in YAML frontmatter) are excluded from public counts so unregistered drafts
    or takedowns do not inflate published totals.
    """
    by_department = {}
    base = ROOT / 'systems' / 'superintelligence'
    if base.is_dir():
        for personas_dir in sorted(base.glob('*/personas')):
            dept = personas_dir.parent.name
            count = 0
            for p in personas_dir.glob('*.md'):
                if not _shipped(p):
                    continue
                fm = parse_frontmatter(p)
                if str((fm or {}).get('status', '')).strip() == 'held':
                    continue
                count += 1
            by_department[dept] = count
    return by_department


def collect_adapters():
    """Sorted adapter directory names under adapters/ — the SSoT for `ls adapters/`.

    Mirrors _shipped_dir: an adapter must hold at least one tracked file to count,
    so a leftover empty directory from a removed adapter is not counted.
    """
    base = ROOT / 'adapters'
    if not base.is_dir():
        return []
    return sorted(p.name for p in base.iterdir() if p.is_dir() and _shipped_dir(p))


def _first_prose_line(path):
    """One-line description for an index row.

    Prefer the documented `description:`, then fall back to the first real prose
    line. The fallback must skip the frontmatter block, not just the `---` fences:
    the previous version skipped only `---` and `#`, so any file with frontmatter
    returned its first key line and nine of the ten agent rows rendered as
    `name: code-reviewer` instead of a description.
    """
    fm = parse_frontmatter(path, strict=False)
    if isinstance(fm, dict):
        desc = fm.get('description')
        if isinstance(desc, str) and desc.strip():
            return ' '.join(desc.split())[:200]

    text = path.read_text()
    if text.startswith('---'):
        parts = text.split('---', 2)
        if len(parts) >= 3:
            text = parts[2]
    for line in text.split('\n'):
        line = line.strip()
        if line and not line.startswith(('#', '>', '|', '---')):
            return line[:200]
    return ''


def collect_agents():
    agents = []
    for p in sorted(ROOT.glob('agents/*.md')):
        if not _shipped(p):
            continue
        # PROMPT-DEFENSE.md is the preamble every agent includes, not a subagent:
        # counting it made the published total 35 where Claude Code loads 34.
        if p.name in ('README.md', 'INDEX.md', 'PROMPT-DEFENSE.md', 'THIRD-PARTY.md'):
            continue
        agents.append({'name': p.stem, 'desc': _first_prose_line(p),
                       'path': p.relative_to(ROOT)})

    # systems/<bundle>/agents/<name>.md is three levels deep, so the bundle is
    # parents[1]. parents[2] here yields the literal string "systems", which produced
    # 24 links to a nonexistent systems/systems/agents/ directory.
    for p in sorted(ROOT.glob('systems/*/agents/*.md')):
        if not _shipped(p):
            continue
        if p.name in ('README.md', 'INDEX.md'):
            continue
        agents.append({'name': p.stem, 'desc': _first_prose_line(p),
                       'path': p.relative_to(ROOT), 'bundle': p.parents[1].name})
    return agents


def _skill_table(rows):
    return ['| Skill | Description |', '|-------|-------------|'] + rows


def _load_delivered_counts():
    p = ROOT / 'docs' / 'delivered-counts.json'
    if p.is_file() and _shipped(p):
        return json.loads(p.read_text(encoding='utf-8'))
    return None


def _default_bundles():
    script = ROOT / 'scripts' / 'installable-bundles.sh'
    if not (script.is_file() and _shipped(script)):
        return []
    out = subprocess.check_output(['bash', str(script), '--one-per-line'], text=True)
    return out.split()


def _si_surface():
    """Read live Super Intelligence teams, prefixes, and command verb lists from disk."""
    import importlib.util

    meta_path = ROOT / 'systems' / 'superintelligence' / 'registry.json'
    meta_teams = {}
    if meta_path.is_file() and _shipped(meta_path):
        raw = json.loads(meta_path.read_text(encoding='utf-8')).get('teams', {})
        if isinstance(raw, dict):
            meta_teams = raw

    gen_path = ROOT / 'systems' / 'superintelligence' / 'ai' / 'scripts' / 'build_commands.py'
    team_prefixes = {}
    action_verbs, identity_verbs, roster_verbs, maint_verbs = [], [], [], []
    if gen_path.is_file() and _shipped(gen_path):
        spec = importlib.util.spec_from_file_location('si_build_commands', gen_path)
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        action_verbs = [v['title'] for v in mod.ACTION_VERBS.values()]
        identity_verbs = [v['title'] for v in mod.IDENTITY_VERBS.values()]
        roster_verbs = [v['title'] for v in mod.ROSTER_VERBS.values()]
        maint_verbs = [v['title'] for v in mod.MAINTENANCE_VERBS.values()]
        for short, cfg in mod.TEAMS.items():
            tid = cfg.get('team_id')
            if tid:
                team_prefixes[tid] = short

    meta_gen = ROOT / 'systems' / 'superintelligence' / 'scripts' / 'build_meta_commands.py'
    meta_verbs = []
    if meta_gen.is_file() and _shipped(meta_gen):
        spec = importlib.util.spec_from_file_location('si_build_meta_commands', meta_gen)
        mmod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mmod)
        meta_verbs = list(mmod.VERBS.keys())

    per_team = 2 + len(action_verbs) + len(identity_verbs) + len(roster_verbs) + len(maint_verbs)
    meta_count = 2 + len(meta_verbs)
    built_teams = []
    for slug, info in sorted(meta_teams.items()):
        if not (isinstance(info, dict) and info.get('built')):
            continue
        tid = info.get('team_id', '')
        built_teams.append({
            'slug': slug,
            'name': info.get('name', slug),
            'cells': int(info.get('cells', 0)),
            'prefix': team_prefixes.get(tid, slug),
        })

    return {
        'teams': built_teams,
        'action_verbs': action_verbs,
        'identity_verbs': identity_verbs,
        'roster_verbs': roster_verbs,
        'maint_verbs': maint_verbs,
        'meta_verbs': meta_verbs,
        'per_team': per_team,
        'meta_count': meta_count,
        'generated_total': len(built_teams) * per_team + meta_count,
    }


def write_skills_index(skills):
    out = ROOT / 'skills' / 'INDEX.md'
    core = [s for s in skills if 'bundle' not in s]
    by_domain = defaultdict(list)
    for s in core:
        by_domain[s['domain']].append(s)
    by_bundle = defaultdict(list)
    for s in skills:
        if 'bundle' in s:
            by_bundle[s['bundle']].append(s)

    delivered = _load_delivered_counts()
    deliv_note = ''
    if delivered and 'skills' in delivered:
        deliv_note = (
            f' A default Claude Code install delivers **{delivered["skills"]}** of these skills '
            f'(see [`docs/delivered-counts.json`](../docs/delivered-counts.json) and '
            f'[`adapters/INDEX.md`](../adapters/INDEX.md)).'
        )

    lines = ['# Skills Index', '',
             'Auto-generated. Run `python3 scripts/build-index.py` to refresh.', '',
             f'**Total: {len(skills)} skills** — {len(core)} core, '
             f'{len(skills) - len(core)} across {len(by_bundle)} bundles.{deliv_note}', '',
             'Related indexes: [Commands](../commands/INDEX.md) · '
             '[Personas](../docs/personas/INDEX.md) · '
             '[Systems](../systems/INDEX.md) · '
             '[Agents](../agents/INDEX.md)', '']

    def rows(items):
        built = []
        for s in sorted(items, key=lambda x: x['dir']):
            href = link_from('skills', s['path'])
            desc = s['desc'].replace('\n', ' ').replace('|', '\\|')[:160]
            built.append(f'| [{s["name"]}]({href}) | {desc} |')
        return built

    for domain in sorted(by_domain):
        lines += [f'## {domain_label(domain)} ({len(by_domain[domain])})', '']
        lines += _skill_table(rows(by_domain[domain])) + ['']

    for bundle in sorted(by_bundle):
        lines += [f'## Bundle: {bundle} ({len(by_bundle[bundle])} skills)', '']
        lines += _skill_table(rows(by_bundle[bundle])) + ['']

    out.write_text('\n'.join(lines))
    print(f'Wrote {out.relative_to(ROOT)}')


def write_commands_index(commands, si=None):
    out = ROOT / 'commands' / 'INDEX.md'
    si = si or _si_surface()
    by_ns = defaultdict(list)
    for c in commands:
        by_ns[c['namespace']].append(c)

    generated = si['generated_total']
    total_public = len(commands) + generated
    nav_parts = [f'[`/{ns}` ({len(by_ns[ns])})](#{ns})' for ns in sorted(by_ns)]
    nav_parts.append(f'[`/SI-*` ({generated})](#generated-si-commands)')

    lines = ['# Commands Index', '',
             'Auto-generated. Run `python3 scripts/build-index.py` to refresh.', '',
             f'**Total: {total_public} customer-facing commands** — '
             f'**{len(commands)} shipped** across {len(by_ns)} namespaces '
             f'+ **{generated} generated `/SI-*` commands** built locally at install time.', '',
             'Namespaces: ' + ' · '.join(nav_parts), '',
             'Related indexes: [Skills](../skills/INDEX.md) · '
             '[Personas](../docs/personas/INDEX.md) · '
             '[Systems](../systems/INDEX.md) · '
             '[Adapters](../adapters/INDEX.md)', '']

    for ns in sorted(by_ns):
        lines += [f'## {ns}', '']
        if ns == 'team':
            lines += [
                '`/team` is part of the core install and needs no flag. '
                'See [`systems/team/`](../systems/team/) for the pipeline design.',
                '',
            ]
        lines += ['| Slash | Description |', '|-------|-------------|']
        for c in sorted(by_ns[ns], key=lambda x: x['name']):
            link = f'[`{c["slash"]}`]({ns}/{c["name"]}.md)'
            desc = c['desc'].replace('\n', ' ').replace('|', '\\|')[:160]
            lines.append(f'| {link} | {desc} |')
        lines.append('')

    n_teams = len(si['teams'])
    per_team_total = n_teams * si['per_team']
    lines += [
        '## Generated SI commands',
        '',
        f'At install time, the Super Intelligence generators write **{generated} slash commands** '
        f'locally on your machine from [`systems/superintelligence/registry.json`](../systems/superintelligence/registry.json) '
        '(nothing is uploaded):',
        '',
        f'- **Cross-team meta commands ({si["meta_count"]}):** `/SI` (dispatcher), `/SI-Orchestrate`, '
        f'plus {len(si["meta_verbs"])} cross-team action verbs generated by '
        '[`build_meta_commands.py`](../systems/superintelligence/scripts/build_meta_commands.py): '
        + ', '.join(f'`/SI-{v}`' for v in si['meta_verbs']) + '.',
        f'- **Per-team commands ({per_team_total} = {n_teams} teams × {si["per_team"]}):** '
        'for each team prefix below, [`build_commands.py`](../systems/superintelligence/ai/scripts/build_commands.py) '
        f'generates the dispatcher (`/SI-<Prefix>`), `-Orchestrate`, {len(si["action_verbs"])} action verbs '
        '(' + ', '.join(f'`-{v}`' for v in si['action_verbs']) + '), '
        f'{len(si["identity_verbs"])} identity verbs '
        '(' + ', '.join(f'`-{v}`' for v in si['identity_verbs']) + '), '
        f'{len(si["roster_verbs"])} roster verb '
        '(' + ', '.join(f'`-{v}`' for v in si['roster_verbs']) + '), and '
        f'{len(si["maint_verbs"])} maintenance verbs '
        '(' + ', '.join(f'`-{v}`' for v in si['maint_verbs']) + ').',
        '- **Debate mode:** append `--debate` to run reacting rounds with named dissent.',
        '',
        '| Department | Prefix | Commands | Skill |',
        '|------------|--------|---------:|-------|',
    ]
    for t in sorted(si['teams'], key=lambda x: x['slug']):
        skill_rel = f'../systems/superintelligence/{t["slug"]}/SKILL.md'
        lines.append(
            f'| {t["name"]} | `/SI-{t["prefix"]}-*` | {si["per_team"]} | '
            f'[`{t["slug"]}`]({skill_rel}) |'
        )
    lines += ['', 'Department persona counts and disclaimer: [`docs/personas/INDEX.md`](../docs/personas/INDEX.md).', '']

    out.write_text('\n'.join(lines))
    print(f'Wrote {out.relative_to(ROOT)}')


def write_agents_index(agents):
    out = ROOT / 'agents' / 'INDEX.md'
    top = [a for a in agents if 'bundle' not in a]
    by_bundle = defaultdict(list)
    for a in agents:
        if 'bundle' in a:
            by_bundle[a['bundle']].append(a)

    lines = ['# Agents Index', '',
             'Auto-generated. Run `python3 scripts/build-index.py` to refresh.', '',
             f'**Total: {len(agents)} agents** — {len(top)} core, '
             f'{len(agents) - len(top)} across {len(by_bundle)} bundles.', '']

    def emit(heading, items):
        block = [heading, '', '| Agent | Description |', '|-------|-------------|']
        for a in sorted(items, key=lambda x: x['name']):
            href = link_from('agents', a['path'])
            desc = a['desc'].replace('|', '\\|')[:160]
            block.append(f'| [{a["name"]}]({href}) | {desc} |')
        return block + ['']

    if top:
        lines += emit(f'## Core agents ({len(top)})', top)
    for bundle in sorted(by_bundle):
        lines += emit(f'## Bundle: {bundle} ({len(by_bundle[bundle])} agents)',
                      by_bundle[bundle])

    out.write_text('\n'.join(lines))
    print(f'Wrote {out.relative_to(ROOT)}')


# Generated artifacts must not be counted. The file tally below feeds systems/INDEX.md,
# which CI checks for freshness, so counting anything a local run can create makes the
# generated file environment-dependent and turns CI red for the wrong reason. Running the
# m0 smoke test, for instance, leaves a __pycache__/*.pyc behind and shifted the m0 row
# from 9 to 10.
_ARTIFACT_DIRS = {'__pycache__', '.git', 'node_modules', '.pytest_cache', '.ruff_cache'}
_ARTIFACT_SUFFIXES = {'.pyc', '.pyo'}


def _ships(path):
    """True when a file is part of the distributable rather than a local artifact."""
    if any(part in _ARTIFACT_DIRS for part in path.parts):
        return False
    if path.suffix in _ARTIFACT_SUFFIXES:
        return False
    return path.name != '.DS_Store'


def write_systems_index(skills, agents):
    """Catalog every bundle-like container under systems/ and adapters/.

    The module docstring promised this file for a long time without it ever being
    written, which left bundles the least legible part of the repository.
    """
    out = ROOT / 'systems' / 'INDEX.md'
    defaults = set(_default_bundles())
    skills_by_bundle = defaultdict(int)
    for s in skills:
        if 'bundle' in s:
            skills_by_bundle[s['bundle']] += 1
    agents_by_bundle = defaultdict(int)
    for a in agents:
        if 'bundle' in a:
            agents_by_bundle[a['bundle']] += 1

    containers = []
    for base in ('systems', 'adapters'):
        base_dir = ROOT / base
        if not base_dir.is_dir():
            continue
        for d in sorted(p for p in base_dir.iterdir()
                          if p.is_dir() and _shipped_dir(p)):
            n_cmds = len([c for c in list(d.glob('commands/*.md'))
                          + list(d.glob('commands/*/*.md')) if _shipped(c)])
            pack_path = d / 'pack.json'
            summary = ''
            explicit_only = False
            if pack_path.is_file() and _shipped(pack_path):
                pdata = json.loads(pack_path.read_text(encoding='utf-8'))
                summary = str(pdata.get('summary') or '').replace('|', '\\|')
                explicit_only = bool(pdata.get('explicit_only'))
            if base == 'adapters':
                mode = 'adapter'
            elif d.name in defaults:
                mode = 'default'
            elif explicit_only:
                mode = f'opt-in (`--systems {d.name}`)'
            elif skills_by_bundle.get(d.name, 0) == 0 and agents_by_bundle.get(d.name, 0) == 0 and n_cmds == 0:
                mode = 'docs only'
            else:
                mode = f'opt-in (`--systems {d.name}`)'
            readme_rel = None
            if (d / 'README.md').is_file() and _shipped(d / 'README.md'):
                readme_rel = link_from('systems', (d / 'README.md').relative_to(ROOT))
            containers.append({
                'base': base,
                'name': d.name,
                'mode': mode,
                'summary': summary,
                'readme': readme_rel,
                'skills': skills_by_bundle.get(d.name, 0),
                'agents': agents_by_bundle.get(d.name, 0),
                'commands': n_cmds,
                'files': sum(1 for f in d.rglob('*')
                          if f.is_file() and _ships(f) and _shipped(f)),
            })

    default_list = ', '.join(f'`{b}`' for b in sorted(defaults))
    lines = ['# System Bundles Index', '',
             'Auto-generated. Run `python3 scripts/build-index.py` to refresh.', '',
             f'**{len(defaults)} bundles install by default** ({default_list}). '
             'Pass `--core-only` to skip all bundles, or `--systems <list>` to select an explicit subset '
             '(including opt-in bundles such as `reverse-skill`). `/team` is part of core and needs no flag. '
             'Directories under `adapters/` ship with their adapter instead and are not selectable with `--systems`.', '',
             'Related indexes: [Skills](../skills/INDEX.md) · '
             '[Commands](../commands/INDEX.md) · '
             '[Personas](../docs/personas/INDEX.md) · '
             '[Adapters](../adapters/INDEX.md)', '',
             '| Bundle | Location | Install | Skills | Agents | Commands | Files | Summary |',
             '|--------|----------|---------|-------:|-------:|---------:|------:|---------|']
    for c in containers:
        loc_text = f'`{c["base"]}/{c["name"]}/`'
        loc = f'[{loc_text}]({c["readme"]})' if c['readme'] else loc_text
        lines.append(f'| {c["name"]} | {loc} | {c["mode"]} | {c["skills"]} '
                     f'| {c["agents"]} | {c["commands"]} | {c["files"]} | {c["summary"]} |')
    lines.append('')

    # Only flag inert entries under systems/. An adapter with no bundle skills is
    # normal — adapters install the framework itself and were never --systems targets,
    # so listing them here would misrepresent them as broken.
    inert = [c['name'] for c in containers
             if c['base'] == 'systems'
             and c['skills'] == 0 and c['agents'] == 0 and c['commands'] == 0]
    if inert:
        lines += ['> **Documentation-only directories under `systems/`:** '
                  + ', '.join(f'`{n}`' for n in inert)
                  + '. These directories hold design notes and documentation only, so passing them to '
                    '`--systems` has no effect.', '']

    out.write_text('\n'.join(lines))
    print(f'Wrote {out.relative_to(ROOT)}')


def write_personas_index(personas, si=None):
    """Generate docs/personas/INDEX.md from git-tracked persona files and registry.json."""
    out = ROOT / 'docs' / 'personas' / 'INDEX.md'
    out.parent.mkdir(parents=True, exist_ok=True)
    si = si or _si_surface()

    total_personas = sum(personas.values())
    total_depts = len(personas)
    by_slug = {t['slug']: t for t in si['teams']}
    total_cells = sum(by_slug.get(slug, {}).get('cells', 0) for slug in personas)

    lines = [
        '# Personas Index',
        '',
        'Auto-generated. Run `python3 scripts/build-index.py` to refresh.',
        '',
        f'**Total: {total_personas} personas across {total_depts} departments ({total_cells} expertise cells)** '
        f'and **{si["generated_total"]} generated `/SI-*` commands**.',
        '',
        '> Personas are modeled on the public writing of named experts and are not those people\'s '
        'views or endorsement. See [`systems/superintelligence/DISCLAIMER.md`](../../systems/superintelligence/DISCLAIMER.md). '
        'To request removal or correction of a persona, see [`TAKEDOWN.md`](TAKEDOWN.md).',
        '',
        'Related indexes: [Skills](../../skills/INDEX.md) · '
        '[Commands](../../commands/INDEX.md) · '
        '[Systems](../../systems/INDEX.md) · '
        '[Super Intelligence overview](../../systems/superintelligence/README.md)',
        '',
        '## Departments',
        '',
        '| Department | Command prefix | Personas | Cells | Skill | Roster |',
        '|------------|----------------|---------:|------:|-------|--------|',
    ]

    ordered = sorted(personas.items(), key=lambda kv: (-kv[1], kv[0]))
    for slug, count in ordered:
        info = by_slug.get(slug, {})
        name = info.get('name', slug)
        prefix = f'`/SI-{info["prefix"]}-*`' if 'prefix' in info else '—'
        cells = info.get('cells', 0)
        skill_p = ROOT / 'systems' / 'superintelligence' / slug / 'SKILL.md'
        roster_p = ROOT / 'systems' / 'superintelligence' / slug / 'ROSTER.md'
        skill_cell = f'[`SKILL.md`]({link_from("docs/personas", skill_p.relative_to(ROOT))})' if skill_p.is_file() and _shipped(skill_p) else '—'
        roster_cell = f'[`ROSTER.md`]({link_from("docs/personas", roster_p.relative_to(ROOT))})' if roster_p.is_file() and _shipped(roster_p) else '—'
        lines.append(f'| {name} | {prefix} | {count} | {cells} | {skill_cell} | {roster_cell} |')

    lines += [
        '',
        '## How panels are assembled',
        '',
        '- **Stage A (team routing):** [`meta_select.py`](../../systems/superintelligence/scripts/meta_select.py) '
        'scores a prompt against team and cell descriptions in [`registry.json`](../../systems/superintelligence/registry.json) '
        'using local embeddings with automatic keyword fallback.',
        '- **Stage B (persona seating):** the orchestrator seats 16–32 personas weighted 0.40 domain fit, '
        '0.30 cell coverage, and 0.30 productive conflict.',
        '- **Debate mode (`--debate`):** runs reacting rounds along declared productive-conflict pairs and '
        'returns a decision matrix with cited stances and named dissent.',
        '',
        'Full `/SI-*` command surface: [`commands/INDEX.md`](../../commands/INDEX.md#generated-si-commands).',
        '',
    ]

    out.write_text('\n'.join(lines))
    print(f'Wrote {out.relative_to(ROOT)}')


def write_by_domain_views(skills):
    out_dir = ROOT / 'docs' / 'by-domain'
    out_dir.mkdir(parents=True, exist_ok=True)
    by_domain = defaultdict(list)
    for s in skills:
        by_domain[s['domain']].append(s)

    for domain, items in by_domain.items():
        if domain == 'unspecified' or domain.startswith('system:'):
            continue
        slug = domain.replace('/', '-')
        out = out_dir / f'{slug}.md'
        lines = [f'# {domain_label(domain)} skills', '',
                 f'Auto-generated view. Filtered to `domain: {domain}` skills.', '',
                 f'**{len(items)} skills.**', '',
                 '| Skill | Description |', '|-------|-------------|']
        for s in sorted(items, key=lambda x: x['dir']):
            href = link_from('docs/by-domain', s['path'])
            desc = s['desc'].replace('|', '\\|')[:200]
            lines.append(f'| [{s["name"]}]({href}) | {desc} |')
        out.write_text('\n'.join(lines))
        print(f'Wrote {out.relative_to(ROOT)}')



def count_generated_si_commands():
    """/SI-* commands generated at install from team registries. Not in-repo files.

    Public command total = shipped files + this number.
    Mira (2026-08-29): customer-facing commands = 280 (38 shipped + 242 generated).
    38 is a labeled SSoT field (shipped files), not the public total. Do not invent
    a third number.

    Counted from live inputs, not a hardcoded 242:
      built teams in systems/superintelligence/registry.json
      x per-team surface in ai/scripts/build_commands.py
      + meta family in scripts/build_meta_commands.py (SI.md + SI-Orchestrate + verbs)

    Ponytail: if those generators add a new verb class, this import still tracks
    because it reads ACTION/IDENTITY/ROSTER/MAINTENANCE and VERBS live.
    """
    import importlib.util

    meta_path = ROOT / 'systems' / 'superintelligence' / 'registry.json'
    n_built = 0
    if meta_path.exists():
        teams = json.loads(meta_path.read_text()).get('teams', {})
        entries = teams.values() if isinstance(teams, dict) else teams
        n_built = sum(1 for t in entries if isinstance(t, dict) and t.get('built'))

    per_team = 0
    gen_path = ROOT / 'systems' / 'superintelligence' / 'ai' / 'scripts' / 'build_commands.py'
    if gen_path.exists():
        spec = importlib.util.spec_from_file_location('si_build_commands', gen_path)
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        per_team = (
            2  # dispatcher + Orchestrate
            + len(mod.ACTION_VERBS)
            + len(mod.IDENTITY_VERBS)
            + len(mod.ROSTER_VERBS)
            + len(mod.MAINTENANCE_VERBS)
        )

    meta_family = 0
    meta_gen = ROOT / 'systems' / 'superintelligence' / 'scripts' / 'build_meta_commands.py'
    if meta_gen.exists():
        spec = importlib.util.spec_from_file_location('si_build_meta_commands', meta_gen)
        mmod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mmod)
        meta_family = 2 + len(mmod.VERBS)  # SI.md + SI-Orchestrate.md + verbs

    return n_built * per_team + meta_family


def write_asset_counts(skills, commands, agents, personas, adapters):
    """Emit docs/asset-counts.json — the single source of truth for asset counts.

    Two command layers (do not collapse them):
      commands.shipped   — in-repo command files (collect_commands)
      commands.generated_si — /SI-* generated at install
      commands.customer_facing — public total = shipped + generated
    README / package.json public claims must use commands.customer_facing, never shipped.
    """
    core_skills = [s for s in skills if 'bundle' not in s]
    bundle_skills = [s for s in skills if 'bundle' in s]
    core_agents = [a for a in agents if 'bundle' not in a]
    shipped = len(commands)
    generated = count_generated_si_commands()
    counts = {
        'schema': 1,
        'skills': {
            'total': len(skills),
            'core': len(core_skills),
            'bundle': len(bundle_skills),
        },
        'commands': {
            'shipped': shipped,
            'generated_si': generated,
            'customer_facing': shipped + generated,
            'namespaces': len({c['namespace'] for c in commands}),
        },
        'agents': {'total': len(agents), 'core': len(core_agents)},
        'rules': len(list((ROOT / 'rules' / 'cursor-mdc').glob('*.mdc'))),
        'personas': {
            'total': sum(personas.values()),
            'by_department': personas,
        },
        'departments': {'total': len(personas)},
        'adapters': {'list': adapters, 'total': len(adapters)},
    }
    out = ROOT / 'docs' / 'asset-counts.json'
    out.write_text(json.dumps(counts, indent=2) + '\n')
    print(f'Wrote {out.relative_to(ROOT)}')



def main():
    skills = collect_skills()
    commands = collect_commands()
    agents = collect_agents()
    personas = collect_personas()
    adapters = collect_adapters()
    si = _si_surface()

    write_skills_index(skills)
    write_commands_index(commands, si)
    write_agents_index(agents)
    write_systems_index(skills, agents)
    write_personas_index(personas, si)
    write_by_domain_views(skills)
    write_asset_counts(skills, commands, agents, personas, adapters)
    print(f'\nDone. Skills: {len(skills)} · Commands: {len(commands)} · '
          f'Agents: {len(agents)} · Personas: {sum(personas.values())} · '
          f'Adapters: {len(adapters)}')


if __name__ == '__main__':
    main()
