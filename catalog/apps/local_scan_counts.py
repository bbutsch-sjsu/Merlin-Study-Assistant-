"""Aggregate the Windows registration scan without printing local app names or paths."""
import collections
import json
import sys
from pathlib import Path, PureWindowsPath

root = Path(__file__).resolve().parent
known = {}
for row in (root.parent / "products.txt").read_text(encoding="utf-8").splitlines():
    names = row.split("|")[2].lower().split(",")
    known.update(dict.fromkeys(names, names[0]))
for row in (root/"windows.tsv").read_text(encoding="utf-8").splitlines():
    exe = row.split("\t")[2].lower()
    known[exe] = exe
launch = {}
for row in (root/"steam-windows.tsv").read_text(encoding="utf-8").splitlines():
    appid, _, folder, exe = row.split("\t")
    launch[(folder+"/"+exe).lower()] = appid
matches = set()
custom = set()
for entry in json.load(sys.stdin):
    path = PureWindowsPath(entry)
    _, sep, suffix = path.as_posix().lower().rpartition("/steamapps/common/")
    app = (launch.get(suffix) if sep else None) or known.get(path.name.lower())
    if app: matches.add(app)
    else: custom.add(str(path).lower())
print(f"{len(matches)} recognized app identities and {len(custom)} additional executable paths in the registration/Epic scan.")
