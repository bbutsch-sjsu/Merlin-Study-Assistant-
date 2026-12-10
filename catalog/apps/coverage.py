"""Score local, manually observed study scenarios. No network, paths, or app inventories."""
import csv
import sys

def report(rows):
    groups = {}
    for r in rows:
        os, intent = r["platform"].strip(), r["intent"].strip()
        if os not in {"Windows", "macOS"} or intent not in {"minimize","allow"}:
            raise ValueError("Expected Windows/macOS and minimize/allow")
        seen, controlled = (r[col].strip() for col in ("found_by_scan","minimized"))
        if seen not in {"yes","no"} or controlled not in {"yes","no"}:
            raise ValueError("Record yes or no for each observation")
        cases = int(r["cases"])
        if cases < 1: raise ValueError("cases must be positive")
        for group in [os,"All"]:
            d = groups.setdefault(group,[0]*5)
            if intent == "minimize":
                d[0] += cases
                d[1] += cases*(seen=="yes")
                d[2] += cases*(seen=="yes" and controlled=="yes")
            else:
                d[3] += cases
                d[4] += cases*(controlled=="yes")
    for group, (total, found, passed, allowed, mistakes) in sorted(groups.items()):
        def rate(n,d): return f"{n}/{d} ({n/d:.1%})" if d else "no observations"
        print(f"{group} | discovered {rate(found,total)} | discovered and minimized {rate(passed,total)} | incorrectly minimized {rate(mistakes,allowed)}")
    if not groups: print("No observations yet. Coverage has not been measured.")

if __name__ == "__main__":
    with open(sys.argv[1], newline="", encoding="utf-8-sig") as stream:
        report(csv.DictReader(stream))
