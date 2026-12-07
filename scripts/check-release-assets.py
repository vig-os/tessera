#!/usr/bin/env python3
"""Require the complete, exact GitHub Release asset inventory (JSON from gh release view)."""

import argparse
import json
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parent


def check(release):
    """Return missing, unexpected and duplicate asset names; never accept a count alone."""
    expected = set((ROOT / "release-assets.txt").read_text().splitlines())
    if "dist-manifest.json" not in expected:
        raise ValueError("expected asset inventory must include dist-manifest.json")
    names = [asset["name"] for asset in release["assets"]]
    actual = set(names)
    return (
        expected - actual,
        actual - expected,
        {name for name in names if names.count(name) > 1},
    )


class ReleaseAssetsTest(unittest.TestCase):
    """Historical inventories captured with gh release view --json assets (#1151)."""

    def fixture(self, version):
        return json.loads(
            (ROOT / f"tests/fixtures/release-alpha{version}-assets.json").read_text()
        )

    def test_alpha8(self):
        self.assertEqual(check(self.fixture(8)), (set(), set(), set()))

    def test_alpha9(self):
        self.assertEqual(check(self.fixture(9)), ({"dist-manifest.json"}, set(), set()))

    def test_same_count_wrong_name(self):
        release = self.fixture(8)
        release["assets"][0]["name"] = "wrong.json"
        self.assertEqual(
            check(release), ({"dist-manifest.json"}, {"wrong.json"}, set())
        )

    def test_duplicate(self):
        release = self.fixture(8)
        release["assets"].append({"name": "dist-manifest.json"})
        self.assertEqual(check(release), (set(), set(), {"dist-manifest.json"}))

    def test_each_asset_required(self):
        release = self.fixture(8)
        for asset in release["assets"]:
            with self.subTest(name=asset["name"]):
                reduced = {"assets": [x for x in release["assets"] if x != asset]}
                self.assertEqual(check(reduced), ({asset["name"]}, set(), set()))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("release_json", nargs="?", type=Path)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(ReleaseAssetsTest)
        return 0 if unittest.TextTestRunner().run(suite).wasSuccessful() else 1
    if args.release_json is None:
        parser.error("release_json is required unless --self-test is set")
    missing, unexpected, duplicates = check(json.loads(args.release_json.read_text()))
    for label, names in (
        ("missing", missing),
        ("unexpected", unexpected),
        ("duplicate", duplicates),
    ):
        if names:
            sys.stderr.write(f"{label} release assets: {', '.join(sorted(names))}\n")
    return int(bool(missing or unexpected or duplicates))


if __name__ == "__main__":
    sys.exit(main())
