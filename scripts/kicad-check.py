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


def is_older(found):
    """Whether it is KiCad 8 saying that a symbol is not drawn as in its own
    library: these four were changed in KiCad 9, and one file has one of the
    two. Nothing else is let by."""
    if version != "8.0" or found["type"] != "lib_symbol_issues":
        return False
    changed = ("LED", "PN2222A", "Thermistor_NTC", "Motor_Servo")
    return any(f"'{name}' has been modified" in found["description"] for name in changed)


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
    if sheet.parent.parent.name == "clean":
        report = json.loads(sheet.with_suffix(".erc.json").read_text())
        for page in report["sheets"]:
            for found in page["violations"]:
                if is_older(found):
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
