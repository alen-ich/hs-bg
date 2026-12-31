import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile

import windows_release as release


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.addCleanup(os.chdir, os.getcwd())
        os.chdir(tmp.name)
        release.ZIP.parent.mkdir()
        app = b"MZclient"
        cards = b"[]"
        with ZipFile(release.ZIP, "w") as archive:
            archive.writestr("Setup.exe", b"MZsetup")
            archive.writestr("hs-bg-overlay.exe", app)
            archive.writestr(release.CATALOGUE, cards)
            archive.writestr("release.txt", f"0.4.9|1|258741|{release.sha(app)}|{release.sha(cards)}")
        self.digest = release.sha(release.ZIP.read_bytes())
        self.upload = {"name": release.ZIP.name, "state": "uploaded",
                       "size": release.ZIP.stat().st_size, "digest": "sha256:" + self.digest}
        release.INSTALLER.write_bytes(b"MZinstaller")
        self.installer_digest = release.sha(release.INSTALLER.read_bytes())
        self.installer = {"name": release.INSTALLER.name, "state": "uploaded",
                          "size": release.INSTALLER.stat().st_size, "digest": "sha256:" + self.installer_digest}
        self.legacy = dict(self.installer, name=release.LEGACY_INSTALLER.name)
        self.run = self.enterContext(patch.object(release.subprocess, "run"))
        self.api = self.enterContext(patch.object(release, "api"))

    def test_stamps_only_client(self):
        Path("Cargo.toml").write_text('[package]\nversion = "0.4.1"\n')
        Path("Cargo.lock").write_text('name = "other"\nversion = "0.4.1"\nname = "hs-bg-overlay"\nversion = "0.4.1"\n')
        self.assertEqual(release.stamp_version(8), "0.4.9")
        self.assertEqual(Path("Cargo.lock").read_text(), 'name = "other"\nversion = "0.4.1"\nname = "hs-bg-overlay"\nversion = "0.4.9"\n')

    def publish_after(self, tag):
        previous = {"tag_name": tag, "draft": False, "prerelease": False}
        self.api.side_effect = [[[previous]], {"id": 45}, {"draft": True, "assets": [self.upload, self.installer, self.legacy]},
                                {"html_url": "test"}]
        release.publish("v0.4.9", "build-sha", self.digest, self.installer_digest)

    def test_new_latest(self):
        self.publish_after("v0.4.8")
        self.assertIn(str(release.INSTALLER), self.run.call_args.args[0])
        self.assertEqual(release.INSTALLER.name, "rollbert-setup.exe")
        self.assertEqual(release.INSTALLER.read_bytes(), release.LEGACY_INSTALLER.read_bytes())
        self.api.assert_called_with("releases/45", draft=False, make_latest="true")

    def test_out_of_order(self):
        self.publish_after("v0.4.10")
        self.api.assert_called_with("releases/45", draft=False, make_latest="false")

    def test_bad_upload_stays_draft(self):
        self.upload["digest"] = "wrong"
        with self.assertRaises(ValueError):
            self.publish_after("v0.4.1")
        self.api.assert_called_with("releases/45")

    def test_tampered_installer_stops_before_upload(self):
        release.INSTALLER.write_bytes(b"MZchanged")
        with self.assertRaisesRegex(ValueError, "Installer checksum"):
            self.publish_after("v0.4.8")
        self.api.assert_not_called()

    def test_bad_installer_upload_stays_draft(self):
        self.installer["digest"] = "wrong"
        with self.assertRaisesRegex(ValueError, "asset verification"):
            self.publish_after("v0.4.8")
        self.api.assert_called_with("releases/45")

    def previews(self):
        assets = [self.upload, self.installer, self.legacy]
        for lang, path in release.PREVIEWS.items():
            data = b"\xff\xd8" + lang.encode() + b"\xff\xd9"
            path.write_bytes(data)
            path.with_suffix(".json").write_text('{"size":[1052,410]}')
            assets.append({"name": path.name, "state": "uploaded", "size": len(data),
                           "digest": "sha256:" + release.sha(data)})
        self.api.side_effect = [[[]], {"id": 45}, {"draft": True, "body": "notes", "assets": assets},
                                {"html_url": "test"}]
        return assets

    def test_localized_previews_attached_to_release_only(self):
        self.previews()
        release.publish("v0.4.9", "build-sha", self.digest, self.installer_digest, release.preview_digest())
        body = self.api.call_args.kwargs["body"]
        self.assertTrue(body.startswith("notes\n\n<!-- hsbg-preview-v1 "))
        for lang, path in release.PREVIEWS.items():
            self.assertIn(str(path), self.run.call_args.args[0])
            self.assertIn(f'"{lang}": {{"size": [1052, 410]}}', body)
        self.assertEqual(release.sha(release.ZIP.read_bytes()), self.digest)

    def test_missing_uploaded_preview_stays_draft(self):
        self.previews().pop()
        with self.assertRaisesRegex(ValueError, "asset verification"):
            release.publish("v0.4.9", "build-sha", self.digest, self.installer_digest, release.preview_digest())
        self.api.assert_called_with("releases/45")

    def test_tampered_layout_stops_before_upload(self):
        self.previews()
        digest = release.preview_digest()
        release.PREVIEWS["ru"].with_suffix(".json").write_text("{}")
        with self.assertRaisesRegex(ValueError, "checksum mismatch"):
            release.publish("v0.4.9", "build-sha", self.digest, self.installer_digest, digest)
        self.api.assert_not_called()

    def test_wrong_version_stops_before_upload(self):
        with self.assertRaises(ValueError):
            release.publish("v0.4.10", "build-sha", self.digest, self.installer_digest)
        self.api.assert_not_called()

    def test_rerun_and_conflicting_commit(self):
        self.api.return_value = [[{"tag_name": "v0.4.9", "draft": False, "prerelease": False,
                                   "target_commitish": "build-sha"}]]
        release.publish("v0.4.9", "build-sha", self.digest, self.installer_digest)
        with self.assertRaises(ValueError):
            release.publish("v0.4.9", "other-sha", self.digest, self.installer_digest)
        self.run.assert_not_called()
