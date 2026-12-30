"""Fetch the pinned source and only the two models this probe uses."""
import gzip
import hashlib
from pathlib import Path
import subprocess

REV = "c2e03f26442ab2e4b9e14c3919a85eede2f86d84"
HASHES = {
    "en-ru-uk.tzf": "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53",
    "silero_vad.onnx": "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
}


def git(*args):
    return subprocess.check_output(["git", "-C", "tinyasr", *args], text=True).strip()


if not Path("tinyasr").exists():
    subprocess.run(["git", "init", "tinyasr"], check=True)
    git("remote", "add", "origin", "https://github.com/dkaraush/tinyasr.git")
    git("sparse-checkout", "set", "--no-cone", "/Cargo.toml", "/src/", "/LICENSE",
        "/README.md", *(f"/models/{name}.gz" for name in HASHES))
    git("fetch", "--filter=blob:none", "--depth=1", "origin", REV)
    git("checkout", "--detach", REV)
if git("rev-parse", "HEAD") != REV or git("status", "--porcelain"):
    raise SystemExit("Expected a clean tinyasr checkout at " + REV)
Path("target").mkdir(exist_ok=True)
for name, digest in HASHES.items():
    data = Path(f"tinyasr/models/{name}.gz").read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise SystemExit(f"Unexpected model hash for {name}")
    Path("target", name).write_bytes(gzip.decompress(data))
