#!/usr/bin/env python3
"""Writes THIRD_PARTY_NOTICES.txt from the crates that go into the Linux build."""
import json, pathlib, subprocess

root = pathlib.Path(__file__).resolve().parent.parent
meta = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", "x86_64-unknown-linux-gnu"], cwd=root))
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
seen, todo = set(), [meta["resolve"]["root"]]
while todo:
    for dep in nodes[todo.pop()]["deps"]:
        # skip build-only and test-only dependencies
        if dep["pkg"] not in seen and any(k["kind"] is None for k in dep["dep_kinds"]):
            seen.add(dep["pkg"])
            todo.append(dep["pkg"])
out = ["Tux Clicker includes the following third-party software.\n"]
bare, apache = [], ""
for p in sorted((p for p in meta["packages"] if p["id"] in seen), key=lambda p: (p["name"], p["version"])):
    out.append(f"\n{'=' * 78}\n{p['name']} {p['version']}  ({p['license']})\n{p.get('repository') or ''}\n")
    folder = pathlib.Path(p["manifest_path"]).parent
    found = False
    for f in sorted(folder.rglob("*")):
        name = f.name.upper()
        if f.is_file() and (name.startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")) or name in ("OFL.TXT", "UFL.TXT")):
            text = f.read_text(errors="replace")
            out.append(f"\n--- {f.relative_to(folder)} ---\n{text}")
            found = True
            if "APACHE" in name and "TERMS AND CONDITIONS" in text:
                apache = apache or text
    if not found:
        bare.append(p)
# Some crates publish no licence file. All of these offer Apache-2.0, so include its text once.
if bare:
    assert apache and all("Apache-2.0" in p["license"] for p in bare), bare
    names = ", ".join(p["name"] for p in bare)
    out.append(f"\n{'=' * 78}\nUsed under the Apache License 2.0: {names}\n\n{apache}")
(root / "THIRD_PARTY_NOTICES.txt").write_text("".join(out))
print(len(seen), "crates:", sorted({p["license"] or "none" for p in meta["packages"] if p["id"] in seen}))
