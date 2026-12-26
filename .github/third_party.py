"""Collects the license texts of everything built into the program."""
import json
import pathlib
import subprocess

meta = json.loads(
    subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1"], encoding="utf-8"
    )
)
for p in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
    if p["source"] is None:
        continue
    print("=" * 78)
    print(f"{p['name']} {p['version']}: {p['license'] or 'see below'}")
    print(p["repository"] or "")
    folder = pathlib.Path(p["manifest_path"]).parent
    for f in sorted(folder.iterdir()):
        if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE")):
            print(f"\n--- {f.name}\n{f.read_text('utf-8', 'replace').strip()}\n")
