"""Build offline platform catalogs. Input files and rebuild instructions are in README.md."""
import collections
import hashlib
import json
import re
import sys
from pathlib import Path

here = Path(__file__).resolve().parent
src = Path(sys.argv[1])
curated = (here.parent / "products.txt").read_text().splitlines()
win_taken = {alias for row in curated for alias in row.split("|")[2].split(",")}
mac_taken = set(re.findall(r'\("([^"]+)", "[^"]+\.exe"\)', (here.parents[1] / "src/desktop/macos.rs").read_text()))
key = lambda s: re.sub("[^a-z0-9]", "", s.lower())
# First matching description rule wins. No category changes the user's policy.
rules = {
    "Game launcher": r"game launcher|launcher for .{0,20}games|game library manager",
    "Game": r"\b(video game|role.playing game|puzzle game|game emulator|games console|strategy game|roguelike|game engine emulator)\b",
    "Messaging": r"\b(chat client|messaging|instant messenger|team chat|irc client)\b",
    "Browser": r"\b(web browser|internet browser)\b",
    "Media": r"\b(media player|music|video player|streaming|podcast|audiobook|audio player)\b",
    "Meetings": r"\b(video conferencing|video meetings|videoconferencing)\b",
    "Email": r"\b(email|e-mail|mail client)\b",
    "AI assistant": r"\b(ai assistant|ai chatbot|large language model|llm client)\b",
    "Creative tools": r"\b(drawing|painting|animation|photo|image editor|video edit\w*|graphics editor|3d model\w*)\b",
    "Development": r"\b(developer|programming|development|debugger|terminal|source code|database|ide|git client)\b",
    "Productivity": r"\b(notes?|calendar|task manager|office|writing|documents?|spreadsheet|to-do|productivity|knowledge base)\b",
    "Security & privacy": r"\b(password|encryption|vpn|firewall|privacy|authenticator)\b",
    "File tools": r"\b(file manager|file transfer|archive|backup|synchroni[sz]\w*)\b",
}
def category(desc):
    text = (desc or "").lower()
    for label, pat in [
        ("Development", r"code editor|source.code editor|code editing|programming|debugger|integrated development"),
        ("File tools", r"game save|save.game backup"),
        ("Creative tools", r"texture|graphic design|photo edit|illustration"),
        ("Game tools", r"gamepad|games? (mod|save|library|manager)|for (video )?games|steam (client|game)|gaming|controllers? for|games? pause"),
        ("System tools", r"menu.bar|system monitor|system utilit|windows (system|customi)|desktop customi|system tray|hotkey|window manag|keyboard|mouse|brightness|battery|cpu |system information"),
        ("Connectivity", r"network|ssh |remote desktop|wireless|wi-fi|proxy|bluetooth"),
        ("File tools", r"files? (manag|transfer|sharing|sync|search|recover)|file system|compression|downloader|cloud storage|disk usage"),
        ("Development", r"developer|code |coding|debug|programming|software development|automation|command.line|hex editor|compiler|version control"),
        ("Media", r"video |audio |music |podcast|screen record|media |multimedia|sound |playback|radio|iptv"),
        ("Productivity", r"markdown|clipboard|pdf |text edit|writing|office|schedule|time track|time manag|launcher for applications"),
        ("Creative tools", r"images?|colou?r picker|screenshot|drawing|design |font |3d |animation|typograph"),
    ]:
        if re.search(pat,text): return label
    return next((c for c, pat in rules.items() if re.search(pat, desc or "", re.I)), "Other desktop apps")

def clean(s):
    return all(c not in s for c in "\t\n\r|") and bool(s)

def unique(rows, taken):
    owners = collections.defaultdict(set)
    for token, name, cat, identity in rows:
        owners[identity.lower()].add(token)
    out = {}
    for token, name, cat, identity in sorted(rows):
        if identity.lower() in taken or len(owners[identity.lower()]) != 1 or not clean(name): continue
        out.setdefault(token, (name, cat, identity))
    return out

def write(filename, rows):
    (here / filename).write_bytes("".join("\t".join(r) + "\n" for r in rows).encode())

rankdoc = json.loads((src / "ranks.json").read_bytes())
rank = {r["cask"]: int(r["number"]) for r in rankdoc["items"]}
windows = []
for f in sorted((src / "extras/bucket").glob("*.json")):
    d = json.loads(f.read_bytes())
    for spec in [d, d.get("architecture", {}).get("64bit", {})]:
        for sc in spec.get("shortcuts", []) or []:
            if not isinstance(sc, list) or len(sc) != 2: continue
            path, name = sc
            exe = re.split(r"[/\\]", path)[-1].lower()
            if not re.fullmatch(r"[\w .+-]{3,72}\.exe", exe): continue
            ident = key(exe[:-4])
            if len(ident) < 4 or ident not in {key(f.stem), key(name)}: continue
            if re.search(r"^(unins|install|setup|update|helper|launcher$|app$|main$|client$|editor$|server$|program$|start$|python|java$|node$|electron$|service$|console$|portable$|manager$|settings$|control$|player$|search$|browser$|terminal$|cmd$)", ident): continue
            windows.append((f.stem, name, category(d.get("description")), exe))
w = unique(windows, win_taken)
write("windows.tsv", ((name, cat, exe, tok) for tok, (name,cat,exe) in sorted(w.items())))

mac = []
for d in json.loads((src / "casks.json").read_bytes()):
    tok = d["token"]
    if tok not in rank or "@" in tok or d.get("disabled"): continue
    arts = d.get("artifacts", [])
    if sum("app" in a for a in arts) != 1: continue
    ids = set()
    for a in arts:
        for rule in a.get("uninstall", []):
            if not isinstance(rule, dict): continue
            q = rule.get("quit", [])
            ids.update([q] if isinstance(q,str) else q)
    # Require a single explicit bundle identifier or corroboration from two preference paths.
    if not ids:
        paths = str([a["zap"] for a in arts if "zap" in a])
        prefs = set(re.findall(r"/Preferences/([\w.-]+)\.plist['\"]", paths))
        states = set(re.findall(r"/Saved Application State/([\w.-]+)\.savedState['\"]", paths))
        ids = prefs & states
    if len(ids) != 1: continue
    bid = ids.pop()
    if not isinstance(bid,str) or not re.fullmatch(r"[\w-]+(?:\.[\w-]+){2,}", bid) or re.search(r"helper|updater|daemon|agent$|installer",bid,re.I): continue
    mac.append((tok,d["name"][0],category(d.get("desc")),bid))
m = unique(mac,{x.lower() for x in mac_taken})
write("macos.tsv", ((name, cat, bid, tok,str(rank[tok])) for tok,(name,cat,bid) in sorted(m.items(),key=lambda i:rank[i[0]])[:3000]))
print("Windows",len(w),"macOS",min(3000,len(m)), "analytics",rankdoc["start_date"],rankdoc["end_date"])
for name in ["casks.json","ranks.json"]:
    print(name,hashlib.sha256((src/name).read_bytes()).hexdigest())
