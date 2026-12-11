"""Validate fresh dev data without loading the live router or held-out split."""
import importlib.util
from collections import Counter
import json
from pathlib import Path
import sys
import subprocess
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]


def checker():
    spec = importlib.util.spec_from_file_location('routing_items', ROOT / 'evals/routing/check_items.py')
    module = importlib.util.module_from_spec(spec)
    with mock.patch.dict(sys.modules, {'meta_select': None}):
        spec.loader.exec_module(module)
    return module


class DevItemsTest(unittest.TestCase):
    def test_checker_needs_no_router(self):
        self.assertTrue(callable(checker().check))

    def test_dev_coverage_and_leak_guard(self):
        rows = [json.loads(line) for line in
                (ROOT / 'evals/routing/items-descriptions-dev.jsonl').read_text().splitlines()]
        module = checker()
        self.assertEqual(len(rows), 120)
        self.assertEqual(len({r['label'] for r in rows}), 12)
        self.assertEqual(set(Counter(r['label'] for r in rows).values()), {10})
        self.assertTrue(all(r['split'] == 'dev' and r['draft'] for r in rows))
        teams = sorted({r['label'] for r in rows})
        self.assertEqual(module.check(rows, teams=teams), [])
        planted = [dict(r) for r in rows]
        planted[0]['prompt'] += ' ' + planted[0]['label']
        self.assertTrue(any('team word' in failure for failure in module.check(planted, teams=teams)))
        planted[0]['id'] = planted[1]['id']
        self.assertTrue(any('duplicate id' in failure for failure in module.check(planted, teams=teams)))

    def test_explicit_subset_ignores_other_installed_domains(self):
        module = checker()
        rows = [json.loads(line) for line in
                (ROOT / 'evals/routing/items-descriptions-dev.jsonl').read_text().splitlines()]
        teams = sorted({r['label'] for r in rows})
        names = {team: team for team in teams}
        names['additional-domain'] = 'Additional Domain'
        with mock.patch.object(module, 'team_names', return_value=names):
            self.assertEqual(module.check(rows, teams=teams), [])
            self.assertTrue(any('additional-domain' in f for f in module.check(rows)))
        result = subprocess.run([
            sys.executable, '-B', str(ROOT / 'evals/routing/check_items.py'),
            str(ROOT / 'evals/routing/items-descriptions-dev.jsonl'), '--teams', *teams],
            capture_output=True, text=True, timeout=10)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_mixed_dev_coverage_and_leak_guard(self):
        module = checker()
        mixed_path = ROOT / 'evals/routing/items-mixed-dev.jsonl'
        rows = [json.loads(line) for line in mixed_path.read_text().splitlines() if line.strip()]
        self.assertEqual(len(rows), 40)
        self.assertTrue(all(
            r.get('kind') == 'mixed' and r.get('split') == 'dev'
            and isinstance(r.get('labels'), list) and 2 <= len(r['labels']) <= 3
            for r in rows
        ))
        all_teams = sorted(module.team_names().keys())
        self.assertEqual(len(all_teams), 13)
        counts = Counter(lbl for r in rows for lbl in r['labels'])
        self.assertEqual(set(counts.keys()), set(all_teams))
        self.assertTrue(all(counts[t] >= 4 for t in all_teams), counts)

        self.assertEqual(module.check_mixed(rows), [])
        self.assertEqual(module.check(rows), [])

        overlap_targets = [
            ROOT / 'evals/routing/items-descriptions-dev.jsonl',
            ROOT / 'evals/routing/items.jsonl',
        ]
        self.assertEqual(module.check_overlap(rows, overlap_targets), [])

        planted_leak = [dict(r) for r in rows]
        planted_leak[0]['prompt'] += ' ' + planted_leak[0]['labels'][0]
        self.assertTrue(any('team word' in f for f in module.check_mixed(planted_leak)))

        planted_dup = [dict(r) for r in rows]
        planted_dup[0]['id'] = planted_dup[1]['id']
        self.assertTrue(any('duplicate id' in f for f in module.check_mixed(planted_dup)))

        planted_arity = [dict(r) for r in rows]
        planted_arity[0]['labels'] = [planted_arity[0]['labels'][0]]
        self.assertTrue(any('2-3 team keys' in f for f in module.check_mixed(planted_arity)))

        planted_thin = [r for r in rows if 'trading' not in r['labels']]
        self.assertTrue(any('trading: fewer than 4' in f for f in module.check_mixed(planted_thin)))

        dev_rows = [json.loads(line) for line in
                    (ROOT / 'evals/routing/items-descriptions-dev.jsonl').read_text().splitlines() if line.strip()]
        planted_overlap = [dict(r) for r in rows]
        planted_overlap[0]['prompt'] = dev_rows[0]['prompt']
        self.assertTrue(any('overlaps with' in f for f in module.check_overlap(
            planted_overlap, [ROOT / 'evals/routing/items-descriptions-dev.jsonl'])))

        result = subprocess.run([
            sys.executable, '-B', str(ROOT / 'evals/routing/check_items.py'),
            str(mixed_path), '--mixed', '--against',
            *(str(p) for p in overlap_targets)],
            capture_output=True, text=True, timeout=10)
        self.assertEqual(result.returncode, 0, result.stderr)


if __name__ == '__main__':
    unittest.main()
