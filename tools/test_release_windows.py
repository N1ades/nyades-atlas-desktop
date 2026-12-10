import copy
import tempfile
import unittest
from pathlib import Path
import release_windows as r

class ReleaseTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.destination = Path(self.tmp.name)
        self.tag = "v" + r.tomllib.loads((r.ROOT/"Cargo.toml").read_text(encoding="utf8"))["package"]["version"]
        for name in r.FILES:
            (self.destination / name).write_bytes(name.encode("ascii"))
        self.release = {"tag_name": self.tag, "draft": True, "prerelease": False, "assets": [
            {"name": name, "size": (self.destination/name).stat().st_size, "state": "uploaded", "digest": "sha256:" + r.digest(self.destination/name)}
            for name in r.FILES
        ]}

    def tearDown(self):
        self.tmp.cleanup()

    def test_exact_stable_version_only(self):
        self.assertEqual(r.version_tag(self.tag), self.tag[1:])
        for tag in ("v9.9.9", "v0.2.0-beta", "0.2.0", "../main", "v00.2.0"):
            with self.assertRaises(ValueError):
                r.version_tag(tag)

    def test_only_verified_draft_with_exact_assets_and_digest(self):
        r.verify_assets(self.release, self.destination, self.tag)
        for key, value in (("draft", False), ("prerelease", True), ("tag_name", "v9.9.9")):
            release = copy.deepcopy(self.release)
            release[key] = value
            with self.assertRaises(ValueError):
                r.verify_assets(release, self.destination, self.tag)
        for key, value in (("digest", "sha256:"+"0"*64), ("size", 0), ("state", "pending"), ("name", "foreign.exe")):
            release = copy.deepcopy(self.release)
            release["assets"][0][key] = value
            with self.assertRaises(ValueError):
                r.verify_assets(release, self.destination, self.tag)
        release = copy.deepcopy(self.release)
        release["assets"].append(release["assets"][0])
        with self.assertRaises(ValueError):
            r.verify_assets(release, self.destination, self.tag)

    def test_monotonic_stable_release_order(self):
        older = {"tag_name":"v0.1.0","draft":False,"prerelease":False}
        draft = {"tag_name":"v9.9.9","draft":True,"prerelease":False}
        beta = {"tag_name":"v9.9.9-beta","draft":False,"prerelease":True}
        r.ensure_newer([[older],[draft,beta]],"v0.2.0")
        for tag in ("v0.2.0","v1.0.0"):
            with self.assertRaises(ValueError):
                r.ensure_newer([[older],[{"tag_name":tag,"draft":False,"prerelease":False}]],"v0.2.0")

    def test_draft_id_from_authenticated_paginated_list(self):
        draft={"id":123,"tag_name":"v0.2.1","draft":True,"prerelease":False}
        self.assertIsNone(r.exact_draft_id([[]],"v0.2.1"))
        self.assertEqual(r.exact_draft_id([[],[draft]],"v0.2.1"),123)
        for invalid in ([draft,draft],[{**draft,"draft":False}],[{**draft,"id":"123"}]):
            with self.assertRaises(ValueError):
                r.exact_draft_id([invalid],"v0.2.1")

if __name__ == "__main__":
    unittest.main()
