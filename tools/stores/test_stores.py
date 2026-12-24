"""Tests of stores.py with canned answers."""

import gzip
import io
import json
import tarfile
import unittest
from datetime import timedelta

import stores


def database(*folders):
    data = io.BytesIO()
    with tarfile.open(fileobj=data, mode="w:gz") as tar:
        for folder in folders:
            info = tarfile.TarInfo(folder)
            info.type = tarfile.DIRTYPE
            tar.addfile(info)
    return data.getvalue()


def answers(version):
    package = (
        f"Package: uti-daemon\nVersion: 9\n\nPackage: uti\nArchitecture: amd64\nVersion: {version}-1~ubuntu26.04.1\n"
    )
    return {
        "install.sh": b"#!/bin/bash",
        "uti.json": json.dumps({"version": version}).encode(),
        "api_3/package": json.dumps(
            {"builds": {"latest_succeeded": {"source_package": {"version": f"{version}-1"}}}}
        ).encode(),
        "api.launchpad.net": b"{}",
        "Packages.gz": gzip.compress(package.encode()),
        "home_noppomario_uti_Arch.db": database("uti-daemon-9-1", f"uti-{version}-1"),
        f"/uti/{version}/noppomario.uti.yaml": b"PackageIdentifier: noppomario.uti",
    }


class Stores(unittest.TestCase):
    def problems(self, pages, releases=(("1.2.3", 30), ("1.2.2", 60)), pending=frozenset()):
        def get(url):
            return next((body for part, body in pages.items() if part in url), None)

        return stores.problems(get, {version: timedelta(days=age) for version, age in releases}, pending)

    def test_all_have_the_release(self):
        self.assertEqual(self.problems(answers("1.2.3")), [])

    def test_an_old_version_counts_after_a_while(self):
        found = self.problems(answers("1.2.2"))
        self.assertEqual(len(found), 5, found)
        recent = (("1.2.3", 1), ("1.2.2", 60))
        self.assertEqual(self.problems(answers("1.2.2"), recent), [])

    def test_a_new_release_does_not_excuse_an_older_gap(self):
        recent = (("1.2.3", 1), ("1.2.2", 60))
        self.assertEqual(len(self.problems(answers("1.2.1"), recent)), 5)

    def test_a_missing_store(self):
        self.assertEqual(len(self.problems({})), len(stores.STORES))
        self.assertEqual(self.problems({}, pending=frozenset(stores.STORES)), [])

    def test_a_ppa_that_does_not_exist(self):
        def get(url):
            self.assertNotIn("launchpadcontent", url)

        self.assertIsNone(stores.ppa(get, []))

    def test_a_pending_store_that_has_uti(self):
        self.assertEqual(len(self.problems(answers("1.2.3"), pending=frozenset(["PPA"]))), 1)


if __name__ == "__main__":
    unittest.main()
