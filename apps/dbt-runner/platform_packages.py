"""Platform-owned dbt package hydration."""
from pathlib import Path
import shutil


def hydrate_platform_packages(platform_root: Path, project_root: Path) -> None:
    """Copy the pinned vendor tree, manifest, and dependency lock together."""
    packages = platform_root / "dbt_packages"
    manifest = platform_root / "packages.yml"
    lock = platform_root / "package-lock.yml"
    if not packages.is_dir() or not manifest.is_file() or not lock.is_file():
        raise FileNotFoundError("platform dbt packages are unavailable")
    shutil.copytree(packages, project_root / "dbt_packages", dirs_exist_ok=True)
    shutil.copyfile(manifest, project_root / "packages.yml")
    shutil.copyfile(lock, project_root / "package-lock.yml")
