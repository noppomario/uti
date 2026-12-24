#!/usr/bin/env python3
"""The command blocks of README.md and what blocks.toml does with them.

Usage: blocks.py list SYSTEM        prints the steps of SYSTEM in order
Usage: blocks.py show SYSTEM STEP   prints the commands of one
"""

import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SHELLS = ("bash", "sh", "shell", "console", "powershell")


def read(text):
    """The commands of each block of a shell by (heading or summary, number)."""
    blocks, title, count, language, lines = {}, "", 0, None, []
    for line in text.splitlines():
        if language is not None:
            if line.startswith("```"):
                if language in SHELLS:
                    count += 1
                    blocks[title, count] = "\n".join(lines) + "\n"
                language, lines = None, []
            else:
                lines.append(line)
        elif line.startswith("```"):
            language = line[3:].strip()
        elif match := re.match(r"#+ (.*)|<summary>(.*)</summary>", line):
            # Without the emoji of the headings.
            title, count = re.sub(r"<[^>]*>|^[^\w`]+", "", match[1] or match[2]).strip(), 0
    return blocks


def entries():
    raw = tomllib.loads(Path(__file__).with_name("blocks.toml").read_text(encoding="utf-8"))
    return {(e["block"], e.get("number", 1)): e for e in raw["blocks"]}


def steps(system):
    """The step and key of each block that `system` runs."""
    return [(entry["step"], key) for key, entry in entries().items() if system in entry.get("on", [])]


def main():
    blocks = read((ROOT / "README.md").read_text(encoding="utf-8"))
    match sys.argv[1:]:
        case ["list", system]:
            print("\n".join(step for step, _ in steps(system)))
        case ["show", system, step]:
            print(blocks[dict(steps(system))[step]], end="")
        case _:
            sys.exit(__doc__)


if __name__ == "__main__":
    main()
