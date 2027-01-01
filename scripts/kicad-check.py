#!/usr/bin/env python3
"""Reads what `kicad-check.sh` had KiCad say of a folder of exports, and fails
if it is not what Protobench says of them.

Of each: KiCad joins the same pins, knows the same parts, with a footprint of
its own that has a pad for each pin. Of those in `clean`, which are circuits
that make sense, it also has nothing to say, not even a warning.

    scripts/kicad-check.py <folder>
"""

import json
import pathlib
import re
import sys
import zipfile

folder = pathlib.Path(sys.argv[1])
version = (folder / "version").read_text().strip()
problems = []


def read(path):
    """The lists of a file, as lists."""
    open_lists = [[]]
    token = re.compile(r'"((?:[^"\\]|\\.)*)"|([()])|([^\s()"]+)', re.S)
    for text, bracket, word in token.findall(path.read_text()):
        if bracket == "(":
            open_lists.append([])
        elif bracket == ")":
            done = open_lists.pop()
            open_lists[-1].append(done)
        else:
            open_lists[-1].append(text or word)
    return open_lists[0][0]


def every(one, head):
    return [item for item in one if isinstance(item, list) and item[:1] == [head]]


def own(one, head):
    found = every(one, head)
    return found[0][1] if found and len(found[0]) > 1 else ""


def circuit(path):
    """The pins that are joined, and what each part is."""
    all_of_it = read(path)
    nets = set()
    for net in every(every(all_of_it, "nets")[0], "net"):
        pins = frozenset((own(n, "ref"), own(n, "pin")) for n in every(net, "node"))
        if len(pins) > 1:
            nets.add(pins)
    parts = {}
    for part in every(every(all_of_it, "components")[0], "comp"):
        parts[own(part, "ref")] = (own(part, "value"), own(part, "footprint"))
    return nets, parts


# What was drawn or described again from one KiCad to the next, with its pins
# where they were. One file has one of the two, that of KiCad 9, and the others
# say that it is not the one in their library. Nothing else is let by.
CHANGED = {
    "8.0": ("lib_symbol_issues", ("LED", "PN2222A", "Thermistor_NTC", "Motor_Servo")),
    "10.0": ("lib_symbol_mismatch", ("R_Potentiometer",)),
}


def is_changed(found):
    kind, names = CHANGED.get(version, ("", ()))
    told = found["description"]
    return found["type"] == kind and any(told.startswith(f"Symbol '{n}'") for n in names)


pads = {}
for file in (folder / "footprints").iterdir():
    pads[file.name] = set(re.findall(r'\(pad\s+"([^"]*)"', file.read_text()))

sheets = sorted(folder.glob("*/*/*.kicad_sch"))
if len(sheets) < 50:
    problems.append(f"only {len(sheets)} schematics were found")
warnings = 0
for sheet in sheets:
    name = f"{sheet.parent.parent.name}/{sheet.parent.name}"
    ours, our_parts = circuit(sheet.with_suffix(".net"))
    theirs, their_parts = circuit(sheet.with_suffix(".kicad.net"))
    for net in ours - theirs:
        problems.append(f"{name}: KiCad does not join {sorted(net)}")
    for net in theirs - ours:
        problems.append(f"{name}: only KiCad joins {sorted(net)}")
    if our_parts != their_parts:
        problems.append(f"{name}: KiCad has the parts {their_parts}, and not {our_parts}")
    for net in theirs:
        for reference, pin in net:
            footprint = their_parts.get(reference, ("", ""))[1]
            if pin not in pads.get(footprint, set()):
                problems.append(f"{name}: {footprint} has no pad {pin}, of {reference}")
    # What a browser gives in one file is what is in the folder.
    with zipfile.ZipFile(sheet.parent / "all.zip") as inside:
        for entry in inside.infolist():
            # Its folder is told in the ZIP, and is the one it is in here.
            file = sheet.parent.joinpath(*pathlib.PurePosixPath(entry.filename).parts[1:])
            if inside.read(entry) != file.read_bytes():
                problems.append(f"{name}: {entry.filename} is not the same in the ZIP")
        if len(inside.infolist()) < 4:
            problems.append(f"{name}: the ZIP has only {inside.namelist()}")
    if sheet.parent.parent.name == "clean":
        report = json.loads(sheet.with_suffix(".erc.json").read_text())
        for page in report["sheets"]:
            for found in page["violations"]:
                if is_changed(found):
                    continue
                warnings += 1
                where = "; ".join(item["description"] for item in found["items"])
                problems.append(
                    f"{name}: {found['severity']} {found['type']}: {found['description']} ({where})"
                )

print(f"KiCad {version}: {len(sheets)} schematics, {warnings} warnings and errors")
for problem in problems:
    print(problem)
sys.exit(1 if problems else 0)
