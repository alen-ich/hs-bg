import json
from pathlib import Path
import tempfile
import unittest

from sync_landing import sync, INSTALLER, PREVIEWS, REPO, sha


class LandingTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        (self.root / "en").mkdir()
        (self.root / "assets").mkdir()
        self.ru = self.root / "index.html"
        self.en = self.root / "en/index.html"
        self.script = self.root / "site.js"
        self.script.write_text("https://api.github.com/repos/alen-ich/rollbert/releases/latest\n"
                               "https://github.com/alen-ich/rollbert/releases/download/")
        self.release = dict(tag_name="v0.4.50", draft=False, prerelease=False, body="", assets=[])
        self.add_asset(INSTALLER.name, b"x" * 1_200_000)
        for lang, page in (("ru", self.ru), ("en", self.en)):
            page.write_text(
                'https://github.com/alen-ich/rollbert/releases/download/v0.4.49/rollbert-setup.exe"' * 3
                + 'https://alen-ich.github.io/rollbert/ https%3A%2F%2Falen-ich.github.io%2Frollbert%2F'
                + '<span data-release-version>v0.4.49</span><span data-release-size>1</span>' * 2
                + '<code id="hash">' + 'A' * 64 + '</code>'
                + """<section data-layout='{}'><span id="preview-version">v0.4.49</span>"""
                + (PREVIEWS[lang].name + '?v=v0.4.49 ') * 5, encoding="utf-8")

    def add_asset(self, name, data):
        url = f"https://github.com/{REPO}/releases/download/v0.4.50/{name}"
        self.release["assets"].append(dict(name=name, state="uploaded", browser_download_url=url,
                                           digest="sha256:" + sha(data), size=len(data)))

    def test_keep_existing_previews_without_metadata(self):
        sync(self.root, self.release, self.root)
        first = self.ru.read_bytes()
        self.assertIn("1,2 МБ", first.decode())
        self.assertIn("1.2 MB", self.en.read_text(encoding="utf-8"))
        self.assertIn("overlay-preview.jpg?v=v0.4.49", first.decode())
        self.assertEqual(first.count(b"v0.4.50"), 5)
        sync(self.root, self.release, self.root)
        self.assertEqual(first, self.ru.read_bytes())

    def test_move_static_downloads_and_live_release_lookup_together(self):
        sync(self.root, self.release, self.root)
        for page in (self.ru, self.en):
            text = page.read_text(encoding="utf-8")
            self.assertEqual(text.count(self.release["assets"][0]["browser_download_url"]), 3)
            self.assertEqual(text.count("imdemur.github.io"), 2)
        self.assertEqual(self.script.read_text().splitlines(), [
            "https://api.github.com/repos/imdemur/rollbert/releases/latest",
            "https://github.com/imdemur/rollbert/releases/download/",
        ])

    def test_validate_both_previews_before_writing(self):
        layout = dict(size=[20, 20], build=[1, 1, 5, 5], shop=[2, 2, 6, 6], combat=[0, 0, 7, 7])
        self.release["body"] = "<!-- hsbg-preview-v1 " + json.dumps(dict(ru=layout, en=layout)) + " -->"
        for path in PREVIEWS.values():
            self.add_asset(path.name, b"\xff\xd8ok")
            (self.root / path.name).write_bytes(b"\xff\xd8ok")
        english = self.root / PREVIEWS["en"].name
        english.write_bytes(b"\xff\xd8no")
        before = self.ru.read_bytes()
        with self.assertRaisesRegex(ValueError, "Invalid preview"):
            sync(self.root, self.release, self.root)
        self.assertEqual(before, self.ru.read_bytes())
        self.assertFalse(list((self.root / "assets").iterdir()))
        english.write_bytes(b"\xff\xd8ok")
        sync(self.root, self.release, self.root)
        self.assertNotIn(b"v0.4.49", self.en.read_bytes())
        self.assertEqual(len(list((self.root / "assets").iterdir())), 2)

    def test_refuse_downgrade(self):
        self.en.write_bytes(self.en.read_bytes().replace(b"v0.4.49", b"v0.4.100"))
        with self.assertRaisesRegex(ValueError, "downgrade"):
            sync(self.root, self.release, self.root)
