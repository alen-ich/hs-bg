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
from zipfile import ZipFile

REPO = "alen-ich/rollbert"
INSTALLER = Path("target/rollbert-setup.exe")
CATALOGUE_SOURCE = f"https://github.com/{REPO}/releases/download/v0.4.1/HS-BG-Overlay-Windows-x64.zip"
PREVIEWS = {"ru": Path("target/overlay-preview.jpg"), "en": Path("target/overlay-preview-en.jpg")}
CATALOGUE = "bg-names-258741.json"
CATALOGUE_SHA = "5c2ad763a29f4d9efe92d6eefd434b53251df5720c96928274b08b3101dd1acc"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def release_version(run):
    toml = Path("Cargo.toml").read_text(encoding="utf-8")
    base = re.search(r'^version = "(\d+\.\d+\.\d+)"$', toml, re.M)[1]
    prefix, patch = base.rsplit(".", 1)
    return base, f"{prefix}.{int(patch) + run}"


def stamp_version(run):
    manifest = Path("Cargo.toml")
    lock = Path("Cargo.lock")
    toml = manifest.read_text(encoding="utf-8")
    locked = lock.read_text(encoding="utf-8")
    base, version = release_version(run)
    old = f'version = "{base}"'
    new = f'version = "{version}"'
    key = 'name = "hs-bg-overlay"\n'
    if locked.count(key + old) != 1:
        raise ValueError("Unexpected Cargo.lock package version")
    manifest.write_text(toml.replace(old, new, 1), encoding="utf-8")
    lock.write_text(locked.replace(key + old, key + new), encoding="utf-8")
    return version


def installer_digest():
    if not 0 < INSTALLER.stat().st_size <= 96 * 1024**2:
        raise ValueError("Installer outside the client download limit")
    data = INSTALLER.read_bytes()
    if not data.startswith(b"MZ"):
        raise ValueError("Invalid Windows installer")
    return sha(data)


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
    with urlopen(CATALOGUE_SOURCE, timeout=60) as response:
        with ZipFile(io.BytesIO(response.read(16 * 1024**2))) as baseline:
            cards = baseline.read(CATALOGUE)
    if sha(cards) != CATALOGUE_SHA:
        raise ValueError("Unexpected card catalogue")
    INSTALLER.parent.mkdir(exist_ok=True)
    catalogue = INSTALLER.parent / CATALOGUE
    catalogue.write_bytes(cards)
    subprocess.run(["cargo", "test", "--locked", "--release", "--target-dir", "target/package"], check=True)
    subprocess.run(["pwsh", "-NoProfile", "-File", "tools/publish.ps1",
                    "-Catalogue", str(catalogue.resolve()), "-BuildNumber", os.environ["GITHUB_RUN_NUMBER"]], check=True)
    shutil.copyfile(Path("target/dist/standalone") / INSTALLER.name, INSTALLER)
    digest = installer_digest()
    try:
        previews = render_previews(catalogue)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        if os.environ.get("GITHUB_EVENT_NAME") != "push":
            raise
        print(f"::warning::Publishing without screenshots. {error}")
        previews = ""
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
        print(f"tag=v{version}", file=out)
        print(f"installer_sha256={digest}", file=out)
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


def publish(tag, commit, digest, previews=""):
    _, expected = release_version(int(os.environ["GITHUB_RUN_NUMBER"]))
    if tag != f"v{expected}":
        raise ValueError("Unexpected release tag")
    if installer_digest() != digest:
        raise ValueError("Installer checksum mismatch")
    files = [INSTALLER]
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
                            "Rollbert будет сам скачивать обновления и предлагать перезапуск. Кнопка «Позже» оставит обновление в настройках. "
                            "Для перехода со старой версии откройте мастер установки ещё один раз.\n\n"
                            "Панель сохраняет выбранный масштаб на небольших экранах. Текст стал крупнее и контрастнее. "
                            "Закреплённая сборка видна до начала матча и при наведении на карты магазина. "
                            "Компактные проценты прошлого боя остаются во время покупок. Это можно отключить в настройках.\n\n"
                            "Мастер установки по умолчанию включает Power.log и снимает лимит размера журнала для длинных матчей. Перед изменением log.config и client.config мастер сохраняет их копии. Чтобы применить настройку после автообновления, запустите rollbert-setup.exe вручную. "
                            "Если игра была открыта, перезапустите Hearthstone после матча.\n\n"
                            "Rollbert will download updates automatically and ask you to restart. Choose Later to restart from Settings. "
                            "Upgrading from an older version requires the wizard once more.\n\n"
                            "The panel keeps your chosen scale on smaller screens. Text is larger and clearer. "
                            "Pinned builds stay visible before a match and while hovering over shop cards. "
                            "A compact strip shows the previous fight’s odds during recruitment. You can turn it off in Settings.\n\n"
                            "Setup now enables Power.log and removes the log size limit by default for long matches. It backs up log.config and client.config before changing them. After an automatic update, run rollbert-setup.exe manually to apply this setting. "
                            "If Hearthstone was open, restart it after your match.\n\n"
                            f"Commit: {commit}")
    subprocess.run(["gh", "release", "upload", tag, *map(str, files), "--repo", REPO, "--clobber"], check=True)
    endpoint = f"releases/{existing['id']}"
    uploaded = api(endpoint)
    if {asset["name"] for asset in uploaded["assets"]} != {path.name for path in files}:
        raise ValueError("GitHub asset verification failed: unexpected release contents")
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
        publish(os.environ["RELEASE_TAG"], os.environ["GITHUB_SHA"],
                os.environ["INSTALLER_SHA256"], os.environ["PREVIEW_SHA256"])
    else:
        sys.exit("Unexpected command or event")
