"""Tests of images.py. No network: `published` is tried by CI itself."""

import re
import unittest
from unittest import mock

import images
import jobs

CI = (images.ROOT / ".github/workflows/ci.yml").read_text()


class Images(unittest.TestCase):
    def test_every_job_finds_its_container(self):
        used = set(re.findall(r"outputs\.images\)(?:\.(?=\w)|\[')([\w-]+)", CI))
        used |= {row["image"] for row in jobs.matrix(jobs.DESKTOPS | {"rawhide"})}
        releases = re.search(r"fedora: \[(.*)\]", CI)[1].split(", ")
        used |= {f"rpm-{release}" for release in releases}
        self.assertEqual(used, images.select(set()).keys())

    def test_a_plain_container_when_there_is_no_ready_one(self):
        chosen = images.select({"deb"})
        self.assertRegex(chosen["deb"], r"^ghcr\.io/noppomario/uti/ci:deb-[0-9a-f]{12}$")
        self.assertEqual(chosen["ubuntu-gnome"], "ubuntu:26.04")

    def test_the_tag_follows_what_is_installed(self):
        before = images.tag("arch")
        with mock.patch.dict(images.IMAGES, arch=("archlinux:other", images.IMAGES["arch"][1])):
            self.assertNotEqual(images.tag("arch"), before)
        for _, files in images.IMAGES.values():
            for file in files:
                self.assertTrue((images.ROOT / file).is_file(), file)

    def test_changes_of_the_containers_are_tried(self):
        workflow = (images.ROOT / ".github/workflows/images.yml").read_text()
        own = {file for _, files in images.IMAGES.values() for file in files if file.startswith("tools/")}
        for file in own:
            self.assertIn(f"- {file}\n", workflow)

    def test_no_answer_means_none(self):
        with mock.patch("urllib.request.urlopen", side_effect=OSError("down")):
            self.assertEqual(images.published(images.IMAGES), set())
