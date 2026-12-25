#!/usr/bin/env python3
"""Collects the licences of the libraries inside the program.

Usage: third-party.py <target> <output file>

Most of these licences ask that their text comes with every copy. It uses the
sources that cargo downloaded for the build.
"""
import json
import pathlib
import subprocess
import sys


def main():
    target, output = sys.argv[1:]
    command = ["cargo", "metadata", "--format-version=1", "--locked", "--filter-platform", target]
    data = json.loads(subprocess.run(command, check=True, stdout=subprocess.PIPE).stdout)
    packages = {package["id"]: package for package in data["packages"]}
    nodes = {node["id"]: node for node in data["resolve"]["nodes"]}

    # What the program is built from, without tools for tests.
    left = [i for i, package in packages.items() if package["name"] == "murmur"]
    used = set()
    while left:
        current = left.pop()
        if current in used:
            continue
        used.add(current)
        for dependency in nodes[current]["deps"]:
            if any(kind["kind"] is None for kind in dependency["dep_kinds"]):
                left.append(dependency["pkg"])

    texts, without = {}, []
    for package in sorted((packages[i] for i in used), key=lambda p: (p["name"], p["version"])):
        if package["source"] is None:
            continue  # murmur itself
        name = f"{package['name']} {package['version']} ({package['license'] or 'see below'})"
        folder = pathlib.Path(package["manifest_path"]).parent
        names = ("license", "licence", "copying", "notice", "copyright", "unlicense")
        files = [f for f in sorted(folder.iterdir()) if f.is_file() and f.name.lower().startswith(names)]
        for file in files:
            text = file.read_text(encoding="utf-8", errors="replace").strip()
            texts.setdefault(text, []).append(name)
        if not files:
            without.append(f"{name}  {package['repository'] or ''}")

    parts = ["murmur contains these libraries. Their licences follow.\n"]
    for text, names in sorted(texts.items(), key=lambda item: item[1][0]):
        parts.append("=" * 72 + "\n" + "\n".join(names) + "\n" + "-" * 72 + "\n" + text + "\n")
    if without:
        parts.append("=" * 72 + "\nWithout a licence file in their package:\n" + "\n".join(without) + "\n")
    pathlib.Path(output).write_text("\n".join(parts), encoding="utf-8")
    print(f"{len(used)} packages, {len(texts)} licence texts, {len(without)} without a file")


main()
