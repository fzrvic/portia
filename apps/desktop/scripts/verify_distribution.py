"""Exercise runtime artifacts from a native application distribution on CI.

macOS uses the built .app; Windows silently installs the generated NSIS package
into a temporary directory and uninstalls it afterward. No signing claim is made.
"""
import argparse
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[3]


def verify(engine, runtime, extensions):
    for script, arguments in (
        ("verify_desktop_packaging.py", ["--runtime", str(runtime)]),
        ("verify_desktop_local_runtime.py", []),
        ("verify_desktop_dbt.py", ["--runtime", str(runtime)]),
        ("verify_desktop_catalog.py", ["--runtime", str(runtime), "--extensions", str(extensions)]),
    ):
        subprocess.run([sys.executable, str(ROOT / "apps/api/tests" / script),
            "--engine", str(engine), *arguments], check=True, timeout=300)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--target", required=True)
    target = parser.parse_args().target
    bundle = ROOT / "apps/desktop/src-tauri/target/release/bundle"
    if target.endswith("apple-darwin"):
        applications = list((bundle / "macos").glob("*.app"))
        if len(applications) != 1:
            raise RuntimeError("Expected exactly one macOS application bundle")
        contents = applications[0] / "Contents"
        verify(contents / "MacOS/portia-desktop-engine",
            contents / "Resources/runtime/portia-dbt-runtime", contents / "Resources/extensions")
    elif target == "x86_64-pc-windows-msvc":
        installers = list((bundle / "nsis").glob("*-setup.exe"))
        if len(installers) != 1:
            raise RuntimeError("Expected exactly one Windows NSIS installer")
        with tempfile.TemporaryDirectory(prefix="portia-installed-") as directory:
            destination = Path(directory) / "Portia"
            subprocess.run([str(installers[0]), "/S", f"/D={destination}"], check=True, timeout=180)
            try:
                verify(destination / "portia-desktop-engine.exe",
                    destination / "runtime/portia-dbt-runtime.exe", destination / "extensions")
            finally:
                uninstall = destination / "uninstall.exe"
                if uninstall.exists():
                    subprocess.run([str(uninstall), "/S", f"_?={destination}"], check=True, timeout=120)
    else:
        raise ValueError("Distribution verification requires a native macOS or Windows target")


if __name__ == "__main__":
    main()
