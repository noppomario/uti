"""Tests that the docs name what exists: files, recipes, jobs, options."""

import fnmatch
import json
import re
import subprocess
import unittest
from pathlib import Path

from test_jobs import job_texts

ROOT = Path(__file__).resolve().parents[2]
FILES = set(
    subprocess.run(["git", "ls-files"], cwd=ROOT, check=True, capture_output=True, text=True).stdout.splitlines()
)
FOLDERS = {str(parent) for file in FILES for parent in Path(file).parents}
# Old decisions and releases name what is gone since.
DOCS = [file for file in sorted(FILES) if file.endswith(".md") and not re.match(r"docs/adr/|CHANGELOG", file)]


def read(file):
    return (ROOT / file).read_text(encoding="utf-8")


def camel(name):
    return re.sub(r"_(\w)", lambda match: match[1].upper(), name)


def fields(source, struct):
    """The public fields of a struct as in JSON."""
    body = re.search(rf"^pub struct {struct} \{{\n(.*?)^\}}", source, flags=re.M | re.S)[1]
    return [camel(name) for name in re.findall(r"^    pub (\w+):", body, flags=re.M)]


class Docs(unittest.TestCase):
    def test_paths_exist(self):
        """Paths in code spans. rumdl checks the links."""
        tops = {file.split("/")[0] for file in FILES if "/" in file}
        for doc in DOCS:
            for word in " ".join(re.findall(r"`([^`\n]+)`", read(doc))).split():
                path = re.sub(r":\d+$", "", word.rstrip(":,")).rstrip("/").removeprefix("./")
                pattern = re.sub(r"\{[^}]*\}|<[^>]*>", "*", path)
                if "/" in path and path.split("/")[0] in tops:
                    self.assertTrue(path in FOLDERS or fnmatch.filter(FILES | FOLDERS, pattern), f"{doc}: {path}")

    def test_claude_knows_the_folders(self):
        folders = {f"`{file.split('/')[0]}/`" for file in FILES if "/" in file and not file.startswith(".")}
        self.assertEqual([folder for folder in sorted(folders) if folder not in read("CLAUDE.md")], [])

    def test_rules_are_about_files(self):
        rules = [file for file in FILES if file.startswith(".claude/rules/")]
        self.assertTrue(rules)
        for rule in rules:
            for pattern in re.findall(r'^  - "(.*)"$', read(rule).split("---")[1], flags=re.M):
                self.assertTrue(fnmatch.filter(FILES, pattern), f"{rule}: {pattern}")

    def test_recipes_exist(self):
        recipes = set(re.findall(r"^([a-z][\w-]*)\b[^\n=]*:", read("justfile"), flags=re.M))
        found = {
            recipe
            for doc in DOCS
            for commands in re.findall(
                r"(?:`|^)just ((?:[a-z][a-z-]*(?: +(?=[a-z])|(?=[^\w-])))+)", read(doc), flags=re.M
            )
            for recipe in commands.split()
        }
        self.assertLessEqual({"ci", "lint-md", "test-tools"}, found)
        self.assertEqual(found - recipes, set())

    def test_the_table_of_jobs(self):
        def plain(name):
            return re.sub(r" \(.*\)$", "", name)

        names = {plain(re.search(r"    name: (.*)", text)[1]) for text in job_texts("ci.yml").values()}
        table = read("docs/DEVELOPMENT.md").split("| Job | Runs |\n")[1].split("\n\n")[0]
        rows = {plain(row) for row in re.findall(r"^\| ([^|]+) \|", table, flags=re.M) if row != "---"}
        self.assertEqual(names - {"Select jobs", "Report the failure"}, rows)

    def test_fedora_releases(self):
        releases = [int(n) for n in re.search(r"fedora: \[(.*)\]", read(".github/workflows/ci.yml"))[1].split(", ")]
        self.assertIn(f"`fedora: {releases}`", read("docs/DEVELOPMENT.md"))
        self.assertIn(f"Fedora {min(releases)}+", read("README.md"))

    def test_gnome_versions(self):
        versions = json.loads(read("gnome-extension/metadata.json"))["shell-version"]
        self.assertIn(f"GNOME {' or '.join(versions)} on Wayland", read("README.md"))

    def test_config_options(self):
        source, readme = read("app/src/config/mod.rs"), read("README.md")
        options = set(fields(source, "AppConfig")) - {"theme", "mouse"}
        options |= {f"theme.{name}" for name in fields(source, "ThemeConfig")}
        options |= {f"mouse.{name}" for name in fields(source, "MouseConfig")}
        table = readme.split("| Option | Type | Default | Description |\n")[1].split("\n\n")
        self.assertEqual(options, set(re.findall(r"^\| `([^`]+)`", table[0], flags=re.M)) | IGNORED)
        for option in IGNORED:
            self.assertIn(f"`{option}`", table[1])

    def test_debug_variables(self):
        code = subprocess.run(
            ["git", "grep", "-hoE", r"UTI_[A-Z_]+", "--", ":!*.md"],
            cwd=ROOT,
            check=True,
            capture_output=True,
            text=True,
        )
        named = {name for doc in DOCS for name in re.findall(r"UTI_[A-Z_]+", read(doc))}
        self.assertEqual(named - set(code.stdout.split()), set())


# Read from old files, without effect.
IGNORED = {"theme.color", "theme.accentColor"}


if __name__ == "__main__":
    unittest.main()
