import tempfile
import unittest
from pathlib import Path

import atlas
import create_demo


class FlexibleStatus(unittest.TestCase):
    def test_arbitrary_status_roundtrips_sources_vault_index_and_current_tracker(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = create_demo.create(Path(tmp) / 'base')
            graph = atlas.graph(root)
            text = 'Временно / QA №3'
            stage = next(n for n in graph['notes'] if n['id'] == 'track-alpha-002-blocker')
            stage['tags'] = ['tracker/status/' + text if t.startswith('tracker/status/') else t for t in stage['tags']]
            fresh = Path(tmp) / 'fresh'
            atlas.emit_sources(graph, fresh)
            atlas.main(['--vault', str(fresh), 'build'])
            rebuilt = atlas.readj(fresh / 'Graph/index.json')
            emitted = next(n for n in rebuilt['notes'] if n['id'] == stage['id'])
            self.assertIn('tracker/status/' + text, emitted['tags'])
            tracker = atlas.readj(fresh / 'Graph/project-tracker.json')['projects']['alpha']
            self.assertEqual(tracker['chain'][2]['status'], text)

    def test_workaround_annotation_does_not_change_append_only_history_or_primary_status(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = create_demo.create(Path(tmp) / 'fixture')
            original_events = (root / 'Graph/project-events.jsonl').read_bytes()
            graph = atlas.graph(root)
            gate = next(n for n in graph['notes'] if n['id'] == 'track-alpha-002-blocker')
            gate['tags'].append('tracker/workaround')
            proof = next(n for n in graph['notes'] if n['id'] == 'track-alpha-003-evidence')
            proof['tags'].append('tracker/workaround-for/' + gate['id'])
            atlas.emit_sources(graph, root)
            atlas.derive(root)
            self.assertEqual((root / 'Graph/project-events.jsonl').read_bytes(), original_events)
            tracker = atlas.readj(root / 'Graph/project-tracker.json')['projects']['alpha']
            self.assertEqual(tracker['chain'][2]['status'], 'blocked')


if __name__ == '__main__':
    unittest.main()
