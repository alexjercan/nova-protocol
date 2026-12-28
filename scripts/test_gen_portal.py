"""Publish checks for .nova bundle content."""

import runpy
import tempfile
import unittest
from pathlib import Path


portal = runpy.run_path(str(Path(__file__).with_name("gen-portal.py")))


class NovaPublishTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(dir=Path(__file__).resolve().parents[1])
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.source = self.root / "mods"
        self.mod = self.source / "demo"
        self.mod.mkdir(parents=True)
        (self.mod / "demo.bundle.nova").write_text(
            'bundle { content = ["content.nova"], resources = ["own.png"], '
            'meta = { name = "Demo", version = "1", dependencies = ["other"] } }',
            encoding="utf-8",
        )
        (self.mod / "own.png").touch()
        other = self.source / "other"
        other.mkdir()
        (other / "other.bundle.nova").write_text(
            'bundle { content = [], resources = ["other.png"], '
            'meta = { name = "Other", version = "1" } }',
            encoding="utf-8",
        )
        (other / "other.png").touch()

    def write_source(self, text):
        (self.mod / "content.nova").write_text(text, encoding="utf-8")

    def test_publishes_refs_in_literals_but_not_comments(self):
        self.write_source(r'''
            // "self://missing.png" "bare.wav"
            /* "dep://unknown/sprite.png" /* "self://nested.png" */ */
            hull_repair demo/* { item = demo/kit, health = 20, duration = 1s }
            asteroid demo/rock {
                kind = metal
                texture = "self://own.png#Sprite"
                destroy_sound = "dep://other/other.png"
            }
            item demo/kit { name = "A \"quote\" // /*", description = "Kit", mass_g = 100 }
        ''')
        bundle = portal["build_entry"](self.mod, "demo")
        self.assertEqual(bundle["dep_refs"], [
            {"content": "content.nova", "dep_id": "other", "file": "other.png"},
        ])
        portal["generate"](self.source, None, self.root / "out")

    def test_rejects_unlisted_self_and_bare_refs(self):
        for ref, message in [
            ("self://unlisted.png", "undeclared mod resource"),
            ("bare.png", "with no scheme"),
            ("dep://unknown/art.png", "not a declared dependency"),
            ("dep://other/missing.png", "resource"),
            ("dep://other", "malformed dependency resource ref"),
        ]:
            with self.subTest(ref=ref):
                self.write_source(f'asteroid demo/rock {{ kind = metal, texture = "{ref}" }}')
                with self.assertRaisesRegex(portal["GenError"], message):
                    portal["generate"](self.source, None, self.root / "out")


if __name__ == "__main__":
    unittest.main()
