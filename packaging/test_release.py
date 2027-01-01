"""Offline checks for the release workflow. No GitHub credentials or live writes."""
import os
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import release


class GitHub:
    def __init__(self):
        self.latest = "v1.0.0"
        self.draft = None
        self.published = False
        self.corrupt = False
        self.commit = "a" * 40
        self.uploads = 0

    def __call__(self, method, route, body=None, *, upload=None, optional=False):
        if method == "GET":
            if route.startswith("/commits/"):
                return {"sha": self.commit}
            if route == "/releases/latest":
                return {"tag_name": self.latest}
            if route.startswith("/releases?"):
                return [self.draft] if self.draft else []
            if route == "/releases/42":
                return self.draft
        if method == "POST":
            if route == "/releases/generate-notes":
                return {"body": "Changes"}
            if route == "/releases":
                self.draft = dict(body, id=42, assets=[])
                return self.draft
            if route.startswith("/releases/42/assets?"):
                self.uploads += 1
                item = dict(name=upload.name, size=upload.stat().st_size,
                            digest="sha256:" + release.digest(upload), state="uploaded")
                if self.corrupt:
                    item["digest"] = "invalid"
                self.draft["assets"].append(item)
                return item
        if method == "PATCH" and route == "/releases/42":
            assert body == {"draft": False, "prerelease": False, "make_latest": "true"}
            assert len(self.draft["assets"]) == 3
            self.published = True
            self.draft.update(body, html_url="Simulated release")
            return self.draft
        raise AssertionError((method, route))


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        self.api = GitHub()
        self.env = patch.dict(os.environ, GITHUB_SHA=self.api.commit,
                              GITHUB_REPOSITORY=release.REPO, GITHUB_EVENT_NAME="push",
                              GITHUB_REF="refs/tags/v1.0.1")
        self.env.start()
        self.addCleanup(self.env.stop)
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        (self.root / "Cargo.toml").write_text('[package]\nversion="1.0.1"')
        (self.root / "Cargo.lock").write_text('[[package]]\nname="gamevault"\nversion="1.0.1"')
        self.files = {}
        for name in ("GameVault-1.0.1-x64.exe", "GameVault-1.0.1-x64.msi", release.SUMS):
            path = self.root / name
            path.write_bytes(name.encode())
            self.files[path] = release.digest(path)

    def publish(self):
        release.publish("1.0.1", self.files, self.api)

    def test_version_gate(self):
        self.assertEqual(release.version(self.root), "1.0.1")
        for invalid in ("01.0.0", "1.2", "1.2.3-beta", "1.256.2", "2.0.65536"):
            with self.assertRaises(ValueError):
                release.version_tuple(invalid)
        os.environ["GITHUB_REF"] = "refs/tags/v1.0.2"
        with self.assertRaises(ValueError):
            release.version(self.root)
        os.environ["GITHUB_EVENT_NAME"] = "workflow_dispatch"
        with self.assertRaises(ValueError):
            self.publish()
        (self.root / "Cargo.lock").write_text('[[package]]\nname="gamevault"\nversion="1.0.0"')
        with self.assertRaises(ValueError):
            release.version(self.root)

    def test_publish_once(self):
        self.publish()
        self.assertTrue(self.api.published)
        with self.assertRaises(ValueError):
            self.publish()
        self.assertEqual(self.api.uploads, 3)

    def test_mismatch_keeps_draft(self):
        self.api.corrupt = True
        with self.assertRaises(ValueError):
            self.publish()
        self.assertTrue(self.api.draft["draft"])
        self.assertFalse(self.api.published)

    def test_resumes_only_matching_draft(self):
        self.api.draft = dict(id=42, tag_name="v1.0.1", body="Manual notes", draft=True,
                              target_commitish=self.api.commit, prerelease=False, assets=[])
        with self.assertRaises(ValueError):
            self.publish()
        self.api.draft["body"] = release.MARKER
        first = next(iter(self.files))
        self.api.draft["assets"].append(dict(name=first.name, state="uploaded",
            size=first.stat().st_size, digest="sha256:" + self.files[first]))
        self.publish()
        self.assertEqual(self.api.uploads, 2)

    def test_never_downgrade_or_use_moved_tag(self):
        self.api.latest = "v1.0.2"
        with self.assertRaises(ValueError):
            self.publish()
        self.api.latest = "v1.0.0"
        self.api.commit = "b" * 40
        with self.assertRaises(ValueError):
            self.publish()
        self.assertIsNone(self.api.draft)
