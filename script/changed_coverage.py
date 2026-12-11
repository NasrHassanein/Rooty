#!/usr/bin/env python3
"""Changed-code coverage gate (constitution V, T004).

Usage: changed_coverage.py <lcov.info> <base-ref> <min-percent>

Counts only lines that were added or changed relative to <base-ref> in Rust source files
and that the coverage tool instrumented (lines with an lcov `DA:` record). Fails when the
share of those lines that ran is below <min-percent>. Passes when no instrumented line
changed.
"""

import os
import re
import subprocess
import sys
from collections import defaultdict


def changed_lines(base: str) -> dict[str, set[int]]:
    diff = subprocess.run(
        ["git", "diff", "--unified=0", f"{base}...HEAD", "--", "*.rs"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    result: dict[str, set[int]] = defaultdict(set)
    current = None
    for line in diff.splitlines():
        if line.startswith("+++ "):
            path = line[4:]
            current = None if path == "/dev/null" else path.removeprefix("b/")
        elif line.startswith("@@") and current:
            match = re.search(r"\+(\d+)(?:,(\d+))?", line)
            if match:
                start = int(match.group(1))
                count = int(match.group(2) or "1")
                result[current].update(range(start, start + count))
    return result


def line_hits(lcov_path: str) -> dict[str, dict[int, int]]:
    root = os.getcwd()
    hits: dict[str, dict[int, int]] = defaultdict(dict)
    current = None
    with open(lcov_path, encoding="utf-8") as lcov:
        for line in lcov:
            line = line.strip()
            if line.startswith("SF:"):
                current = os.path.relpath(line[3:], root)
            elif line.startswith("DA:") and current:
                number, count = line[3:].split(",")[:2]
                hits[current][int(number)] = int(count)
    return hits


def main() -> int:
    if len(sys.argv) != 4:
        print(__doc__, file=sys.stderr)
        return 2
    lcov_path, base, minimum = sys.argv[1], sys.argv[2], float(sys.argv[3])
    changed = changed_lines(base)
    hits = line_hits(lcov_path)
    covered = total = 0
    for path, lines in changed.items():
        for number in lines:
            if number in hits.get(path, {}):
                total += 1
                covered += hits[path][number] > 0
    if total == 0:
        print("No instrumented lines changed; coverage gate passes.")
        return 0
    percent = 100.0 * covered / total
    print(f"Changed-code coverage: {covered}/{total} lines = {percent:.1f}% (minimum {minimum}%)")
    return 0 if percent >= minimum else 1


if __name__ == "__main__":
    sys.exit(main())
