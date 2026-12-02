"""Build the review CSV from the pinned local snapshots. Never modifies app settings."""
import csv
from collections import Counter, defaultdict
from pathlib import Path

root = Path(__file__).resolve().parent
sources = defaultdict(set)
for snapshot in sorted((root / "sources").glob("*.txt")):
    if snapshot.name.startswith("LICENSE"):
        continue
    for line in snapshot.read_text(encoding="utf-8").splitlines():
        name = line.strip().lower().rstrip(".")
        if name and not name.startswith("#"):
            sources[name].add(snapshot.stem)

curated = {}
with (root / "curated-policy.tsv").open(encoding="utf-8") as file:
    for row in csv.DictReader(file, delimiter="\t"):
        for name in row["domains"].split():
            if name in curated:
                raise ValueError(f"Conflicting curated decisions for {name}")
            curated[name] = row["proposed_action"], row["category"]

def recommendation(name):
    if "ut1-educational_games" in sources[name]:
        return "keep", "Educational games", "ut1-educational_games"
    match = name
    while match:
        if match in curated:
            action, category = curated[match]
            return action, category, match
        if "/" in match:
            match = match.split("/")[0]
        else:
            match = match.partition(".")[2]
    if name.endswith((".edu", ".ac.uk", ".edu.au", ".edu.cn", ".edu.tw")):
        return "keep", "Academic host", "academic suffix"
    categories = {"hagezi-social": "Social networks", "ut1-social_networks": "Social networks",
                  "ut1-games": "Games", "ut1-gambling": "Gambling"}
    packs = sorted({categories[source] for source in sources[name]})
    return "pack-only", " + ".join(packs), "upstream category membership"

totals = Counter()
with (root / "website-review.csv").open("w", encoding="utf-8-sig", newline="") as file:
    out = csv.writer(file)
    out.writerow(["domain_or_path", "proposed_action", "category", "decision_from", "catalog_membership"])
    for name in sorted(set(sources) | set(curated)):
        action, category, rule = recommendation(name)
        totals[action] += 1
        memberships = sorted(sources[name])
        if name in curated:
            memberships.append("study-assistant")
        out.writerow([name, action, category, rule, " | ".join(memberships)])
print(sum(totals.values()), dict(sorted(totals.items())))
