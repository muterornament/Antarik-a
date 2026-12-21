"""Collect license manifests and root license/notice files from Cargo sources."""
import json
import pathlib
import shutil
import subprocess
import sys

manifest, target = sys.argv[1:3]
dest = pathlib.Path(target)
dest.mkdir(parents=True, exist_ok=True)
meta = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--locked", "--format-version", "1",
     "--filter-platform", "x86_64-pc-windows-msvc", "--manifest-path", manifest],
    text=True, encoding="utf-8"))
records = []
for pkg in sorted(meta["packages"], key=lambda x: (x["name"], x["version"])):
    if not pkg["source"]:
        continue
    folder = pathlib.Path(pkg["manifest_path"]).parent
    name = pkg["name"] + "-" + pkg["version"]
    texts = [p for p in folder.iterdir() if p.is_file() and
             p.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT"))]
    if pkg.get("license_file"):
        p = folder / pkg["license_file"]
        if p.is_file() and p not in texts:
            texts.append(p)
    records.append(f'{name}: {pkg.get("license") or pkg.get("license_file") or "See upstream"}')
    if texts:
        out = dest / name
        out.mkdir(exist_ok=True)
        for p in texts:
            shutil.copyfile(p, out / p.name)
    else:
        records[-1] += " [No root license text found; consult upstream package source]"
(dest / "licenses.txt").write_text("\n".join(records)+"\n", encoding="utf-8")
