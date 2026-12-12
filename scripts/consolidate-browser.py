import glob
import json
import os
import sys


def main():
    if len(sys.argv) != 3:
        print("usage: consolidate-browser.py <artifacts-dir> <out.json>")
        return 2
    root, out = sys.argv[1], sys.argv[2]
    rows = []
    seen = set()
    errors = []
    for path in glob.glob(os.path.join(root, "**", "*.json"), recursive=True):
        try:
            with open(path, encoding="utf-8-sig") as f:
                data = json.load(f)
        except Exception as e:
            errors.append(f"{path}: {e}")
            continue
        for entry in data.get("results", []):
            key = (entry.get("platform"), entry.get("engine"))
            if key in seen:
                continue
            seen.add(key)
            entry["artifact"] = os.path.basename(os.path.dirname(path))
            rows.append(entry)
    rows.sort(key=lambda e: (str(e.get("platform")), str(e.get("engine"))))
    report = {
        "platforms": sorted({str(e.get("platform")) for e in rows}),
        "engines": sorted({str(e.get("engine")) for e in rows}),
        "cells": len(rows),
        "results": rows,
    }
    os.makedirs(os.path.dirname(out) or ".", exist_ok=True)
    with open(out, "w", encoding="utf-8") as f:
        json.dump(report, f, indent=2)
    print(f"wrote {out}: {len(rows)} cells")
    if errors:
        for err in errors:
            print(f"bad artifact: {err}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
