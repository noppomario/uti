"""Tests of blocks.py, and of README.md against blocks.toml."""

import unittest

import blocks


class Blocks(unittest.TestCase):
    def test_read(self):
        text = (
            "## \U0001f680 Start\n```bash\na\n# b\n```\n```json\n{}\n```\n```bash\nc\n```\n"
            "<summary><strong>More</strong></summary>\n```powershell\nd\n```\n"
        )
        self.assertEqual(
            blocks.read(text),
            {("Start", 1): "a\n# b\n", ("Start", 2): "c\n", ("More", 1): "d\n"},
        )

    def test_every_block_is_run_or_has_a_reason(self):
        found = blocks.read((blocks.ROOT / "README.md").read_text(encoding="utf-8"))
        entries = blocks.entries()
        self.assertEqual(set(found), set(entries))
        for key, entry in entries.items():
            self.assertNotEqual("skip" in entry, "on" in entry, key)

    def test_a_system_has_each_step_once(self):
        for system in "fedora", "ubuntu", "arch":
            names = [step for step, _ in blocks.steps(system)]
            self.assertEqual(len(names), len(set(names)), system)
            self.assertLessEqual({"script", "remove", "manual"}, set(names))


if __name__ == "__main__":
    unittest.main()
