"""Acquire signed DuckLake binaries at build time using the reviewed checksum lock."""
from pathlib import Path
import gzip
import hashlib
import json
import urllib.request

PLATFORMS = {
    "aarch64-apple-darwin": "osx_arm64",
    "x86_64-apple-darwin": "osx_amd64",
    "x86_64-pc-windows-msvc": "windows_amd64",
}


def checked(data, expected):
    if hashlib.sha256(data).hexdigest() != expected:
        raise ValueError("DuckLake extension checksum mismatch; refusing to package")
    return data


def prepare_extensions(root: Path, target: str, destination: Path):
    lock = json.loads((root / "crates/engine/resources/duckdb-extensions.lock.json").read_text())
    entry = lock["platforms"][PLATFORMS[target]]
    output = destination / "ducklake.duckdb_extension"
    if output.is_file() and hashlib.sha256(output.read_bytes()).hexdigest() == entry["sha256"]:
        return
    request = urllib.request.Request(entry["url"], headers={"User-Agent": "portia-desktop-builder/0.1"})
    with urllib.request.urlopen(request, timeout=120) as response:
        archive = checked(response.read(64 * 1024 * 1024 + 1), entry["archive_sha256"])
    binary = checked(gzip.decompress(archive), entry["sha256"])
    destination.mkdir(parents=True, exist_ok=True)
    output.write_bytes(binary)
