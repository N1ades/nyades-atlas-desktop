"""Project folders use stable canonical IDs and allow all tracker kinds only in their matching directory."""
import unittest, tempfile, json
from pathlib import Path
import atlas, project_layout
class ProjectFolders(unittest.TestCase):
 def note(self,id="track-ab",kind="map",path="Notes/ab/track-ab.md",tags=None):
  return dict(id=id,kind=kind,path=path,tags=tags or ["tracker/project/ab"])
 def test_project_map_and_evidence_one_folder(self):
  self.assertTrue(atlas.valid_path(self.note()))
  self.assertTrue(atlas.valid_path(self.note("track-ab-001-evidence","evidence","Notes/ab/track-ab-001-evidence.md")))
 def test_wrong_project_or_nonproject_evidence_rejected(self):
  self.assertFalse(atlas.valid_path(self.note(path="Notes/other/track-ab.md")))
  self.assertFalse(atlas.valid_path(self.note(kind="idea",path="Notes/other/track-ab.md")))
  self.assertFalse(atlas.valid_path(self.note(kind="evidence",tags=["ordinary"])))
 def test_legacy_flat_and_generic_nested_remain_allowed(self):
  self.assertTrue(atlas.valid_path(self.note(path="Maps/track-ab.md")))
  self.assertTrue(atlas.valid_path(self.note("idea","idea","Notes/Other/idea.md",["ordinary"])))
 def test_rectangle_touch_not_overlap(self):
  self.assertFalse(project_layout.intersects((0,0,3,4),(3,0,5,4)))
  self.assertTrue(project_layout.intersects((0,0,3,4),(2,1,5,4)))
if __name__=="__main__":unittest.main()
