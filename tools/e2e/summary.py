#!/usr/bin/env python3
"""Compares end-to-end results with spec.toml: a Markdown report, and exit
status 1 unless every feature was checked and works in each environment.

Usage: summary.py --scenarios ENVIRONMENT
  prints the scenarios to run there
Usage: summary.py DIR [ENVIRONMENT..]
  DIR/<environment>/<scenario>.txt, as written by run.sh; the ENVIRONMENTs
  given must be there too
"""

import re
import sys
import tomllib
from pathlib import Path

SPEC = Path(__file__).with_name("spec.toml")
CHECK = re.compile(r"(ok|FAIL|retry)\s+(?:\[([\w.-]+)\] )?(.*)")


class Spec:
    """The features and where each one counts."""

    def __init__(self, path):
        raw = tomllib.loads(path.read_text(encoding="utf-8"))
        self.environments = raw.pop("environments")
        self.only = raw.pop("only", {})
        self.where = raw.pop("where", {})
        self.unchecked = raw.pop("unchecked", {})
        self.features = {f"{s}.{k}": text for s, keys in raw.items() for k, text in keys.items()}
        for environment, reasons in self.unchecked.items():
            unknown = [f for f in reasons if f not in self.features]
            if environment not in self.environments or unknown:
                sys.exit(f"{path}: [unchecked.{environment}] names nothing: {unknown}")

    def scenarios(self, environment):
        """Names of the scenarios that run in `environment`."""
        only = self.only.get(environment, {}).get("scenarios")
        names = dict.fromkeys(f.split(".")[0] for f in self.features)
        return [n for n in names if (only is None or n in only) and environment in self.where.get(n, [environment])]

    def required(self, environment):
        """Ids of the features that have to work in `environment`."""
        scenarios = self.scenarios(environment)
        unchecked = self.unchecked.get(environment, {})
        return [f for f in self.features if f.split(".")[0] in scenarios and f not in unchecked]


def read(folder):
    """Checks by feature (None: of no feature): passed, failed, and failed at
    first but not when the scenario ran again alone."""
    checks = {"ok": {}, "FAIL": {}, "retry": {}}
    for path in sorted(folder.glob("*.txt")):
        for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
            if match := CHECK.match(line):
                result, feature, text = match.groups()
                checks[result].setdefault(feature, []).append(text)
    return tuple(checks.values())


def problems(spec, environment, passed, failed):
    """Why `environment` does not work completely: (feature, text) pairs."""
    if not passed and not failed:
        return [("run", "no results")] + [(f, "") for f in spec.required(environment)]
    found = [(f or "run", text) for f, texts in failed.items() for text in texts]
    found += [(f, "not checked") for f in spec.required(environment) if f not in passed and f not in failed]
    found += [(f or "run", "not in spec.toml") for f in passed if f not in spec.features]
    return found


def main():
    spec = Spec(SPEC)
    if sys.argv[1] == "--scenarios":
        print("\n".join(spec.scenarios(sys.argv[2])))
        return 0
    root = Path(sys.argv[1])
    found = {d.name for d in root.iterdir() if d.is_dir()} if root.is_dir() else set()
    unknown = found - set(spec.environments)
    if unknown:
        sys.exit(f"not in {SPEC.name}: {', '.join(sorted(unknown))}")
    results = {e: read(root / e) for e in spec.environments if e in found or e in sys.argv[2:]}
    if not results:
        print("No desktop checks ran for this change.")
        return 0
    wrong = {e: problems(spec, e, passed, failed) for e, (passed, failed, _) in results.items()}

    print("| | Features that work | Checks |\n| --- | --- | --- |")
    for e, (passed, *_) in results.items():
        required = spec.required(e)
        bad = {f for f, _ in wrong[e]}
        works = sum(f not in bad for f in required)
        checks = sum(len(texts) for texts in passed.values())
        print(f"| {'❌' if wrong[e] else '✅'} {spec.environments[e]} | {works} of {len(required)} | {checks} |")
    for e, list_ in wrong.items():
        for feature, text in list_:
            if not text:
                continue
            print(f"\n- {spec.environments[e]}, **{feature}**: `{text[:300].replace('`', chr(39))}`", end="")
    print("\n\n<details><summary>By feature</summary>\n")
    print("| | " + " | ".join(spec.environments[e] for e in results) + " |")
    print("| --- |" + " --- |" * len(results))
    for f, text in spec.features.items():
        cells = []
        for e in results:
            if f in spec.required(e):
                cells.append("❌" if any(f == g for g, _ in wrong[e]) else "✅")
            else:
                cells.append("not here" if f in spec.unchecked.get(e, {}) else "")
        print(f"| {text} | " + " | ".join(cells) + " |")
    print("\n</details>")
    retried = [(spec.environments[e], f, text) for e, r in results.items() for f, ts in r[2].items() if f for text in ts]
    if retried:
        print("\n<details><summary>Failed at first, passed alone</summary>\n")
        for e, f, text in retried:
            print(f"- {e}, {f}: `{text[:200].replace('`', chr(39))}`")
        print("\n</details>")
    reasons = [(spec.environments[e], f, why) for e in results for f, why in spec.unchecked.get(e, {}).items()]
    if reasons:
        print("\n<details><summary>Not checked, and why</summary>\n")
        for e, f, why in reasons:
            print(f"- {e}, {spec.features[f]}: {why}")
        print("\n</details>")
    return int(any(wrong.values()))


sys.exit(main())
