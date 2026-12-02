#!/usr/bin/env python3
"""Verify scripts/sync-counts.py rewrites every published skill-count claim.

Copies the tracked tree to a temp dir, plants stale skill counts in every
target place (both with original JSON truth and with incremented skill counts),
verifies tests/check-asset-counts.sh fails before syncing, runs sync-counts.py,
and asserts idempotence, --check == 0, and check-asset-counts.sh == 0.

Run from repo root:
  python3 tests/check-sync-counts-skills.py
"""
import importlib.util
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SKILL_KEYS = {
    'skills',
    'skills_core',
    'skills_bundle',
    'delivered_skills',
    'skills_not_installed',
    'core_active_assets',
}


def load_sync_places():
    spec = importlib.util.spec_from_file_location(
        'sync_counts', os.path.join(ROOT, 'scripts', 'sync-counts.py')
    )
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return [entry for entry in mod.PLACES if any(k in SKILL_KEYS for k in entry[2])]


def run(cwd, cmd):
    p = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True)
    return p.returncode, p.stdout + p.stderr


def copy_repo(dst):
    tracked = subprocess.run(
        ['git', 'ls-files', '-z'], cwd=ROOT, capture_output=True, text=True, check=True
    ).stdout.split('\0')
    for rel in filter(None, tracked):
        src = os.path.join(ROOT, rel)
        if os.path.isfile(src) and not os.path.islink(src):
            out = os.path.join(dst, rel)
            os.makedirs(os.path.dirname(out), exist_ok=True)
            shutil.copyfile(src, out)


def plant_stale(tmp, skill_places):
    texts = {}
    planted_groups = 0
    for rel, pattern, keys in skill_places:
        path = os.path.join(tmp, rel)
        if rel not in texts:
            with open(path, encoding='utf-8') as fh:
                texts[rel] = fh.read()
        text = texts[rel]
        matches = list(re.finditer(pattern, text))
        assert matches, f'{rel}: pattern not found: {pattern}'
        for m in reversed(matches):
            for idx in range(len(keys), 0, -1):
                if keys[idx - 1] not in SKILL_KEYS:
                    continue
                val = int(m.group(idx))
                stale_val = val + 7
                text = text[:m.start(idx)] + str(stale_val) + text[m.end(idx):]
                planted_groups += 1
        texts[rel] = text
    for rel, text in texts.items():
        with open(os.path.join(tmp, rel), 'w', encoding='utf-8') as fh:
            fh.write(text)
    return planted_groups


def main():
    failures = 0

    def expect(ok, what, detail=''):
        nonlocal failures
        print(f'  {"PASS" if ok else "FAIL"}: {what}')
        if not ok:
            failures += 1
            if detail:
                print('    ' + detail.strip().replace('\n', '\n    '))

    skill_places = load_sync_places()
    target_files = sorted({rel for rel, _, _ in skill_places})
    expect(len(skill_places) >= 15, f'loaded {len(skill_places)} skill places across {len(target_files)} files')

    with tempfile.TemporaryDirectory(prefix='sync-counts-skills-') as tmp:
        copy_repo(tmp)

        orig = {}
        for rel in target_files:
            with open(os.path.join(tmp, rel), encoding='utf-8') as fh:
                orig[rel] = fh.read()

        # Baseline in temp repo: 0 rewrites, --check == 0
        code, out = run(tmp, [sys.executable, 'scripts/sync-counts.py'])
        expect(
            code == 0 and 'sync-counts: 0 count(s) rewritten in 0 file(s)' in out,
            'baseline sync-counts.py rewrites 0 counts',
            out,
        )

        # Phase A: plant stale counts in every skill place
        planted_n = plant_stale(tmp, skill_places)
        expect(planted_n > 0, f'planted {planted_n} stale skill numbers across {len(target_files)} files')

        code, out = run(tmp, [sys.executable, 'scripts/sync-counts.py', '--check'])
        expect(code == 1, 'sync-counts.py --check fails when skill counts are stale', out)

        code, out = run(tmp, ['bash', 'tests/check-asset-counts.sh'])
        expect(code == 1, 'tests/check-asset-counts.sh fails when skill counts are stale', out)

        code, out = run(tmp, [sys.executable, 'scripts/sync-counts.py'])
        expect(
            code == 0 and f'sync-counts: {planted_n} count(s) rewritten in {len(target_files)} file(s)' in out,
            f'sync-counts.py rewrites all {planted_n} planted counts in {len(target_files)} files',
            out,
        )

        restored_all = all(
            open(os.path.join(tmp, rel), encoding='utf-8').read() == orig[rel]
            for rel in target_files
        )
        expect(restored_all, 'all target files match original truth byte-for-byte after sync')

        code, out = run(tmp, [sys.executable, 'scripts/sync-counts.py'])
        expect(
            code == 0 and 'sync-counts: 0 count(s) rewritten in 0 file(s)' in out,
            'second sync-counts.py run is idempotent (0 rewrites)',
            out,
        )

        code, out = run(tmp, [sys.executable, 'scripts/sync-counts.py', '--check'])
        expect(code == 0, 'sync-counts.py --check passes after sync', out)

        code, out = run(tmp, ['bash', 'tests/check-asset-counts.sh'])
        expect(code == 0, 'tests/check-asset-counts.sh passes after sync', out)

        # Phase B: increment skill counts in asset-counts.json, delivered-counts.json, and skills/
        dummy_dir = os.path.join(tmp, 'skills', '_test_dummy_skill')
        os.makedirs(dummy_dir, exist_ok=True)
        with open(os.path.join(dummy_dir, 'SKILL.md'), 'w', encoding='utf-8') as fh:
            fh.write('---\nname: _test_dummy_skill\ndescription: test\n---\n')

        asset_path = os.path.join(tmp, 'docs', 'asset-counts.json')
        with open(asset_path, encoding='utf-8') as fh:
            asset = json.load(fh)
        asset['skills']['total'] += 1
        asset['skills']['core'] += 1
        with open(asset_path, 'w', encoding='utf-8') as fh:
            json.dump(asset, fh, indent=2)

        deliv_path = os.path.join(tmp, 'docs', 'delivered-counts.json')
        with open(deliv_path, encoding='utf-8') as fh:
            deliv = json.load(fh)
        deliv['skills'] += 1
        with open(deliv_path, 'w', encoding='utf-8') as fh:
            json.dump(deliv, fh, indent=2)

        code, out = run(tmp, ['bash', 'tests/check-asset-counts.sh'])
        expect(code == 1, 'tests/check-asset-counts.sh fails when JSON skill counts increment', out)

        code, out = run(tmp, [sys.executable, 'scripts/sync-counts.py'])
        expect(code == 0, 'sync-counts.py propagates incremented skill counts', out)

        code, out = run(tmp, [sys.executable, 'scripts/sync-counts.py'])
        expect(
            code == 0 and 'sync-counts: 0 count(s) rewritten in 0 file(s)' in out,
            'sync-counts.py is idempotent after incremented counts',
            out,
        )

        code, out = run(tmp, [sys.executable, 'scripts/sync-counts.py', '--check'])
        expect(code == 0, 'sync-counts.py --check passes after incremented counts', out)

        code, out = run(tmp, ['bash', 'tests/check-asset-counts.sh'])
        expect(code == 0, 'tests/check-asset-counts.sh passes after incremented counts', out)

    print('check-sync-counts-skills:', 'all passed' if not failures else f'{failures} failed')
    return 1 if failures else 0


if __name__ == '__main__':
    sys.exit(main())
