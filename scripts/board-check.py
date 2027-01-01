#!/usr/bin/env python3
"""Reads what `board-check.sh` had KiCad say of the boards of a folder, and
fails if any is not one that can be sent to a factory.

Of each: KiCad finds nothing against its rules, not even a warning, nothing
that is not joined, and nothing that is not in the schematic. And what a person
is given to send to a factory is what KiCad would give: each file is made into
a picture by a third program, gerbv, and the two pictures are the same.

    scripts/board-check.py <folder>
"""

import concurrent.futures
import json
import pathlib
import subprocess
import sys
import tempfile
import zipfile

folder = pathlib.Path(sys.argv[1])
version = (folder / "version").read_text().strip()

# Those that say that a footprint or a symbol is not as this KiCad has it: ours
# are of KiCad 9, and one before or after may have drawn it again. Of KiCad 9
# nothing is let by.
OF_ITS_LIBRARY = {
    "lib_footprint_issues",
    "lib_footprint_mismatch",
    "lib_symbol_issues",
    "lib_symbol_mismatch",
}

# How fine the pictures are, in dots for each inch: one of them is 0.025 mm.
FINE = 1000
# The layers, by how their files end.
LAYERS = [
    "F_Cu.gtl",
    "B_Cu.gbl",
    "F_Mask.gts",
    "B_Mask.gbs",
    "F_Silkscreen.gto",
    "B_Silkscreen.gbo",
    "Edge_Cuts.gm1",
    "PTH.drl",
    "NPTH.drl",
]


def is_let_by(kind):
    return version != "9.0" and kind in OF_ITS_LIBRARY


def told(found):
    where = "; ".join(item["description"] for item in found.get("items", []))
    return f"{found['severity']} {found['type']}: {found['description']} ({where})"


def of_reports(own):
    problems = []
    report = json.loads((own / "found/drc.json").read_text())
    for what in ("violations", "unconnected_items", "schematic_parity"):
        for found in report[what]:
            if not is_let_by(found["type"]):
                problems.append(f"{what}: {told(found)}")
    report = json.loads((own / "found/erc.json").read_text())
    for page in report["sheets"]:
        problems += [f"schematic: {told(v)}" for v in page["violations"] if not is_let_by(v["type"])]
    return problems


def picture(file, frame, to):
    """The picture of a layer, in the same frame as all of its board."""
    left, bottom, wide, high = (f"{side:.4f}" for side in frame)
    subprocess.run(
        ["gerbv", "-x", "png", "-D", str(FINE), "-B", "0", "-o", to, "-b", "#000000", "-f", "#ffffff"]
        + ["-O", f"{left}x{bottom}", "-W", f"{wide}x{high}", file],
        check=True,
        capture_output=True,
    )


def frame_of(edge):
    """The frame of a board in inches, from the file of its edge."""
    xs, ys = [], []
    for line in edge.read_text().splitlines():
        if line.startswith("X") and "Y" in line:
            x, y = line[1:].split("Y")
            y = y.split("I")[0].split("D")[0]
            xs.append(int(x) / 25.4e6)
            ys.append(int(y) / 25.4e6)
    left, bottom = min(xs) - 0.1, min(ys) - 0.1
    return left, bottom, max(xs) + 0.1 - left, max(ys) + 0.1 - bottom


def of_plots(own):
    problems = []
    ours, theirs = own / "gerbers", own / "found/gerbers"
    # What is in the one file that is sent is what is looked at here.
    with zipfile.ZipFile(next(own.glob("*-gerbers.zip"))) as inside:
        for name in inside.namelist():
            if inside.read(name) != (ours / name).read_bytes():
                problems.append(f"{name} is not the same in the ZIP")
        names = {name.split("-")[-1]: name for name in inside.namelist()}
    frame = frame_of(next(theirs.glob("*Edge_Cuts.gm1")))
    with tempfile.TemporaryDirectory() as pictures:
        for layer in LAYERS:
            one, other = names.get(layer), next(theirs.glob(f"*-{layer}"), None)
            if one is None or other is None:
                # A board may have no hole without copper: KiCad gives an
                # empty file, and nothing is sent.
                # The hour it was made is in there too, such as `T13:48`.
                has_none = other is None or "\nT1" not in other.read_text()
                if one is not None or layer != "NPTH.drl" or not has_none:
                    problems.append(f"{layer} is only in one: {one}, {other}")
                continue
            files = [f"{pictures}/{n}-{layer}.png" for n in ("ours", "theirs")]
            picture(ours / one, frame, files[0])
            picture(other, frame, files[1])
            # Along an edge two pictures of one thing may be a dot apart. A dot
            # that differs in the middle of others that do is a difference.
            command = ["convert", *files, "-compose", "difference", "-composite", "-threshold", "50%"]
            command += ["-morphology", "Erode", "Square:1", "-format", "%[fx:w*h*mean]", "info:"]
            differ = float(subprocess.run(command, check=True, capture_output=True, text=True).stdout)
            drawn = ["convert", files[0], "-threshold", "50%", "-format", "%[fx:w*h*mean]", "info:"]
            drawn = float(subprocess.run(drawn, check=True, capture_output=True, text=True).stdout)
            if differ > 0:
                problems.append(f"{layer} is not the one of KiCad: {differ:.0f} dots differ")
            if drawn == 0:
                problems.append(f"{layer} has nothing in it")
    return problems


def look(own):
    try:
        return [f"{own.name}: {problem}" for problem in of_reports(own) + of_plots(own)]
    except (OSError, StopIteration, subprocess.CalledProcessError) as error:
        return [f"{own.name}: was not looked at: {error!r}"]


boards = sorted(path.parent.parent for path in folder.glob("*/kicad/*.kicad_pcb"))
problems = []
if len(boards) < 18:
    problems.append(f"only {len(boards)} boards were found")
with concurrent.futures.ThreadPoolExecutor(4) as many:
    for found in many.map(look, boards):
        problems += found
print(f"KiCad {version}: {len(boards)} boards, {len(problems)} problems")
for problem in problems:
    print(problem)
sys.exit(1 if problems else 0)
