"""Tests of jobs.py, and of ci.yml and the other workflows against it."""

import json
import re
import subprocess
import unittest
from pathlib import Path

import images
import jobs

ROOT = Path(__file__).resolve().parents[2]
WORKFLOWS = ROOT / ".github/workflows"


def job_texts(workflow):
    """The text of each job by its id."""
    text = (WORKFLOWS / workflow).read_text(encoding="utf-8").split("\njobs:\n")[1]
    parts = re.split(r"^  ([\w-]+):\n", text, flags=re.M)
    return dict(zip(parts[1::2], parts[2::2], strict=True))


def needs(results, expected):
    return {
        "changes": {"result": "success", "outputs": {"jobs": json.dumps(expected)}},
        **{job: {"result": result, "outputs": {}} for job, result in results.items()},
    }


class Select(unittest.TestCase):
    def test_docs_need_only_what_always_runs(self):
        self.assertEqual(jobs.jobs(jobs.select(["CHANGELOG.md", "docs/adr/records.md"])), jobs.ALWAYS)

    def test_an_unknown_file_needs_everything(self):
        self.assertEqual(jobs.select(["CHANGELOG.md", "new/thing.txt"]), jobs.EVERYTHING)
        self.assertEqual(jobs.select([".github/workflows/ci.yml"]), jobs.EVERYTHING)
        self.assertEqual(jobs.select(["Cargo.lock"]), jobs.EVERYTHING)

    def test_the_readme_is_tried_where_its_commands_changed(self):
        self.assertLessEqual({"install-fedora", "install-ubuntu", "install-arch"}, jobs.select(["README.md"]))
        self.assertIn("install-ubuntu", jobs.select(["install.sh"]))

    def test_files_of_one_system(self):
        windows = jobs.jobs(jobs.select(["app/src/sys/fs/windows.rs"]))
        self.assertIn("windows-desktop", windows)
        self.assertIn("results", windows)
        self.assertNotIn("desktop", windows)
        self.assertNotIn("windows", jobs.select(["app/src/desktop/wayland/sway.rs"]))
        self.assertLessEqual({"sway", "windows", "ubuntu-desktop"}, jobs.select(["app/src/sys/fs/mod.rs"]))

    def test_the_daemon_is_used_on_every_desktop(self):
        self.assertLessEqual(jobs.DESKTOPS, jobs.select(["daemon/src/main.rs"]))

    def test_the_scoop_manifest_is_part_of_the_windows_build(self):
        self.assertIn("windows", jobs.select(["packaging/scoop/uti.json"]))

    def test_a_weekly_check_runs_when_it_changes(self):
        self.assertIn("stores", jobs.jobs(jobs.select(["tools/stores/stores.py"])))

    def test_every_rule_is_about_a_file(self):
        files = subprocess.run(["git", "ls-files"], cwd=ROOT, check=True, capture_output=True, text=True).stdout.split(
            "\n"
        )
        used = {next((p for p, _ in jobs.RULES if re.match(p, f)), None) for f in files}
        self.assertEqual([p for p, _ in jobs.RULES if p not in used], [])

    def test_main_is_not_checked_twice(self):
        self.assertEqual(jobs.selected("push", ["app/src/ui.rs"], tested=True), set())
        self.assertEqual(jobs.selected("push", ["app/src/ui.rs"], tested=False), jobs.EVERYTHING - {"mutants"})
        self.assertEqual(jobs.selected("push", ["Cargo.lock"], tested=True), jobs.CACHES)
        self.assertLessEqual({"rawhide", "stores", "mutants"}, jobs.selected("schedule", []))

    def test_matrix(self):
        self.assertEqual(
            jobs.matrix({"fedora44", "rust"})[0],
            {
                "name": "fedora44",
                "desktop": "gnome",
                "os": "fedora44",
                "image": "fedora44-gnome",
                "shard": "1/1",
                "part": 1,
            },
        )
        self.assertEqual(
            {(m["desktop"], m["os"]) for m in jobs.matrix({"hyprland", "kwin"})},
            {("hyprland", "arch"), ("kwin", "fedora45")},
        )


class Gate(unittest.TestCase):
    def test_open_when_the_selected_jobs_passed(self):
        self.assertEqual(jobs.problems(needs({"lint": "success", "rust": "skipped"}, ["changes", "lint"])), [])

    def test_closed_when_a_selected_job_did_not_run(self):
        self.assertEqual(jobs.problems(needs({"rust": "skipped"}, ["rust"])), ["rust: skipped"])
        self.assertTrue(jobs.problems(needs({}, ["rust"])))

    def test_closed_on_failures(self):
        for result in "failure", "cancelled":
            self.assertTrue(jobs.problems(needs({"rust": result}, ["rust"])))
            self.assertTrue(jobs.problems(needs({"rust": result}, [])))
        self.assertTrue(jobs.problems({"changes": {"result": "failure", "outputs": {}}}))


