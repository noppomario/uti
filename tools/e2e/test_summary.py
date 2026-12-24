"""Tests of summary.py."""

import tempfile
import unittest
from pathlib import Path

import summary

SPEC = """
[environments]
one = "One"
two = "Two"
[unchecked.two]
"a.second" = "does not exist"
[where]
b = ["two"]
[a]
first = "first"
second = "second"
[b]
only = "only"
"""


class Summary(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        (self.folder / "spec.toml").write_text(SPEC)
        self.spec = summary.Spec(self.folder / "spec.toml")

    def problems(self, environment, text):
        (self.folder / "a.txt").write_text(text)
        return summary.problems(self.spec, environment, *summary.read(self.folder))

    def test_what_has_to_work(self):
        self.assertEqual(self.spec.required("one"), ["a.first", "a.second"])
        self.assertEqual(self.spec.required("two"), ["a.first", "b.only"])

    def test_everything_works(self):
        self.assertEqual(self.problems("one", "ok   [a.first] x\nok   [a.second] y\n"), [])

    def test_failures(self):
        self.assertEqual(self.problems("one", "FAIL [a.first] x\nok   [a.second] y\n"), [("a.first", "x")])

    def test_not_checked(self):
        self.assertEqual(self.problems("one", "ok   [a.first] x\n"), [("a.second", "not checked")])

    def test_not_in_the_list(self):
        self.assertEqual(
            self.problems("two", "ok   [a.first] x\nok   [b.only] y\nok   [b.new] z\n"), [("b.new", "not in spec.toml")]
        )
        self.assertEqual(
            self.problems("two", "ok   [a.first] x\nok   [b.only] y\nok   z\n"), [("run", "not in spec.toml")]
        )

    def test_a_second_try_does_not_count(self):
        text = "ok   [a.first] x\nok   [a.second] y\nretry [a.first] x\n"
        self.assertEqual(self.problems("one", text), [("a.first", "failed at first: x")])

    def test_no_results(self):
        self.assertIn(("run", "no results"), self.problems("one", ""))

    def test_the_real_list_is_valid(self):
        self.assertTrue(summary.Spec(summary.SPEC).required("gnome"))

    def idle(self, reasons, log):
        spec = SPEC + '[operations]\n"msg=" = "app.rs Msg"\n"msg=Row(" = "app.rs Item"\n[unused]\n' + reasons
        (self.folder / "spec.toml").write_text(spec)
        (self.folder / "app.rs").write_text(
            "pub enum Msg {\n    /// Shows it.\n    Show,\n    ShowAll(bool),\n    Row(Item, usize),\n}\n"
            "pub enum Item {\n    Edit,\n    Open {\n        at: usize,\n    },\n}\n"
        )
        (self.folder / "uti.log").write_text(log)
        return summary.unused(summary.Spec(self.folder / "spec.toml"), self.folder, [self.folder / "uti.log"])

    def test_every_operation_is_used(self):
        log = "DEBUG msg=Show active=true\nDEBUG msg=ShowAll(true) active\nDEBUG msg=Row(Edit, 1) active\n"
        self.assertEqual(self.idle("", log + "DEBUG msg=Row(Open { at: 1 }, 1)\n"), [])
        self.assertEqual(self.idle("", log), [("Item.Open", "no scenario uses it")])
        self.assertEqual(self.idle('"Item.Open" = "why"', log), [])

    def test_a_longer_name_is_another_operation(self):
        self.assertIn(("Msg.Show", "no scenario uses it"), self.idle("", "DEBUG msg=ShowAll(true) active\n"))

    def test_reasons_that_are_not_true(self):
        log = "DEBUG msg=Show\nDEBUG msg=ShowAll(true)\nDEBUG msg=Row(Edit, 1)\nDEBUG msg=Row(Open { at: 1 }, 1)\n"
        self.assertEqual(
            self.idle('"Msg.Show" = "why"\n"Msg.Gone" = "why"', log),
            [("Msg.Show", "[unused] gives a reason, but it is used"), ("Msg.Gone", "[unused] names nothing")],
        )

    def test_the_real_operations(self):
        spec = summary.Spec(summary.SPEC)
        found = {name for name, _ in summary.unused(spec, summary.ROOT, [])}
        self.assertLessEqual({"Msg.Toggle", "MenuItem.Edit", "Event.Reload", "Key.Digit", "WindowCommand.Hide"}, found)

    def test_runners_share_all_scenarios_evenly(self):
        spec = summary.Spec(summary.SPEC)
        for environment in spec.environments:
            scenarios = spec.scenarios(environment)
            shares = [spec.share(environment, part, 5) for part in range(1, 6)]
            self.assertEqual(sorted(sum(shares, [])), sorted(scenarios))
            times = [sum(spec.seconds[n] for n in share) for share in shares]
            self.assertLess(max(times) - min(times), 20, times)
        self.assertEqual(set(spec.seconds), {f.split(".")[0] for f in spec.features})


if __name__ == "__main__":
    unittest.main()
