#!/usr/bin/env python3
"""Markdown table of end-to-end results: scenarios by desktop, and what failed.

Usage: summary.py DIR   (DIR/<desktop>/<scenario>.txt, as written by run.sh)
"""

import sys
from pathlib import Path

NAMES = {
    "gnome": "GNOME",
    "kwin": "KDE Plasma",
    "sway": "Sway",
    "hyprland": "Hyprland",
    "ubuntu": "Ubuntu (.deb)",
    "windows": "Windows",
}


def read(path):
    """The passed and the failed checks of one scenario."""
    lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
    checks = [line.split(None, 1) for line in lines if line.startswith(("ok ", "FAIL "))]
    return (
        [text for result, text in checks if result == "ok"],
        [text for result, text in checks if result == "FAIL"],
    )


def main():
    results = {
        desktop.name: {f.stem: read(f) for f in desktop.glob("*.txt")}
        for desktop in sorted(Path(sys.argv[1]).iterdir())
        if desktop.is_dir()
    }
    results = {name: found for name, found in results.items() if found}
    if not results:
        print("No desktop checks ran for this change.")
        return
    scenarios = sorted({s for r in results.values() for s in r}, key=lambda s: (s != "basics", s))
    print("| | " + " | ".join(NAMES.get(d, d) for d in results) + " |")
    print("| --- |" + " --- |" * len(results))
    for scenario in scenarios:
        cells = []
        for found in results.values():
            if scenario not in found:
                cells.append("")
                continue
            passed, failed = found[scenario]
            cells.append(f"❌ {len(failed)} failed" if failed or not passed else f"✅ {len(passed)}")
        print(f"| {scenario} | " + " | ".join(cells) + " |")
    for desktop, found in results.items():
        for scenario, (_, failed) in sorted(found.items()):
            for text in failed:
                print(f"\n- {NAMES.get(desktop, desktop)}, {scenario}: `{text[:300].replace('`', chr(39))}`", end="")
    print()


main()
