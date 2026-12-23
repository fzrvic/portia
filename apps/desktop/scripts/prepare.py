"""Build native sidecars on the target OS. Run inside the pinned Python 3.12 venv."""
import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
from contextlib import closing
from pathlib import Path
import shutil
import sqlite3
import subprocess
import sys
from extensions import prepare_extensions

ROOT = Path(__file__).resolve().parents[3]
DESKTOP = ROOT / "apps/desktop"


def build_python_runtime(desktop: Path, resources: Path):
    result = subprocess.run(
        [
            sys.executable,
            "-m",
            "PyInstaller",
            "--clean",
            "--noconfirm",
            "--distpath",
            str(desktop / "python/dist"),
            "--workpath",
            str(desktop / "python/build"),
            str(desktop / "python/runtime.spec"),
        ],
        capture_output=True,
        text=True,
    )
    if result.stdout:
        sys.stdout.write(result.stdout)
    if result.stderr:
        sys.stderr.write(result.stderr)
    result.check_returncode()
    runtime = resources / "runtime"
    if runtime.exists():
        shutil.rmtree(runtime)
    shutil.move(str(desktop / "python/dist/portia-dbt-runtime"), str(runtime))


def build_rust_engine(desktop: Path, binaries: Path, target: str):
    subprocess.run(
        ["cargo", "build", "--release", "--locked", "--manifest-path", str(desktop / "engine/Cargo.toml")],
        check=True,
    )
    suffix = ".exe" if sys.platform == "win32" else ""
    shutil.copy2(
        desktop / f"engine/target/release/portia-desktop-engine{suffix}",
        binaries / f"portia-desktop-engine-{target}{suffix}",
    )


def write_proof_fixture(resources: Path):
    fixture = resources / "proof.sqlite"
    if fixture.exists():
        fixture.unlink()
    with closing(sqlite3.connect(fixture)) as db, db:
        db.executescript(
            "CREATE TABLE sales (id INTEGER, amount REAL);"
            " INSERT INTO sales VALUES (1, 12.5), (2, 7.5), (3, NULL);"
        )


def prepare_resources(root: Path, target: str, resources: Path):
    prepare_extensions(root, target, resources / "extensions")
    write_proof_fixture(resources)


def prepare():
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--target",
        required=True,
        choices=["aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-pc-windows-msvc"],
    )
    args = parser.parse_args()
    host = subprocess.check_output(["rustc", "-vV"], text=True)
    if f"host: {args.target}" not in host:
        raise SystemExit("Build Python and Rust bundles natively on the requested target")
    if sys.version_info[:2] != (3, 12):
        raise SystemExit("The desktop Python runtime must be built using Python 3.12")
    binaries = DESKTOP / "src-tauri/binaries"
    resources = DESKTOP / "src-tauri/resources"
    binaries.mkdir(parents=True, exist_ok=True)
    resources.mkdir(parents=True, exist_ok=True)
    with ThreadPoolExecutor(max_workers=3) as pool:
        futures = [
            pool.submit(build_python_runtime, DESKTOP, resources),
            pool.submit(build_rust_engine, DESKTOP, binaries, args.target),
            pool.submit(prepare_resources, ROOT, args.target, resources),
        ]
        for future in as_completed(futures):
            future.result()


if __name__ == "__main__":
    prepare()
