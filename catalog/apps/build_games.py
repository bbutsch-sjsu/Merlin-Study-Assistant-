"""Join SteamSpy's owners-ranked first page with explicit Ludusavi Windows launch evidence."""
import collections
import json
import re
import sys
from pathlib import Path
import yaml

src = Path(sys.argv[1])
owners = json.loads((src/"steam-rank.json").read_bytes())
results = collections.defaultdict(list)
def safe(s):
    return s and not re.search(r'[<>:"\\|?*\t\r\n]', s) and all(p not in ("", ".", "..") for p in s.split("/"))
def collect(block):
    text = "".join(block)
    app = re.search(r"^  steam:\n(?:    [^\n]+\n)*?    id: (\d+)$", text, re.M)
    if not app or app[1] not in owners or "\n  launch:" not in text: return
    name, data = next(iter(yaml.safe_load(text).items()))
    if not isinstance(name,str) or any(c in name for c in "\t\n\r"): return
    for target, configs in (data.get("launch") or {}).items():
        if not target.startswith("<base>/") or not target.lower().endswith(".exe"): continue
        rel = target[7:]
        if not safe(rel) or re.search(r"unins|crashreport|redist|benchmark|setup|installscript", rel,re.I): continue
        if not any(w.get("os")=="windows" and w.get("store","steam")=="steam" for c in configs for w in c.get("when", [])): continue
        for folder in data.get("installDir", {}):
            if safe(folder) and "/" not in folder:
                results[(folder+"/"+rel).lower()].append(("steam:"+app[1],name,folder,rel))
block = []
with (src/"games.yaml").open(encoding="utf8") as f:
    for line in f:
        if line.strip() and not line.startswith(" "):
            if block: collect(block)
            block = []
        block.append(line)
if block: collect(block)
rows = {v for vals in results.values() if len({x[0] for x in vals})==1 for v in vals}
out=Path(__file__).with_name("steam-windows.tsv")
out.write_bytes("".join("\t".join(r)+"\n" for r in sorted(rows)).encode())
print(len({r[0] for r in rows}),"games with",len(rows),"qualified launch paths")
