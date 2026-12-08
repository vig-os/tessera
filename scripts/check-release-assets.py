#!/usr/bin/env python3
"""Require the complete, exact GitHub Release asset inventory (JSON from gh release view)."""

import argparse
import json
import os
from pathlib import Path
import subprocess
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


def release_tag(plan_json):
    """Require a valid release plan before querying GitHub; never guess a tag."""
    if not plan_json.strip():
        raise ValueError("release plan is empty")
    try:
        plan = json.loads(plan_json)
    except json.JSONDecodeError as error:
        raise ValueError(f"release plan is invalid JSON: {error}") from error
    tag = plan.get("announcement_tag") if isinstance(plan, dict) else None
    if not isinstance(tag, str) or not tag.strip() or tag.startswith("-"):
        raise ValueError("release plan requires a nonempty announcement_tag string")
    return tag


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


class ReleasePlanTest(unittest.TestCase):
    """Exercise the workflow entry point with the unedited alpha.8 dist manifest.

    Captured with: gh release download v0.1.0-alpha.8 --pattern dist-manifest.json
    The plan fixture is that published asset, renamed release-alpha8-plan.json.
    """

    def invoke(self, plan, version=8):
        return subprocess.run(
            [
                sys.executable,
                str(Path(__file__).resolve()),
                "--verify-plan",
                str(ROOT / f"tests/fixtures/release-alpha{version}-assets.json"),
            ],
            env={**os.environ, "RELEASE_PLAN": plan},
            capture_output=True,
            text=True,
            check=False,
        )

    def test_historical_plan(self):
        plan = (ROOT / "tests/fixtures/release-alpha8-plan.json").read_text()
        self.assertEqual(release_tag(plan), "v0.1.0-alpha.8")
        result = self.invoke(plan)
        self.assertEqual(result.returncode, 0, result.stderr)
        result = self.invoke(plan, 9)
        self.assertEqual(result.returncode, 1)
        self.assertIn("missing release assets: dist-manifest.json", result.stderr)

    def test_workflow_plan_is_safe_on_pull_requests(self):
        workflow = (
            ROOT.parent / ".github/workflows/check-release-assets.yml"
        ).read_text()
        self.assertNotIn("fromJson(", workflow)
        self.assertIn("RELEASE_PLAN: ${{ inputs.plan }}", workflow)
        self.assertIn("python3 scripts/check-release-assets.py --verify-plan", workflow)

    def test_invalid_plans(self):
        for plan in (
            "",
            " ",
            "{",
            "null",
            "[]",
            "{}",
            '{"announcement_tag": null}',
            '{"announcement_tag": 8}',
            '{"announcement_tag": " "}',
            '{"announcement_tag": "--help"}',
        ):
            with self.subTest(plan=plan):
                result = self.invoke(plan)
                self.assertEqual(result.returncode, 1)
                self.assertIn("release plan", result.stderr)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("release_json", nargs="?", type=Path)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument(
        "--verify-plan",
        action="store_true",
        help="require RELEASE_PLAN JSON; fetch its release assets unless release_json is supplied",
    )
    args = parser.parse_args()
    if args.self_test:
        suite = unittest.defaultTestLoader.loadTestsFromModule(sys.modules[__name__])
        return 0 if unittest.TextTestRunner().run(suite).wasSuccessful() else 1
    if args.verify_plan:
        try:
            tag = release_tag(os.environ.get("RELEASE_PLAN", ""))
        except ValueError as error:
            sys.stderr.write(f"{error}\n")
            return 1
        if args.release_json is None:
            result = subprocess.run(
                ["gh", "release", "view", tag, "--json", "assets"],
                capture_output=True,
                text=True,
                check=True,
            )
            release = json.loads(result.stdout)
        else:
            release = json.loads(args.release_json.read_text())
    elif args.release_json is None:
        parser.error("release_json is required unless --self-test is set")
    else:
        release = json.loads(args.release_json.read_text())
    missing, unexpected, duplicates = check(release)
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
