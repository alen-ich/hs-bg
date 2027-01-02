"""Refresh both static download pages from the latest published release."""
import json
from pathlib import Path
import re
import subprocess
import tempfile

from windows_release import api, REPO, INSTALLER, PREVIEWS, sha

TAG = r"v[0-9]+\.[0-9]+\.[0-9]+"


def migrate_links(text):
    # The Pages checkout lives on a separate branch. Its client compares asset URLs exactly.
    return (text.replace("github.com/alen-ich/rollbert", f"github.com/{REPO}")
            .replace("api.github.com/repos/alen-ich/rollbert", f"api.github.com/repos/{REPO}")
            .replace("alen-ich.github.io", "imdemur.github.io"))


def replace(text, pattern, value, count):
    result, n = re.subn(pattern, lambda _: value, text)
    if n != count:
        raise ValueError(f"Unexpected page markup for {pattern}: {n} matches")
    return result


def asset(release, name):
    item, = [a for a in release["assets"] if a["name"] == name]
    url = f"https://github.com/{REPO}/releases/download/{release['tag_name']}/{name}"
    if (item["state"] != "uploaded" or item["browser_download_url"] != url
            or not re.fullmatch(r"sha256:[a-f0-9]{64}", item["digest"])
            or not 0 < item["size"] <= 96 * 1024**2):
        raise ValueError(f"Invalid release asset: {name}")
    return item


def layout_for(metadata, lang):
    layout = json.loads(metadata)[lang]
    w, h = layout["size"]
    if not all(type(v) is int and 0 < v <= 4096 for v in (w, h)):
        raise ValueError("Invalid preview size")
    checked = {"size": [w, h]}
    for key in ("build", "shop", "combat"):
        x, y, width, height = layout[key]
        if not (all(type(v) is int for v in layout[key])
                and 0 <= x < x + width <= w and 0 <= y < y + height <= h):
            raise ValueError("Invalid preview crop")
        checked[key] = layout[key]
    return json.dumps(checked, separators=(",", ":"))


def sync(root, release, files):
    tag = release["tag_name"]
    if release["draft"] or release["prerelease"] or not re.fullmatch(TAG, tag):
        raise ValueError("Expected a published stable release")
    installer = asset(release, INSTALLER.name)
    metadata = re.search(r"<!-- hsbg-preview-v1 (\{[^\r\n]+\}) -->", release["body"] or "")
    script = root / "site.js"
    changes = {script: migrate_links(script.read_text(encoding="utf-8")).encode()}
    for lang, page in (("ru", root / "index.html"), ("en", root / "en/index.html")):
        text = migrate_links(page.read_text(encoding="utf-8"))
        old = re.search(r'<span data-release-version>(' + TAG + ')', text)[1]
        if tuple(map(int, old[1:].split("."))) > tuple(map(int, tag[1:].split("."))):
            raise ValueError("Cannot downgrade the landing page")
        size = f"{installer['size'] / 1e6:.1f}".removesuffix(".0")
        size = size.replace(".", ",") + " МБ" if lang == "ru" else size + " MB"
        text = replace(text, r'(?<=/releases/download/)' + TAG + r'(?=/rollbert-setup\.exe")', tag, 3)
        text = replace(text, r'(?<=data-release-version>)' + TAG, tag, 2)
        text = replace(text, r'(?<=data-release-size>)[^<]+', size, 2)
        text = replace(text, r'(?<=id="hash">)[A-F0-9]{64}', installer["digest"][7:].upper(), 1)
        if metadata:
            name = PREVIEWS[lang].name
            data = (files / name).read_bytes()
            item = asset(release, name)
            if (item["size"] != len(data) or len(data) > 2_000_000 or not data.startswith(b"\xff\xd8")
                    or "sha256:" + sha(data) != item["digest"]):
                raise ValueError(f"Invalid preview: {name}")
            changes[root / "assets" / name] = data
            text = replace(text, r"(?<=data-layout=')[^']+", layout_for(metadata[1], lang), 1)
            text = replace(text, r'(?<=' + re.escape(name) + r'\?v=)' + TAG, tag, 5)
            text = replace(text, r'(?<=id="preview-version">)' + TAG, tag, 1)
        changes[page] = text.encode()
    for path, data in changes.items():
        path.write_bytes(data)


if __name__ == "__main__":
    release = api("releases/latest")
    with tempfile.TemporaryDirectory() as tmp:
        if "<!-- hsbg-preview-v1 " in (release["body"] or ""):
            subprocess.run(["gh", "release", "download", release["tag_name"], "--repo", REPO,
                            "--pattern", "overlay-preview*.jpg", "--dir", tmp], check=True)
        sync(Path("landing"), release, Path(tmp))
