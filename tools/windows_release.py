"""Build Windows packages on a clean Actions runner and publish only from main."""
import hashlib
import io
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
from urllib.request import urlopen
from zipfile import ZipFile, ZIP_DEFLATED

REPO = "alen-ich/rollbert"
ZIP = Path("target/HS-BG-Overlay-Windows-x64.zip")
INSTALLER = Path("target/rollbert-setup.exe")
LEGACY_INSTALLER = Path("target/HS-BG-Setup.exe")
PREVIEWS = {"ru": Path("target/overlay-preview.jpg"), "en": Path("target/overlay-preview-en.jpg")}
CATALOGUE = "bg-names-258741.json"
CATALOGUE_SHA = "5c2ad763a29f4d9efe92d6eefd434b53251df5720c96928274b08b3101dd1acc"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def stamp_version(run):
    manifest = Path("Cargo.toml")
    lock = Path("Cargo.lock")
    toml = manifest.read_text(encoding="utf-8")
    locked = lock.read_text(encoding="utf-8")
    base = re.search(r'^version = "(\d+\.\d+\.\d+)"$', toml, re.M)[1]
    prefix, patch = base.rsplit(".", 1)
    version = f"{prefix}.{int(patch) + run}"
    old = f'version = "{base}"'
    new = f'version = "{version}"'
    key = 'name = "hs-bg-overlay"\n'
    if locked.count(key + old) != 1:
        raise ValueError("Unexpected Cargo.lock package version")
    manifest.write_text(toml.replace(old, new, 1), encoding="utf-8")
    lock.write_text(locked.replace(key + old, key + new), encoding="utf-8")
    return version


def verify(path, version):
    if not 0 < path.stat().st_size <= 96 * 1024**2:
        raise ValueError("ZIP outside the launcher's size limit")
    with ZipFile(path) as package:
        names = ["Setup.exe", "hs-bg-overlay.exe", "release.txt", CATALOGUE]
        if sorted(package.namelist()) != sorted(names):
            raise ValueError("Unexpected ZIP contents")
        number, stamp, build, app_hash, db_hash = package.read("release.txt").decode("ascii").strip().split("|")
        if number != version or not stamp.isdecimal() or f"bg-names-{build}.json" != CATALOGUE:
            raise ValueError("Unexpected release manifest")
        app = package.read("hs-bg-overlay.exe")
        if not app.startswith(b"MZ") or not package.read("Setup.exe").startswith(b"MZ"):
            raise ValueError("Invalid Windows executable")
        if sha(app) != app_hash.lower() or sha(package.read(CATALOGUE)) != db_hash.lower():
            raise ValueError("Package checksum mismatch")


def preview_digest():
    hashes = []
    for path in PREVIEWS.values():
        data = path.read_bytes()
        if not (data.startswith(b"\xff\xd8") and data.endswith(b"\xff\xd9") and len(data) <= 2_000_000):
            raise ValueError(f"Invalid screenshot: {path}")
        hashes.extend([sha(data), sha(path.with_suffix(".json").read_bytes())])
    return sha("".join(hashes).encode("ascii"))


def render_previews(catalogue):
    env = dict(os.environ, HS_BG_TEST_NAMES=str(catalogue.resolve()),
               HS_BG_TEST_PORTRAITS=str(Path("target/preview-portraits").resolve()))
    subprocess.run(["cargo", "test", "--locked", "--release", "--target-dir", "target/package",
                    "native_markers::preview::export_overlay_preview", "--", "--ignored", "--exact"],
                   env=env, timeout=150, check=True)
    return preview_digest()


def build():
    version = stamp_version(int(os.environ["GITHUB_RUN_NUMBER"]))
    print(f"Building v{version}", flush=True)
    # Only extract the pinned card catalogue. Never reuse or run a previous client.
    with urlopen(f"https://github.com/{REPO}/releases/download/v0.4.1/{ZIP.name}", timeout=60) as response:
        with ZipFile(io.BytesIO(response.read(16 * 1024**2))) as baseline:
            cards = baseline.read(CATALOGUE)
    if sha(cards) != CATALOGUE_SHA:
        raise ValueError("Unexpected card catalogue")
    ZIP.parent.mkdir(exist_ok=True)
    catalogue = ZIP.parent / CATALOGUE
    catalogue.write_bytes(cards)
    subprocess.run(["cargo", "test", "--locked", "--release", "--target-dir", "target/package"], check=True)
    subprocess.run(["pwsh", "-NoProfile", "-File", "tools/publish.ps1",
                    "-Catalogue", str(catalogue.resolve()), "-BuildNumber", os.environ["GITHUB_RUN_NUMBER"]], check=True)
    with ZipFile(ZIP, "w", ZIP_DEFLATED) as archive:
        for name in ("Setup.exe", "hs-bg-overlay.exe", "release.txt", CATALOGUE):
            archive.write(Path("target/dist/current") / name, name)
    verify(ZIP, version)
    shutil.copyfile(Path("target/dist/standalone") / INSTALLER.name, INSTALLER)
    if not 0 < INSTALLER.stat().st_size <= 96 * 1024**2:
        raise ValueError("Installer outside the client download limit")
    try:
        previews = render_previews(catalogue)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        if os.environ.get("GITHUB_EVENT_NAME") != "push":
            raise
        print(f"::warning::Publishing without screenshots. {error}")
        previews = ""
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
        print(f"tag=v{version}", f"sha256={sha(ZIP.read_bytes())}", sep="\n", file=out)
        print(f"installer_sha256={sha(INSTALLER.read_bytes())}", file=out)
        print(f"previews={previews}", file=out)


