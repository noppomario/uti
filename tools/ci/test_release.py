"""Tests of release.py."""

import hashlib
import json
import tempfile
import unittest
import zipfile
from pathlib import Path

import release

VERSION = "1.2.3"


class Release(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        for name in release.expected(VERSION):
            (self.folder / name).write_text("x")
        for name, portable in release.zips(VERSION).items():
            self.write_zip(name, portable)

    def write_zip(self, name, portable):
        with zipfile.ZipFile(self.folder / name, "w") as archive:
            archive.writestr("uti\\uti.exe", "x")
            if portable:
                archive.writestr("uti/data/README.txt", "x")
        hash_ = hashlib.sha256((self.folder / name).read_bytes()).hexdigest()
        (self.folder / f"{name}.sha256").write_text(hash_)
        if not portable:
            manifest = (release.ROOT / "packaging/scoop/uti.json").read_text()
            (self.folder / "uti.json").write_text(manifest.replace("@VERSION@", VERSION).replace("@SHA256@", hash_))

    def problems(self):
        return release.problems(self.folder, VERSION)

    def test_complete(self):
        self.assertEqual(self.problems(), [])

    def test_missing_and_unknown_files(self):
        (self.folder / "install.sh").rename(self.folder / "other.sh")
        self.assertEqual(self.problems(), ["install.sh is missing", "other.sh does not belong to the release"])

    def test_a_hash_written_to_a_file_named_like_it(self):
        # What stopped the release of 0.11.0.
        hash_ = self.folder / f"uti-{VERSION}-windows-x64.zip.sha256"
        hash_.rename(self.folder / "0123abcd")
        self.assertEqual(len(self.problems()), 2)

    def test_empty_file(self):
        (self.folder / "install.sh").write_text("")
        self.assertEqual(self.problems(), ["install.sh is empty"])

    def test_wrong_hash(self):
        (self.folder / f"uti-{VERSION}-windows-x64-portable.zip.sha256").write_text("0")
        self.assertEqual(len(self.problems()), 1)

    def test_zips_with_and_without_settings(self):
        self.write_zip(f"uti-{VERSION}-windows-x64.zip", True)
        self.assertIn(f"uti-{VERSION}-windows-x64.zip has a folder uti/data", self.problems())

    def test_manifest_of_another_version(self):
        manifest = json.loads((self.folder / "uti.json").read_text())
        (self.folder / "uti.json").write_text(json.dumps(manifest | {"version": "1.2.2"}))
        self.assertEqual(len(self.problems()), 1)

    def test_notes(self):
        text = "# Changes\n\n## 1.2.3\n\nNew.\n\n## 1.2.2\n\nOld.\n"
        self.assertEqual(release.notes(text, VERSION), "New.\n")
        for bad in text.replace("1.2.3", "1.3.0"), "# Changes\n", "## 1.2.3\n\n## 1.2.2\n\nOld.\n":
            with self.assertRaises(ValueError):
                release.notes(bad, VERSION)

    def test_the_real_notes(self):
        changelog = (release.ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
        self.assertTrue(release.notes(changelog, release.cargo_version()))


if __name__ == "__main__":
    unittest.main()
