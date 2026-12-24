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
        "Packages.gz": gzip.compress(package.encode()),
        "home_noppomario_uti_Arch.db": database("uti-daemon-9-1", f"uti-{version}-1"),
        f"/uti/{version}/noppomario.uti.yaml": b"PackageIdentifier: noppomario.uti",
    }


class Stores(unittest.TestCase):
    def problems(self, pages, age=30, pending=frozenset()):
        def get(url):
            return next((body for part, body in pages.items() if part in url), None)

        return stores.problems(get, "1.2.3", timedelta(days=age), pending)

    def test_all_have_the_release(self):
        self.assertEqual(self.problems(answers("1.2.3")), [])

    def test_an_old_version_counts_after_a_while(self):
        found = self.problems(answers("1.2.2") | {"install.sh": b"x"})
        self.assertEqual(len(found), 5, found)
        self.assertEqual(self.problems(answers("1.2.2"), age=1), [])

    def test_a_missing_store(self):
        self.assertEqual(len(self.problems({})), len(stores.STORES))
        self.assertEqual(self.problems({}, pending=frozenset(stores.STORES)), [])

    def test_a_pending_store_that_has_uti(self):
        self.assertEqual(len(self.problems(answers("1.2.3"), pending=frozenset(["PPA"]))), 1)


if __name__ == "__main__":
    unittest.main()
