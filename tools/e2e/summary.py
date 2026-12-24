#!/usr/bin/env python3
"""Compares end-to-end results with spec.toml: a Markdown report, and exit
status 1 unless every feature was checked and works in each environment, at
the first try. With the results of all environments also unless each operation
of the app was used somewhere: a new one without a scenario shows up.

Usage: summary.py --scenarios ENVIRONMENT [I/N]
  prints the scenarios to run there, or the Ith of N parts that take as long
Usage: summary.py DIR [ENVIRONMENT..]
  DIR/<environment>/<scenario>.txt and DIR/<environment>/<scenario>/uti.log,
  as written by run.sh; the ENVIRONMENTs given must be there too
"""

import re
import sys
import tomllib
from pathlib import Path

SPEC = Path(__file__).with_name("spec.toml")
ROOT = Path(__file__).resolve().parents[2]
CHECK = re.compile(r"(ok|FAIL|retry)\s+(?:\[([\w.-]+)\] )?(.*)")


class Spec:
    """The features and where each one counts."""

    def __init__(self, path):
        raw = tomllib.loads(path.read_text(encoding="utf-8"))
        self.environments = raw.pop("environments")
        self.where = raw.pop("where", {})
        self.unchecked = raw.pop("unchecked", {})
        self.seconds = raw.pop("seconds", {})
        self.operations = raw.pop("operations", {})
        self.unused = raw.pop("unused", {})
        self.features = {f"{s}.{k}": text for s, keys in raw.items() for k, text in keys.items()}
        for environment, reasons in self.unchecked.items():
            unknown = [f for f in reasons if f not in self.features]
            if environment not in self.environments or unknown:
                sys.exit(f"{path}: [unchecked.{environment}] names nothing: {unknown}")

    def scenarios(self, environment):
        """Names of the scenarios that run in `environment`."""
        names = dict.fromkeys(f.split(".")[0] for f in self.features)
        return [n for n in names if environment in self.where.get(n, [environment])]

    def share(self, environment, part, parts):
        """The scenarios of one runner, if `parts` of them share the work:
        the longest first, each to the runner with the least so far."""
        runners = [[] for _ in range(parts)]
        for name in sorted(self.scenarios(environment), key=lambda n: -self.seconds[n]):
            min(runners, key=lambda names: sum(self.seconds[n] for n in names)).append(name)
        return runners[part - 1]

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


def variants(source, enum):
    """Names of the variants of a Rust enum."""
    body = re.search(rf"^pub enum {enum} \{{\n(.*?)^\}}", source, flags=re.M | re.S)[1]
    return re.findall(r"^    (\w+)\b", body, flags=re.M)


def unused(spec, root, logs):
    """Operations that wrote no line to the app's `logs` though no reason is
    given, and reasons for others: (operation, text) pairs."""
    names = {}
    for prefix, place in spec.operations.items():
        file, enum = place.split()
        for name in variants((root / file).read_text(encoding="utf-8"), enum):
            names[f"{enum}.{name}"] = prefix + name
    used = set()
    for log in logs:
        text = log.read_text(encoding="utf-8", errors="replace")
        used |= {n for n, start in names.items() if re.search(rf"^DEBUG {re.escape(start)}\b", text, re.M)}
    found = [(n, "no scenario uses it") for n in names if n not in used and n not in spec.unused]
    found += [(n, "[unused] gives a reason, but it is used") for n in spec.unused if n in used]
    return found + [(n, "[unused] names nothing") for n in spec.unused if n not in names]


def problems(spec, environment, passed, failed, retried):
    """Why `environment` does not work completely: (feature, text) pairs."""
    if not passed and not failed and not retried:
        return [("run", "no results")] + [(f, "") for f in spec.required(environment)]
    found = [(f or "run", text) for f, texts in failed.items() for text in texts]
    # Passing alone tells a busy runner from a plain bug; neither is fine.
    found += [(f or "run", f"failed at first: {text}") for f, texts in retried.items() for text in texts]
    found += [(f, "not checked") for f in spec.required(environment) if f not in passed and f not in failed]
    found += [(f or "run", "not in spec.toml") for f in passed if f not in spec.features]
    return found


def main():
    spec = Spec(SPEC)
    if sys.argv[1] == "--scenarios":
        part, parts = map(int, sys.argv[3].split("/")) if len(sys.argv) > 3 else (1, 1)
        print("\n".join(spec.share(sys.argv[2], part, parts)))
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
    wrong = {e: problems(spec, e, *checks) for e, checks in results.items()}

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
    reasons = [(spec.environments[e], f, why) for e in results for f, why in spec.unchecked.get(e, {}).items()]
    if reasons:
        print("\n<details><summary>Not checked, and why</summary>\n")
        for e, f, why in reasons:
            print(f"- {e}, {spec.features[f]}: {why}")
        print("\n</details>")
    if set(spec.environments) - set(results) - {"rawhide"}:
        print("\nOperations of the app that no scenario uses: not looked for, as not all environments ran.")
        return int(any(wrong.values()))
    idle = unused(spec, ROOT, sorted(root.glob("*/*/uti.log")))
    print("\nOperations of the app that no scenario uses: " + ("" if idle else "none."))
    for operation, text in idle:
        print(f"\n- ❌ `{operation}`: {text}")
    return int(any(wrong.values()) or bool(idle))


if __name__ == "__main__":
    sys.exit(main())
