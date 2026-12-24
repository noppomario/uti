import tempfile
import unittest
from pathlib import Path

import look


class Sources(unittest.TestCase):
    def test_a_merge_was_tried_as_its_branch(self):
        self.assertEqual(look.heads("m2 m1 b2\nm1 m0\n"), [["b2", "m2"], ["m1"]])

    def test_the_newest_run_that_has_an_environment(self):
        runs = {"b3": [], "b2": [2], "b1": [1]}
        artifacts = {
            2: ["results-windows-1", "results-windows-2", "release-windows"],
            1: ["results-windows-1", "results-gnome-1"],
        }
        found = look.sources(["gnome", "windows"], [["b3"], ["b2"], ["b1"]], runs.get, artifacts.get)
        self.assertEqual(found, {"windows": (2, "b2"), "gnome": (1, "b1")})

    def test_an_environment_without_results(self):
        self.assertEqual(look.sources(["sway"], [["b"]], lambda _: [1], lambda _: ["results-gnome-1"]), {})


class Compare(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)

    def results(self, name, files):
        for file, content in files.items():
            path = self.root / name / file
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(content)
        return look.pictures(self.root / name)

    def test_only_what_changed_is_reported(self):
        old = self.results(
            "old",
            {
                "gnome/look/menu.look.png": b"a",
                "gnome/look/same.look.png": b"s",
                "gnome/look/gone.look.png": b"g",
                "gnome/look/clock.png": b"1",
                "gnome/edit/other.look.png": b"1",
                "kwin/look/menu.look.png": b"a",
            },
        )
        new = self.results(
            "new",
            {
                "gnome/look/menu.look.png": b"b",
                "gnome/look/same.look.png": b"s",
                "gnome/look/new.look.png": b"n",
                "gnome/look/clock.png": b"2",
                "gnome/edit/other.look.png": b"2",
                "kwin/look/menu.look.png": b"b",
                "sway/look/menu.look.png": b"b",
            },
        )
        changed, added, gone, count = look.differences(new, old)
        self.assertEqual(changed, {"menu": ["gnome", "kwin"]})
        self.assertEqual((added, gone, count), ({"new": ["gnome"]}, {"gone": ["gnome"]}, 3))
        text = look.report(new, old, changed, added, gone, count)
        self.assertIn("3 pictures compared with main, 2 look different", text)
        self.assertIn("- `menu`: gnome, kwin", text)
        self.assertIn("No pictures of main to compare with: sway", text)

    def test_the_page_has_as_much_as_fits(self):
        old = self.results("old", {f"gnome/look/{i}.look.png": b"a" for i in range(3)})
        new = self.results("new", {f"gnome/look/{i}.look.png": b"b" for i in range(3)})
        changed, *_ = look.differences(new, old)
        self.assertEqual(look.page(changed, new, old).count("<section>"), 3)
        limit = look.MAX_BYTES
        self.addCleanup(setattr, look, "MAX_BYTES", limit)
        look.MAX_BYTES = 700
        text = look.page(changed, new, old)
        self.assertEqual(text.count("<section>"), 1)
        self.assertIn("2 more did not fit", text)


if __name__ == "__main__":
    unittest.main()
