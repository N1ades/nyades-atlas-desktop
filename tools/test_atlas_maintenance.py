import json, tempfile, unittest
from pathlib import Path
import atlas, create_demo

class MaintenancePressure(unittest.TestCase):
    def test_unrelated_success_cannot_close_package_and_move_preserves_events(self):
        with tempfile.TemporaryDirectory() as temp:
            root=create_demo.create(Path(temp)/"vault")
            tracker=atlas.readj(root/"Graph/project-tracker.json")["projects"]
            self.assertEqual(tracker["alpha"]["status"],"blocked")
            self.assertEqual(tracker["alpha"]["chain"][2]["status"],"blocked")
            self.assertEqual(tracker["alpha"]["chain"][3]["status"],"verified")
            old=root/"Notes/alpha/track-alpha-001-request.md"
            old_id=atlas.parse(old,root)["id"]
            history=(root/"Graph/project-events.jsonl").read_bytes()
            edge=atlas.readj(root/"Graph/edges.json")
            new=root/"Notes/track-alpha-001-request.md"
            old.rename(new)
            layout=atlas.readj(root/"Graph/layout.json")
            layout["positions"][new.relative_to(root).as_posix()]=layout["positions"].pop(old.relative_to(root).as_posix())
            atlas.write(root/"Graph/layout.json",atlas.dump(layout))
            self.assertEqual({(e["from"],e["to"],e["type"]) for e in atlas.graph(root)["edges"]},{(e["from"],e["to"],e["type"]) for e in edge})
            atlas.derive(root)
            self.assertEqual(atlas.parse(new,root)["id"],old_id)
            self.assertEqual((root/"Graph/project-events.jsonl").read_bytes(),history)
            self.assertEqual(atlas.readj(root/"Graph/project-tracker.json")["projects"]["alpha"]["chain"][1]["path"],new.relative_to(root).as_posix())
            # Restore canonical folder, then intentionally remove the predecessor edge.
            new.rename(old)
            layout["positions"][old.relative_to(root).as_posix()]=layout["positions"].pop(new.relative_to(root).as_posix())
            atlas.write(root/"Graph/layout.json",atlas.dump(layout))
            bad=[e for e in edge if not (e["from"]=="track-alpha-001-request" and e["to"]=="track-alpha-002-blocker")]
            atlas.write(root/"Graph/edges.json",atlas.dump(bad))
            with self.assertRaisesRegex(ValueError,"Missing tracker stage link"):atlas.graph(root)

if __name__=="__main__":unittest.main()
