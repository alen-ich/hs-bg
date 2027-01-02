import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import windows_release as release


class ReleaseTargetTests(unittest.TestCase):
    def test_clients_use_the_publisher_repository(self):
        root = Path(__file__).resolve().parents[1]
        for source in ("src/updates.rs", "tools/GitHubUpdate.cs"):
            with self.subTest(source=source):
                self.assertIn(f'"{release.REPO}"', (root / source).read_text(encoding="utf-8"))
        if os.environ.get("GITHUB_REPOSITORY_ID") == "1517738484":
            self.assertEqual(os.environ["GITHUB_REPOSITORY"], release.REPO)


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.addCleanup(os.chdir, os.getcwd())
        os.chdir(tmp.name)
        self.enterContext(patch.dict(os.environ, GITHUB_RUN_NUMBER="8"))
        Path("Cargo.toml").write_text('[package]\nversion = "0.4.1"\n')
        release.INSTALLER.parent.mkdir()
        release.INSTALLER.write_bytes(b"MZinstaller")
        self.installer_digest = release.sha(release.INSTALLER.read_bytes())
        self.installer = {"name": release.INSTALLER.name, "state": "uploaded",
                          "size": release.INSTALLER.stat().st_size, "digest": "sha256:" + self.installer_digest}
        self.run = self.enterContext(patch.object(release.subprocess, "run"))
        self.api = self.enterContext(patch.object(release, "api"))

    def test_stamps_only_client(self):
        Path("Cargo.toml").write_text('[package]\nversion = "0.4.1"\n')
        Path("Cargo.lock").write_text('name = "other"\nversion = "0.4.1"\nname = "hs-bg-overlay"\nversion = "0.4.1"\n')
        self.assertEqual(release.stamp_version(8), "0.4.9")
        self.assertEqual(Path("Cargo.lock").read_text(), 'name = "other"\nversion = "0.4.1"\nname = "hs-bg-overlay"\nversion = "0.4.9"\n')

    def publish_after(self, tag):
        previous = {"tag_name": tag, "draft": False, "prerelease": False}
        self.api.side_effect = [[[previous]], {"id": 45}, {"draft": True, "assets": [self.installer]},
                                {"html_url": "test"}]
        release.publish("v0.4.9", "build-sha", self.installer_digest)

    def test_new_latest(self):
        self.publish_after("v0.4.8")
        self.assertIn(str(release.INSTALLER), self.run.call_args.args[0])
        self.assertEqual(release.INSTALLER.name, "rollbert-setup.exe")
        self.assertEqual(self.run.call_args.args[0][4:-3], [str(release.INSTALLER)])
        self.assertEqual(list(release.INSTALLER.parent.iterdir()), [release.INSTALLER])
        self.api.assert_called_with("releases/45", draft=False, make_latest="true")

    def test_out_of_order(self):
        self.publish_after("v0.4.10")
        self.api.assert_called_with("releases/45", draft=False, make_latest="false")

    def test_extra_packages_block_publication_of_a_retried_draft(self):
        for name in ("HS-BG-Setup.exe", "HS-BG-Overlay-Windows-x64.zip"):
            with self.subTest(name=name):
                draft = {"id": 45, "tag_name": "v0.4.9", "draft": True, "prerelease": False,
                         "target_commitish": "build-sha", "assets": [self.installer, {"name": name}]}
                self.api.side_effect = [[[draft]], draft]
                with self.assertRaisesRegex(ValueError, "unexpected release contents"):
                    release.publish("v0.4.9", "build-sha", self.installer_digest)
                self.api.assert_called_with("releases/45")

    def test_invalid_windows_file_stops_before_upload(self):
        release.INSTALLER.write_bytes(b"PKarchive")
        with self.assertRaisesRegex(ValueError, "Invalid Windows installer"):
            self.publish_after("v0.4.8")
        self.api.assert_not_called()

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
        assets = [self.installer]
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
        release.publish("v0.4.9", "build-sha", self.installer_digest, release.preview_digest())
        body = self.api.call_args.kwargs["body"]
        self.assertTrue(body.startswith("notes\n\n<!-- hsbg-preview-v1 "))
        for lang, path in release.PREVIEWS.items():
            self.assertIn(str(path), self.run.call_args.args[0])
            self.assertIn(f'"{lang}": {{"size": [1052, 410]}}', body)
        self.assertEqual(self.run.call_args.args[0][4:-3],
                         [str(release.INSTALLER), *map(str, release.PREVIEWS.values())])

    def test_missing_uploaded_preview_stays_draft(self):
        self.previews().pop()
        with self.assertRaisesRegex(ValueError, "asset verification"):
            release.publish("v0.4.9", "build-sha", self.installer_digest, release.preview_digest())
        self.api.assert_called_with("releases/45")

    def test_tampered_layout_stops_before_upload(self):
        self.previews()
        digest = release.preview_digest()
        release.PREVIEWS["ru"].with_suffix(".json").write_text("{}")
        with self.assertRaisesRegex(ValueError, "checksum mismatch"):
            release.publish("v0.4.9", "build-sha", self.installer_digest, digest)
        self.api.assert_not_called()

    def test_wrong_version_stops_before_upload(self):
        with self.assertRaises(ValueError):
            release.publish("v0.4.10", "build-sha", self.installer_digest)
        self.api.assert_not_called()

    def test_rerun_and_conflicting_commit(self):
        self.api.return_value = [[{"tag_name": "v0.4.9", "draft": False, "prerelease": False,
                                   "target_commitish": "build-sha"}]]
        release.publish("v0.4.9", "build-sha", self.installer_digest)
        with self.assertRaises(ValueError):
            release.publish("v0.4.9", "other-sha", self.installer_digest)
        self.run.assert_not_called()
