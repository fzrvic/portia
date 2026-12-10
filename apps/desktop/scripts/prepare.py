"""Build native sidecars on the target OS. Run inside the pinned Python 3.12 venv."""
import argparse
from pathlib import Path
import shutil
import sqlite3
import subprocess
import sys
from extensions import prepare_extensions

ROOT = Path(__file__).resolve().parents[3]
DESKTOP = ROOT / "apps/desktop"


def prepare():
    parser = argparse.ArgumentParser()
    parser.add_argument("--target", required=True, choices=["aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-pc-windows-msvc"])
    args = parser.parse_args()
    host = subprocess.check_output(["rustc", "-vV"], text=True)
    if f"host: {args.target}" not in host:
        raise SystemExit("Build Python and Rust bundles natively on the requested target")
    if sys.version_info[:2] != (3, 12):
        raise SystemExit("The desktop Python runtime must be built using Python 3.12")
    subprocess.run([sys.executable, "-m", "PyInstaller", "--clean", "--noconfirm",
        "--distpath", str(DESKTOP / "python/dist"), "--workpath", str(DESKTOP / "python/build"),
        str(DESKTOP / "python/runtime.spec")], check=True)
    subprocess.run(["cargo", "build", "--release", "--locked", "--manifest-path", str(DESKTOP / "engine/Cargo.toml")], check=True)
    suffix = ".exe" if sys.platform == "win32" else ""
    binaries = DESKTOP / "src-tauri/binaries"
    resources = DESKTOP / "src-tauri/resources"
    binaries.mkdir(parents=True, exist_ok=True)
    resources.mkdir(parents=True, exist_ok=True)
    shutil.copy2(DESKTOP / f"engine/target/release/portia-desktop-engine{suffix}", binaries / f"portia-desktop-engine-{args.target}{suffix}")
    shutil.copytree(DESKTOP / "python/dist/portia-dbt-runtime", resources / "runtime", dirs_exist_ok=True, symlinks=True)
    prepare_extensions(ROOT, args.target, resources / "extensions")
    fixture = resources / "proof.sqlite"
    if fixture.exists():
        fixture.unlink()
    with sqlite3.connect(fixture) as db:
        db.executescript("CREATE TABLE sales (id INTEGER, amount REAL); INSERT INTO sales VALUES (1, 12.5), (2, 7.5), (3, NULL);")


if __name__ == "__main__":
    prepare()
