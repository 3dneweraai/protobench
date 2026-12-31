#!/usr/bin/env python3
"""Writes the notices of everything that is inside of the `protobench` command.

    scripts/notices.py <target> > THIRD-PARTY-NOTICES.txt

Whoever wrote what the command is built from asks, by the license they chose,
that their notice goes along with it. What is in the command is asked of
`cargo metadata`, for that target and without what only the build uses, and
each notice is read from the crate it comes with. A crate that brings no
notice is named with its license, and the whole text of that one is there. One
that names a license nobody has a text of here stops this, and the release.
"""

import json
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# The files a notice is in, by their names.
NOTICE = re.compile(r"^(.*[-_.])?(licen[cs]es?|copying|copyright|notices?|unlicense|ofl|ufl)([-_.].*)?$", re.I)
# What is code, or data, whatever it is called.
CODE = {".rs", ".toml", ".json", ".html", ".py", ".sh", ".yml", ".yaml", ".ttf", ".png", ".svg"}

# What is in the repository and is not ours, by the file its license is in.
KEPT = [
    ("Inter, a font", "OFL-1.1", "crates/app/assets/Inter-LICENSE.txt"),
    ("JetBrains Mono, a font", "OFL-1.1", "crates/app/assets/JetBrainsMono-LICENSE.txt"),
    ("Phosphor, a font of icons", "MIT", "crates/app/assets/Phosphor-LICENSE.txt"),
    (
        "Some of the symbols of the KiCad libraries, https://gitlab.com/kicad/libraries/kicad-symbols",
        "CC-BY-SA-4.0 with an exception for designs",
        "crates/schematic/src/kicad/LICENSE-KICAD.md",
    ),
    ("AVR-LibC, in the programs of the examples", "BSD-3-Clause", "examples/AVR-LIBC-LICENSE.txt"),
]

# Where the whole text of a license is, for a crate that brings none.
WHOLE = {"MIT": ROOT / "LICENSE-MIT", "Apache-2.0": ROOT / "LICENSE-APACHE"}
# What asks for no notice beside a program, only beside its source.
NONE = {"BSL-1.0"}


def inside(metadata):
    """The packages that are in the command, and not only used to build it."""
    packages = {package["id"]: package for package in metadata["packages"]}
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    start = next(id for id, package in packages.items() if package["name"] == "protobench")
    seen, left = set(), [start]
    while left:
        id = left.pop()
        if id in seen:
            continue
        seen.add(id)
        for dep in nodes[id]["deps"]:
            if any(kind["kind"] is None for kind in dep["dep_kinds"]):
                left.append(dep["pkg"])
    # What has no source is of this repository.
    theirs = [packages[id] for id in seen if packages[id]["source"]]
    return sorted(theirs, key=lambda package: (package["name"], package["version"]))


def notices(folder):
    """The notices a crate brings, wherever in it they are."""
    found = {}
    for file in sorted(folder.rglob("*")):
        if not file.is_file() or file.suffix.lower() in CODE:
            continue
        beside_a_font = file.suffix == ".txt" and file.with_suffix(".ttf").is_file()
        if NOTICE.match(file.name) or beside_a_font:
            text = file.read_text(encoding="utf-8", errors="replace")
            text = "\n".join(line.rstrip() for line in text.splitlines()).strip()
            if text:
                found[text] = file.name
    return list(found)


def choices(license):
    """The ways a license may be taken, each a set of the ones to follow."""
    ways = [way for way in re.split(r"\s+OR\s+|/", license.replace("(", " ").replace(")", " "))]
    return [{one.strip() for one in re.split(r"\s+AND\s+", way)} for way in ways]


def write(packages, out):
    line = "=" * 78
    out.write(
        "THIRD-PARTY NOTICES\n\n"
        "Protobench is under the MIT or the Apache-2.0 license, at your option:\n"
        "LICENSE-MIT and LICENSE-APACHE. Inside of the program there is also what is\n"
        "named here, each under the license of whoever wrote it.\n\n"
        "The Rust standard library, https://github.com/rust-lang/rust, is under the MIT\n"
        "or the Apache-2.0 license, and is by the Rust Project Developers.\n\n"
        "What is under the MPL-2.0 is used as it was published. Its source is at the\n"
        "address beside its name.\n\n"
    )
    by_text = defaultdict(list)
    without = []
    for package in packages:
        license = package["license"] or "see its notice"
        where = package["repository"] or f"https://crates.io/crates/{package['name']}"
        name = f"{package['name']} {package['version']} ({license}) {where}"
        out.write(f"  {name}\n")
        texts = notices(Path(package["manifest_path"]).parent)
        for text in texts:
            by_text[text].append(f"{package['name']} {package['version']}")
        if not texts:
            if not any(way <= WHOLE.keys() | NONE for way in choices(license)):
                sys.exit(f"{name} brings no notice, and there is no text of its license here")
            without.append(f"{package['name']} {package['version']}, by {', '.join(package['authors']) or 'its authors'} ({license})")
    out.write("\n")
    for name, license, file in KEPT:
        text = (ROOT / file).read_text(encoding="utf-8").strip()
        out.write(f"{line}\n{name}: {license}\n{line}\n\n{text}\n\n")
    for text, names in sorted(by_text.items(), key=lambda pair: pair[1]):
        out.write(f"{line}\n{', '.join(dict.fromkeys(names))}\n{line}\n\n{text}\n\n")
    if without:
        out.write(
            f"{line}\nThese bring no notice of their own. Each may be used under the MIT or the\n"
            f"Apache-2.0 license, whose texts follow, or under the BSL-1.0, which asks for\n"
            f"none beside a program:\n\n"
        )
        out.writelines(f"  {name}\n" for name in without)
        out.write(f"{line}\n\n")
        for name, file in WHOLE.items():
            text = file.read_text(encoding="utf-8").strip()
            if name == "MIT":
                # The permission is the same for all, and the copyright is of each.
                text = text[text.index("Permission is hereby granted") :]
            out.write(f"{text}\n\n")


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    asked = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", sys.argv[1]]
    metadata = json.loads(subprocess.run(asked, cwd=ROOT, check=True, stdout=subprocess.PIPE).stdout)
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    write(inside(metadata), sys.stdout)


if __name__ == "__main__":
    main()