class Workflows(unittest.TestCase):
    def test_every_job_can_be_selected_and_is_in_the_gate(self):
        ci = job_texts("ci.yml")
        in_gate = set(re.search(r"needs: \[(.*)\]", ci["ci"])[1].split(", "))
        self.assertEqual(in_gate, set(ci) - {"ci", "report"})
        self.assertEqual(in_gate, jobs.jobs(jobs.EVERYTHING | jobs.WEEKLY))

    def test_jobs_run_when_selected(self):
        for job, text in job_texts("ci.yml").items():
            if job not in jobs.ALWAYS | {"ci", "report"}:
                self.assertIn(f"contains(fromJSON(needs.changes.outputs.jobs), '{job}')", text, job)

    def test_what_a_job_waits_for_is_selected_with_it(self):
        waits = {
            job: set(match[1].split(", ")) - {"changes"}
            for job, text in job_texts("ci.yml").items()
            if job not in ("ci", "results") and (match := re.search(r"    needs: \[(.*)\]", text))
        }
        self.assertIn("deb", waits["ubuntu-desktop"])
        for pattern, names in jobs.RULES:
            for job in names & set(waits):
                self.assertLessEqual(waits[job], names, pattern)

    def test_what_a_container_installs_is_tried_by_the_jobs_in_it(self):
        used = set()
        for job, text in job_texts("ci.yml").items():
            for pattern in re.findall(r"needs\.changes\.outputs\.images\)(?:\.|\[')?([\w-]+|\[.*?\])", text):
                kind = "rpm-" if "rpm-" in pattern else pattern
                names = {n for n in images.IMAGES if n == kind or kind == "rpm-" and n.startswith(kind)}
                if "matrix.image" in pattern:
                    names = {m["image"] for m in jobs.matrix(jobs.DESKTOPS)}
                self.assertTrue(names, f"{job}: {pattern}")
                used |= names
                for file in {f for n in names for f in images.IMAGES[n][1]}:
                    self.assertIn(job, jobs.jobs(jobs.select([file])), file)
        self.assertEqual(used, set(images.IMAGES))

    def test_the_jobs_that_write_caches_run_for_them_on_main(self):
        ci, writers = job_texts("ci.yml"), set()
        for job, text in ci.items():
            called = re.search(r"uses: \./\.github/workflows/([\w-]+\.yml)", text)
            texts = [text, *(job_texts(called[1]).values() if called else ())]
            if any("save-if: ${{ github.ref == 'refs/heads/main'" in t for t in texts):
                writers.add(job)
        self.assertEqual(writers, jobs.jobs(jobs.CACHES) - jobs.ALWAYS - {"results", "release"})

    def test_rust_is_there_before_its_cache(self):
        for job, text in job_texts("ci.yml").items():
            if "outputs.images)" in text and "rust-cache@" in text:
                self.assertLess(text.find("tools/ci/setup.sh"), text.index("rust-cache@"), job)
                self.assertIn("tools/ci/setup.sh", text, job)

    def test_every_job_has_a_time_limit(self):
        for workflow in WORKFLOWS.glob("*.yml"):
            for job, text in job_texts(workflow.name).items():
                # A called workflow has the limits of its own jobs.
                limit = r"(?m)^    (timeout-minutes: (\d+|\$\{\{ .* \|\| \d+ \}\}.*)|uses: \./.*)$"
                self.assertRegex(text, limit, f"{workflow.name}: {job}")

    def test_a_release_is_built_as_rehearsed(self):
        ci, release = job_texts("ci.yml"), job_texts("release.yml")
        for job in "windows", "deb":
            called = f"    uses: ./.github/workflows/build-{job}.yml\n"
            self.assertIn(called, ci[job])
            self.assertIn(called, release[job])
        for text in ci["release"], release["release"]:
            self.assertIn("release.py check dist", text)
        for file in ".github/workflows/release.yml", "packaging/windows/bundle.ps1", "packaging/deb/build.sh":
            self.assertIn("release", jobs.jobs(jobs.select([file])), file)

    def test_a_run_on_main_does_not_cancel_another(self):
        text = (WORKFLOWS / "ci.yml").read_text(encoding="utf-8")
        self.assertIn("group: ci-${{ github.event_name == 'pull_request' && github.ref || github.run_id }}", text)


if __name__ == "__main__":
    unittest.main()
