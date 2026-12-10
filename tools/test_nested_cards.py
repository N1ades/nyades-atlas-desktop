"""Acceptance for nested authored notes: markdown -> board -> portable vault."""
import json, tempfile, unittest
from pathlib import Path
import atlas

class NestedCards(unittest.TestCase):
 def setUp(self):
  self.tmp=tempfile.TemporaryDirectory()
  self.addCleanup(self.tmp.cleanup)
  self.root=Path(self.tmp.name)/"vault"
  self.rel="Notes/Проекты/Зима/road.md"
  self.note=dict(id="road",kind="idea",group="group",tags=[],title="Road",summary="",time="",url="",source="",body="Winter road",x=0,y=0,path=self.rel)
  group=dict(id="group",title="Group",subtitle="",color="#123456")
  self.graph=dict(schemaVersion=1,groups=[group],notes=[self.note],edges=[])
  atlas.write(self.root/self.rel,atlas.render_note(self.note,self.graph))
  atlas.write(self.root/"Graph/layout.json",atlas.dump(dict(groups=[group],positions={self.rel:{"x":49,"y":83}})))
  atlas.write(self.root/"Graph/edges.json","[]")
  atlas.write(self.root/"Tools/view.template","__ATLAS_JSON__\n__ATLAS_REVISIONS__")

 def test_nested_round_trip(self):
  model=atlas.derive(self.root)
  note,=model["notes"]
  self.assertEqual((self.rel,49,83),(note["path"],note["x"],note["y"]))
  self.assertEqual(self.rel,next(x for x in atlas.readj(self.root/"Atlas.canvas")["nodes"] if x["type"]=="file")["file"])
  self.assertFalse((self.root/"Notes/road.md").exists())
  dest=self.root.parent/"portable"
  atlas.emit_sources(atlas.native_import(self.root,self.root/"Atlas.canvas"),dest)
  self.assertEqual(model,atlas.graph(dest))
  self.assertTrue((dest/self.rel).is_file())

 def test_rebuild_keeps_card_timestamp(self):
  import os
  atlas.derive(self.root)
  note=self.root/self.rel
  ts=1600000000000000000
  os.utime(note,ns=(ts,ts))
  atlas.derive(self.root)
  self.assertEqual(ts,note.stat().st_mtime_ns)

 def test_missing_layout_has_reproducible_position(self):
  data=atlas.readj(self.root/"Graph/layout.json");data["positions"].clear()
  atlas.write(self.root/"Graph/layout.json",atlas.dump(data))
  generated=atlas.derive(self.root)
  self.assertEqual(generated,atlas.derive(self.root))
  self.assertEqual(self.rel,generated["notes"][0]["path"])

 def test_duplicates_fail_before_writing(self):
  import shutil
  shutil.copyfile(self.root/self.rel,self.root/"Notes/road.md")
  with self.assertRaisesRegex(ValueError,"Duplicate"):atlas.derive(self.root)
  self.assertFalse((self.root/"Atlas.canvas").exists())

 def test_import_only_copies_referenced_assets_not_private_vault_state(self):
  import sys
  from unittest.mock import patch
  self.note["body"]="[Материал](../../../Assets/example.png)"
  atlas.write(self.root/self.rel,atlas.render_note(self.note,self.graph))
  for rel in ("Assets/example.png","Assets/unused.jpg","Secrets/test-only.txt","Backups/test-only.txt",".git/test-only.txt","Other/test-only.txt"):
   atlas.write(self.root/rel,"synthetic")
  model=atlas.derive(self.root)
  exported=self.root.parent/"atlas.json"
  atlas.write(exported,atlas.dump(model))
  dest=self.root.parent/"portable-copy"
  atlas.main(["--vault",str(self.root),"import",str(exported),str(dest)])
  self.assertTrue((dest/"Assets/example.png").is_file())
  for rel in ("Secrets","Backups",".git","Other","Assets/unused.jpg"):
   self.assertFalse((dest/rel).exists(),rel)
  self.assertEqual(model,atlas.graph(dest))

 def test_unsafe_path_is_rejected(self):
  for path in ["Notes/../road.md","Notes/./road.md","Notes//road.md","Notes/tmp/road.md","Notes/CON/road.md","Notes/bad./road.md","Notes/C:/road.md","Notes/sub/x.md","Maps/area/road.md",r"Notes\sub\road.md","/Notes/sub/road.md"]:
   with self.subTest(path=path):
    self.note["path"]=path
    with self.assertRaises(ValueError): atlas.validate(self.graph)

if __name__=="__main__":unittest.main()