def api(endpoint, **fields):
    command = ["gh", "api", f"repos/{REPO}/{endpoint}"]
    if endpoint.startswith("releases?"):
        command.extend(["--paginate", "--slurp"])
    if fields:
        command.extend(["--method", "POST" if endpoint == "releases" else "PATCH", "--input", "-"])
    result = subprocess.run(command, input=json.dumps(fields) if fields else None,
                            capture_output=True, text=True, encoding="utf-8")
    if result.returncode:
        raise RuntimeError(result.stderr)
    return json.loads(result.stdout)


def publish(tag, commit, digest, installer_digest, previews=""):
    if not re.fullmatch(r"v\d+\.\d+\.\d+", tag) or sha(ZIP.read_bytes()) != digest:
        raise ValueError("Unexpected tag or artifact")
    verify(ZIP, tag[1:])
    if sha(INSTALLER.read_bytes()) != installer_digest:
        raise ValueError("Installer checksum mismatch")
    # Installed 0.4.x clients request the old filename. Both assets must be byte-identical.
    shutil.copyfile(INSTALLER, LEGACY_INSTALLER)
    files = [INSTALLER, LEGACY_INSTALLER, ZIP]
    layout = {}
    if previews:
        if preview_digest() != previews:
            raise ValueError("Screenshot checksum mismatch")
        files.extend(PREVIEWS.values())
        layout = {lang: json.loads(path.with_suffix(".json").read_text(encoding="utf-8"))
                  for lang, path in PREVIEWS.items()}
    releases = [r for page in api("releases?per_page=100") for r in page]
    existing = next((r for r in releases if r["tag_name"] == tag), None)
    if existing:
        if existing["target_commitish"] != commit or existing["prerelease"]:
            raise ValueError("Release tag already in use")
        if not existing["draft"]:
            print(f"{tag} already published for {commit}")
            return
    else:
        existing = api("releases", tag_name=tag, target_commitish=commit, draft=True,
                       name=f"Rollbert {tag[1:]}",
                       body=f"Windows x64 · [Скачать / Download rollbert-setup.exe](https://github.com/{REPO}/releases/download/{tag}/{INSTALLER.name}) · "
                            "[Установка / Installation](https://alen-ich.github.io/rollbert/#install)\n\n"
                            "Мастер установки для Windows с выбором папки и ярлыков. "
                            "При удалении можно отдельно сохранить настройки и историю матчей. "
                            "В настройках выберите, сворачивать ли окно в трей с уведомлением или полностью закрывать Rollbert. "
                            "На вкладке «Матч» можно включить Power.log. Исправлены названия карт и подсказки в закреплённой сборке.\n\n"
                            "Choose a folder and shortcuts in the Windows installer. The uninstaller lets you keep settings and match history independently. "
                            "Choose whether closing the window hides Rollbert in the tray with a notification or quits the app. "
                            "Enable Power.log from Match. Pinned builds now show card names and hover previews.\n\n"
                            f"Commit: {commit}")
    subprocess.run(["gh", "release", "upload", tag, *map(str, files), "--repo", REPO, "--clobber"], check=True)
    endpoint = f"releases/{existing['id']}"
    uploaded = api(endpoint)
    for path in files:
        assets = [a for a in uploaded["assets"] if a["name"] == path.name]
        if (not uploaded["draft"] or len(assets) != 1 or assets[0]["state"] != "uploaded"
                or assets[0]["size"] != path.stat().st_size
                or assets[0]["digest"] != "sha256:" + sha(path.read_bytes())):
            raise ValueError(f"GitHub asset verification failed: {path}")
    # Parallel Windows jobs can finish out of order. Publication is serialized.
    versions = [tuple(map(int, r["tag_name"].lstrip("v").split("."))) for r in releases
                if not r["draft"] and not r["prerelease"] and re.fullmatch(r"v?\d+\.\d+\.\d+", r["tag_name"])]
    latest = tuple(map(int, tag[1:].split("."))) > max(versions, default=())
    # The landing page already fetches this release. Keep layout data beside the matching images.
    fields = {}
    if layout:
        fields["body"] = uploaded["body"] + "\n\n<!-- hsbg-preview-v1 " + json.dumps(layout) + " -->"
    result = api(endpoint, draft=False, make_latest="true" if latest else "false", **fields)
    print(result["html_url"])


if __name__ == "__main__":
    if os.environ.get("GITHUB_ACTIONS") != "true":
        sys.exit("Run this script only in a disposable GitHub Actions checkout.")
    if sys.argv[1:] == ["build"]:
        build()
    elif (sys.argv[1:] == ["publish"] and os.environ["GITHUB_EVENT_NAME"] == "push"
          and os.environ["GITHUB_REF"] == "refs/heads/main" and os.environ["GITHUB_REPOSITORY"] == REPO):
        publish(os.environ["RELEASE_TAG"], os.environ["GITHUB_SHA"], os.environ["RELEASE_SHA256"],
                os.environ["INSTALLER_SHA256"], os.environ["PREVIEW_SHA256"])
    else:
        sys.exit("Unexpected command or event")
