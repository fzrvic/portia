from pathlib import Path
from PyInstaller.utils.hooks import collect_all, collect_submodules, copy_metadata

root = Path(SPECPATH).resolve()
repo = root.parents[2]
datas, binaries, hiddenimports = [], [], []
for package in ("dbt", "duckdb", "_duckdb", "agate", "mashumaro", "dbt_common", "dbt_extractor", "dbt_semantic_interfaces"):
    data, binary, hidden = collect_all(package)
    datas += data
    binaries += binary
    hiddenimports += hidden
for distribution in ("dbt-core", "dbt-duckdb", "dbt-adapters", "duckdb"):
    datas += copy_metadata(distribution, recursive=True)
hiddenimports += collect_submodules("dbt.adapters.duckdb")
a = Analysis([str(root / "runtime.py")], pathex=[str(repo / "apps/dbt-runner")],
    binaries=binaries, datas=datas, hiddenimports=hiddenimports, excludes=["temporalio", "boto3"], noarchive=False)
pyz = PYZ(a.pure)
exe = EXE(pyz, a.scripts, [], exclude_binaries=True, name="portia-dbt-runtime", console=True, upx=False)
coll = COLLECT(exe, a.binaries, a.datas, name="portia-dbt-runtime", upx=False)
