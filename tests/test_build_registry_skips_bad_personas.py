"""Every persona registry generator skips a persona it cannot key, instead of stopping (#539).

A persona file with no `slug`, or with empty frontmatter, used to stop the whole build with a
KeyError or AttributeError. Each generator now warns and builds the registry from the rest.
"""
from pathlib import Path
import json
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
TEAMS = sorted(p.parents[1] for p in (ROOT / 'systems' / 'superintelligence').glob('*/scripts/build_registry.py'))

BAD_PERSONAS = {
    'zz-no-slug.md': '---\nreal_name: Nobody\ncell: none\n---\nNo slug.\n',
    'zz-empty-frontmatter.md': '---\n\n---\nEmpty frontmatter.\n',
}


def build(team_dir: Path, extra: dict[str, str]):
    """Run a copy of the team's generator; return (process, registry persona slugs)."""
    with tempfile.TemporaryDirectory(prefix='coco-registry-') as temp:
        copy = Path(temp) / team_dir.name
        shutil.copytree(team_dir, copy)
        for name, text in extra.items():
            (copy / 'personas' / name).write_text(text, encoding='utf-8')
        run = subprocess.run(
            [sys.executable, str(copy / 'scripts' / 'build_registry.py')],
            capture_output=True, text=True,
        )
        registry = copy / 'registry.json'
        slugs = sorted(json.loads(registry.read_text(encoding='utf-8'))['personas']) if registry.exists() else None
        return run, slugs


class SkipsPersonasWithoutSlugTest(unittest.TestCase):
    def test_every_generator_is_covered(self):
        self.assertGreaterEqual(len(TEAMS), 13)

    def test_bad_personas_are_skipped_with_a_warning(self):
        for team in TEAMS:
            with self.subTest(team=team.name):
                clean, expected = build(team, {})
                self.assertEqual(clean.returncode, 0, clean.stderr[-500:])
                run, slugs = build(team, BAD_PERSONAS)
                self.assertEqual(run.returncode, 0, run.stderr[-500:])
                self.assertEqual(slugs, expected)
                for name in BAD_PERSONAS:
                    self.assertRegex(run.stderr, rf'WARN: skipping {name}')


if __name__ == '__main__':
    unittest.main()
