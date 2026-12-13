#!/usr/bin/env python3
"""Verify scripts/build-index.py collect_personas() skips status: held personas.

Runs in an isolated temporary directory with one active, one archetype, and one
held persona file and asserts only the two non-held personas are counted.

Run from repo root: python3 tests/check-count-skip-held.py
"""
import importlib.util
import pathlib
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
BUILD_INDEX = ROOT / 'scripts' / 'build-index.py'


def _write_persona(directory, filename, slug, status):
    content = (
        '---\n'
        f'slug: {slug}\n'
        'real_name: Sample Expert\n'
        f'status: {status}\n'
        '---\n\n'
        '# Sample Expert\n'
    )
    (directory / filename).write_text(content, encoding='utf-8')


def main():
    spec = importlib.util.spec_from_file_location('build_index_test', BUILD_INDEX)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)

    with tempfile.TemporaryDirectory(prefix='count-skip-held-') as td:
        tmp = pathlib.Path(td)
        personas_dir = tmp / 'systems' / 'superintelligence' / 'sample' / 'personas'
        personas_dir.mkdir(parents=True, exist_ok=True)

        _write_persona(personas_dir, 'active-one.md', 'active-one', 'active')
        _write_persona(personas_dir, 'archetype-one.md', 'archetype-one', 'archetype')
        _write_persona(personas_dir, 'held-one.md', 'held-one', 'held')

        orig_root = mod.ROOT
        orig_tracked = mod.TRACKED
        try:
            mod.ROOT = tmp
            mod.TRACKED = None
            counts = mod.collect_personas()
        finally:
            mod.ROOT = orig_root
            mod.TRACKED = orig_tracked

        got = counts.get('sample')
        if got != 2 or counts != {'sample': 2}:
            print(f'FAIL: expected {{"sample": 2}}, got {counts!r}')
            return 1

    print('PASS: collect_personas() skipped status: held and counted active + archetype (2/3)')
    return 0


if __name__ == '__main__':
    sys.exit(main())
