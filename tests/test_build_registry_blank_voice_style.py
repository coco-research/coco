"""A persona whose voice_style is only whitespace gets an empty excerpt, not a crash (#538).

`"   ".strip().splitlines()` is `[]`, so taking `[0]` raised IndexError and stopped the whole
registry build. Every generator that writes `voice_style_excerpt` now guards on the stripped text.
"""
from pathlib import Path
import json
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
GENERATORS = sorted(
    p for p in (ROOT / 'systems' / 'superintelligence').glob('*/scripts/build_registry.py')
    if 'voice_style_excerpt' in p.read_text(encoding='utf-8')
)
SLUG = 'zz-blank-voice-style'


def build(generator: Path, voice_style: str):
    """Run a copy of the team's generator with one extra persona; return (process, its entry)."""
    team_dir = generator.parents[1]
    with tempfile.TemporaryDirectory(prefix='coco-registry-') as temp:
        copy = Path(temp) / team_dir.name
        shutil.copytree(team_dir, copy)
        (copy / 'personas' / f'{SLUG}.md').write_text(
            f'---\nslug: {SLUG}\nreal_name: Nobody\nvoice_style: {json.dumps(voice_style)}\n---\nBody.\n',
            encoding='utf-8',
        )
        run = subprocess.run(
            [sys.executable, str(copy / 'scripts' / 'build_registry.py')],
            capture_output=True, text=True,
        )
        registry = copy / 'registry.json'
        personas = json.loads(registry.read_text(encoding='utf-8'))['personas'] if run.returncode == 0 else {}
        return run, personas.get(SLUG)


class BlankVoiceStyleTest(unittest.TestCase):
    def test_every_excerpt_generator_is_covered(self):
        self.assertGreaterEqual(len(GENERATORS), 9)

    def test_whitespace_voice_style_gives_an_empty_excerpt(self):
        for generator in GENERATORS:
            with self.subTest(team=generator.parents[1].name):
                run, entry = build(generator, '   ')
                self.assertEqual(run.returncode, 0, run.stderr[-400:])
                self.assertEqual(entry['voice_style_excerpt'], '')

    def test_first_line_is_still_the_excerpt(self):
        for generator in GENERATORS:
            with self.subTest(team=generator.parents[1].name):
                run, entry = build(generator, '\n  Plain and direct.\nSecond line.')
                self.assertEqual(run.returncode, 0, run.stderr[-400:])
                self.assertEqual(entry['voice_style_excerpt'], 'Plain and direct.')


if __name__ == '__main__':
    unittest.main()
