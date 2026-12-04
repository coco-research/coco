"""Every registry's research_dir and cell file_path point at the team's own folders (#537).

The ai generator wrote `superintelligenceTeam/research/<slug>/`, a folder that no longer exists,
for every ai persona (and `superintelligenceTeam/cells/<id>.md` for every ai cell), while the
other teams write `superintelligence/<team>/research/<slug>/` and `.../cells/<id>.md`.
It reads the committed registries, so a generator change has to be followed by running the
generator (CI does not regenerate them).
"""
from pathlib import Path
import json
import unittest

ROOT = Path(__file__).resolve().parents[1]
REGISTRIES = sorted((ROOT / 'systems' / 'superintelligence').glob('*/registry.json'))


class ResearchDirTest(unittest.TestCase):
    def test_registries_found(self):
        self.assertGreaterEqual(len(REGISTRIES), 13)

    def test_research_dir_is_the_team_research_path(self):
        for registry in REGISTRIES:
            team = registry.parent.name
            personas = json.loads(registry.read_text(encoding='utf-8')).get('personas', {})
            for slug, entry in personas.items():
                if 'research_dir' not in entry:
                    continue
                with self.subTest(team=team, slug=slug):
                    self.assertEqual(entry['research_dir'], f'superintelligence/{team}/research/{slug}/')

    def test_cell_file_path_is_the_team_cell_file(self):
        for registry in REGISTRIES:
            team = registry.parent.name
            cells = json.loads(registry.read_text(encoding='utf-8')).get('cells', {})
            for cell_id, cell in cells.items():
                if not isinstance(cell, dict) or 'file_path' not in cell:
                    continue
                with self.subTest(team=team, cell=cell_id):
                    self.assertEqual(cell['file_path'], f'superintelligence/{team}/cells/{cell_id}.md')
                    self.assertTrue((ROOT / 'systems' / cell['file_path']).is_file(), cell['file_path'])

    def test_ai_research_dirs_exist(self):
        registry = ROOT / 'systems' / 'superintelligence' / 'ai' / 'registry.json'
        for slug, entry in json.loads(registry.read_text(encoding='utf-8'))['personas'].items():
            with self.subTest(slug=slug):
                self.assertTrue((ROOT / 'systems' / entry['research_dir']).is_dir(), entry['research_dir'])


if __name__ == '__main__':
    unittest.main()
