#!/usr/bin/env python3
"""Compares what murmur costs with budgets.json, and prints a table.

Usage: budgets.py MEASURED [--last FILE] [--save FILE]

MEASURED is the output of the tests, with lines such as "budget status_ms 12". FILE has the
values of a release, as --save writes them. It fails if a value is over its limit, or if one
was not measured.
"""

import argparse
import json
import pathlib
import re
import sys

LINE = re.compile(r"\bbudget (\w+) (\d+(?:\.\d+)?)\s*$")


def measured(text):
    found = (LINE.search(line) for line in text.splitlines())
    return {one[1]: float(one[2]) for one in found if one}


def shown(value):
    if value is None:
        return "-"
    return f"{value:,.0f}" if value >= 100 or value == int(value) else f"{value:,.2f}"


def table(budgets, values, last):
    """The rows, and what is wrong."""
    rows = ["| What | Value | Limit | Last release | |", "| --- | ---: | ---: | ---: | --- |"]
    wrong = [f"{name} is not in budgets.json" for name in values if name not in budgets]
    for name, budget in budgets.items():
        value, limit = values.get(name), budget["limit"]
        mark = "ok"
        if value is None:
            mark = "not measured"
            wrong.append(f"{name} was not measured")
        elif value > limit:
            mark = "over the limit"
            wrong.append(f"{name} is {shown(value)}, and the limit is {shown(limit)}")
        rows.append(f"| {budget['what']} | {shown(value)} | {shown(limit)} | {shown(last.get(name))} | {mark} |")
    return rows, wrong


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("measured", type=pathlib.Path)
    parser.add_argument("--last", type=pathlib.Path)
    parser.add_argument("--save", type=pathlib.Path)
    given = parser.parse_args()
    budgets = json.loads((pathlib.Path(__file__).parent.parent / "budgets.json").read_text())
    values = measured(given.measured.read_text(errors="replace"))
    # The first release with budgets has none before it.
    last = json.loads(given.last.read_text()) if given.last and given.last.is_file() else {}
    rows, wrong = table(budgets, values, last)
    print("\n".join(rows))
    if given.save:
        given.save.write_text(json.dumps(values, indent=2) + "\n")
    for one in wrong:
        print(f"error: {one}", file=sys.stderr)
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
