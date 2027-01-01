"""Packs what the compiler of the page compiles with.

It runs in the container of tools/avr-tools, whose avr-gcc is the one that was
built to WebAssembly, and leaves in a folder:

- `c.tar.gz`: the headers and the C library of the chip;
- `arduino.tar.gz`: the Arduino core, compiled, and its headers;
- one of these for each library, so that a sketch asks only for its own;
- for each chip after the first, one more of each of those with what is
  compiled for it, so that only who is on a board with it asks for that;
- `files.json`: what each holds, which library needs which, and where the
  sources of all of it are;
- `LICENSE-*.txt`: what all of it is given under.

A library whose author lets nobody give it to others is not packed. The index
says where the Arduino library index keeps it, and the browser of the person
gets it from there and compiles it.
"""

import gzip
import hashlib
import io
import json
import re
import subprocess
import sys
import tarfile
from concurrent.futures import ThreadPoolExecutor
from os import cpu_count
from pathlib import Path

OUT = Path(sys.argv[1])
WORK = Path("/tmp/pack")
GCC = Path("/usr/lib/gcc/avr/14.2.0")
AVR = Path("/usr/lib/avr")
CORE = next(Path("/opt/arduino/data/packages/arduino/hardware/avr").iterdir())
LIBRARIES = Path("/opt/arduino/user/libraries")
HEADERS = {".h", ".hpp", ".hh", ".inc", ".inl"}
SOURCES = {".c", ".cpp", ".S"}

# Where the ones that are not packed are, by what a sketch includes.
ELSEWHERE = {
    "LiquidCrystal_I2C.h": "https://downloads.arduino.cc/libraries/github.com/marcoschwartz/LiquidCrystal_I2C-1.1.2.zip",
    "NewPing.h": "https://downloads.arduino.cc/libraries/bitbucket.org/teckel12/NewPing-1.9.7.zip",
}

# The texts of what is packed, and of the compiler itself. The one of a library
# goes in its pack too.
COMMON = Path("/usr/share/common-licenses")
LICENSES = {"GPL-2": COMMON / "GPL-2", "GPL-3": COMMON / "GPL-3", "LGPL-2.1": COMMON / "LGPL-2.1",
            "LGPL-3": COMMON / "LGPL-3", "avr-libc": Path("/usr/share/doc/avr-libc/copyright"),
            "gcc-avr": Path("/usr/share/doc/gcc-avr/copyright"), "emscripten": Path("/licenses/emscripten")}
ARDUINO = "https://downloads.arduino.cc/libraries/library_index.json.gz"
IS_LICENSE = re.compile(r"(licen[sc]e|copying)", re.IGNORECASE)

# The chips of the boards: the family each is compiled and linked as, the
# variant of the Arduino core that has its pins, a board that has it, and the
# headers only it has. The packs with no name of a chip are of the first.
CHIPS = {
    "atmega328p": ("avr5", "standard", "ARDUINO_AVR_UNO", ["iom328p.h"]),
    "atmega2560": ("avr6", "mega", "ARDUINO_AVR_MEGA2560", ["iom2560.h", "iomxx0_1.h"]),
}
FIRST = next(iter(CHIPS))

# As the Arduino IDE compiles for a board, but for the optimization at link
# time, which needs one program to start another, and for the lines of files
# that are not of the person.
FLAGS = "-Os -w -ffunction-sections -fdata-sections -DF_CPU=16000000L -DARDUINO=10607 -DARDUINO_ARCH_AVR".split()
CPP = "-std=gnu++11 -fpermissive -fno-exceptions -fno-threadsafe-statics -Wno-error=narrowing".split()
C = ["-std=gnu11"]


def run(*command):
    done = subprocess.run([str(word) for word in command], capture_output=True, text=True)
    if done.returncode:
        sys.exit(f"{' '.join(map(str, command))}\n{done.stderr}")
    return done.stdout


def sources(folder):
    """The sources of a library: all under `src`, or the ones at its top."""
    inside = folder / "src"
    if inside.is_dir():
        found = [path for path in inside.rglob("*") if "examples" not in path.parts]
    else:
        found = [*folder.glob("*"), *folder.glob("utility/*")]
    # What the container compiled ahead is by the name of the chip.
    return sorted(path for path in found if path.is_file() and "atmega328p" not in path.parts)


def root(folder):
    return folder / "src" if (folder / "src").is_dir() else folder


def flags(chip):
    return [*FLAGS, f"-mmcu={chip}", f"-D{CHIPS[chip][2]}"]


def compile_all(chip, name, files, includes, pool):
    """Compiles sources into one archive, and answers it with every header
    that they reached."""
    made = WORK / chip / name
    made.mkdir(parents=True)
    where = [f"-I{path}" for path in includes]

    def one(numbered):
        n, path = numbered
        target = made / f"{n}-{path.name}.o"
        compiler = ["avr-g++", *CPP] if path.suffix == ".cpp" else ["avr-gcc", *(C if path.suffix == ".c" else [])]
        run(*compiler, *flags(chip), *where, "-MD", "-MF", f"{target}.d", "-c", path, "-o", target)
        reached = Path(f"{target}.d").read_text().replace("\\\n", " ").split()[1:]
        # A file with nothing for this chip in it, as many have, is left out.
        return target, reached

    done = list(pool.map(one, enumerate(files)))
    archive = made / f"lib{name}.a"
    if done:
        run("avr-ar", "rcsD", archive, *(target for target, _ in done))
        run("avr-strip", "--strip-debug", "--enable-deterministic-archives", archive)
    return (archive if done else None), {Path(path).resolve() for _, all in done for path in all}


def pack(name, files):
    """Files by where they go, in one archive that is the same every time."""
    plain = io.BytesIO()
    with tarfile.open(fileobj=plain, mode="w", format=tarfile.USTAR_FORMAT) as tar:
        for place in sorted(files):
            body = files[place] if isinstance(files[place], bytes) else Path(files[place]).read_bytes()
            told = tarfile.TarInfo(place)
            told.size = len(body)
            tar.addfile(told, io.BytesIO(body))
    packed = gzip.compress(plain.getvalue(), 9, mtime=0)
    (OUT / f"{name}.tar.gz").write_bytes(packed)
    return {"file": f"{name}.tar.gz", "size": len(packed), "whole": len(plain.getvalue())}


def under(folder, place, keep=lambda path: True):
    return {f"{place}/{path.relative_to(folder)}": path
            for path in folder.rglob("*") if path.is_file() and keep(path)}


def c_files():
    # Of the hundreds of chips, the headers of ours.
    io_of_another = re.compile(r"^(io[a-z]*\d.*|iox.*|iom?3000|iotn.*|ioa.*|iocan.*|iousb.*|iopwm.*|io90.*)\.h$")
    ours = {"io.h", *(name for _, _, _, names in CHIPS.values() for name in names)}
    files = under(GCC / "include", "gcc/include")
    files |= under(AVR / "include", "avr/include",
                   lambda path: path.name in ours or path.parent.name != "avr" or not io_of_another.match(path.name))
    return files | c_library(FIRST)


def c_library(chip):
    """What a program for a chip is linked with."""
    family = CHIPS[chip][0]
    files = {}
    for name in ("libc.a", "libm.a", "libprintf_flt.a", "libprintf_min.a", "libscanf_flt.a", "libscanf_min.a",
                 f"crt{chip}.o", f"lib{chip}.a"):
        files[f"lib/{name}"] = AVR / "lib" / family / name
    libgcc = WORK / f"libgcc-{chip}.a"
    libgcc.write_bytes((GCC / family / "libgcc.a").read_bytes())
    run("avr-strip", "--strip-debug", "--enable-deterministic-archives", libgcc)
    files["lib/libgcc.a"] = libgcc
    # What the linker goes by, as it says it.
    said = run("avr-ld", f"-m{family}", "--verbose")
    files[f"lib/{family}.ld"] = said.split("=" * 50)[1].strip().encode() + b"\n"
    return files


def fetched(address):
    return subprocess.run(["curl", "-fsSL", "--retry", "5", "--retry-all-errors", address],
                          capture_output=True, check=True).stdout


def debian(package, what, license):
    version = run("dpkg-query", "-W", "-f", "${source:Version}", package)
    return {"name": what, "version": version, "license": license,
            "url": f"https://snapshot.debian.org/package/{package}/{version}/"}


def source(name, version, license, entry):
    kind, sha256 = entry["checksum"].split(":")
    if kind != "SHA-256":
        sys.exit(f"{name} is told by {kind}")
    return {"name": name, "version": version, "license": license, "url": entry["url"], "sha256": sha256}


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    WORK.mkdir(parents=True)
    index = {"gcc": run("avr-gcc", "-dumpfullversion").strip(), "core": CORE.name, "packs": {}, "chips": {}, "libraries": []}
    index["packs"]["c"] = pack("c", c_files())
    others = [chip for chip in CHIPS if chip != FIRST]
    for chip in others:
        index["chips"][chip] = {"packs": {"c": pack(f"c-{chip}", c_library(chip))}, "libraries": {}}

    core = CORE / "cores/arduino"
    base = {chip: [core, CORE / "variants" / variant] for chip, (_, variant, _, _) in CHIPS.items()}
    with ThreadPoolExecutor(cpu_count()) as pool:
        compiled = [path for path in sources(core) if path.suffix in SOURCES]
        archive, _ = compile_all(FIRST, "core", compiled, base[FIRST], pool)
        files = under(core, "core", lambda path: path.suffix not in SOURCES)
        files |= under(CORE / "variants/standard", "variant")
        files["lib/libcore.a"] = archive
        index["packs"]["arduino"] = pack("arduino", files)
        for chip in others:
            archive, _ = compile_all(chip, "core", compiled, base[chip], pool)
            variant = CHIPS[chip][1]
            files = {"lib/libcore.a": archive, **under(CORE / "variants" / variant, f"variants/{variant}")}
            index["chips"][chip]["packs"]["arduino"] = pack(f"arduino-{chip}", files)

        platforms = [platform for package in json.loads(Path("/opt/arduino/data/package_index.json").read_text())["packages"]
                     for platform in package["platforms"]]
        entry = next(one for one in platforms if (one["architecture"], one["version"]) == ("avr", CORE.name))
        index["sources"] = [
            debian("gcc-avr", "libgcc, and the headers of GCC", "GPL-3.0-or-later WITH GCC-exception-3.1"),
            debian("avr-libc", "avr-libc", "BSD-3-Clause"),
            source("Arduino AVR Boards, with EEPROM, SPI, SoftwareSerial and Wire", CORE.name, "LGPL-2.1-or-later", entry),
        ]
        published = {(one["name"], one["version"]): one
                     for one in json.loads(gzip.decompress(fetched(ARDUINO)))["libraries"]}

        kept = [line.split("|") for line in Path("/opt/arduino/libraries").read_text().splitlines()]
        every = {folder.name: folder for folder in (CORE / "libraries").iterdir() if folder.name != "HID"}
        told = {name: (name, CORE.name, f"{name}.h", "LGPL-2.1-or-later") for name in every}
        named = {}
        for folder in LIBRARIES.iterdir():
            properties = dict(line.split("=", 1) for line in
                              (folder / "library.properties").read_text(errors="replace").splitlines() if "=" in line)
            named[properties["name"].strip()] = folder
        for asked, header, license in kept:
            name, version = asked.split("@")
            every[named[name].name] = named[name]
            told[named[name].name] = (name, version, header, license)

        roots = {name: root(folder).resolve() for name, folder in every.items()}
        for name, folder in sorted(every.items()):
            title, version, header, license = told[name]
            files = sources(folder)
            compiled = [path for path in files if path.suffix in SOURCES]
            archive, reached = compile_all(FIRST, name, compiled, [*base[FIRST], *roots.values()], pool)
            reached |= {Path(path).resolve() for path in run(
                "avr-g++", *CPP, *flags(FIRST), *(f"-I{path}" for path in [*base[FIRST], *roots.values()]), "-M",
                "-include", "Arduino.h", "-x", "c++", roots[name] / header,
            ).replace("\\\n", " ").split()[1:]}
            needs = sorted(other for other, place in roots.items()
                           if other != name and any(path.is_relative_to(place) for path in reached))
            one = {"name": title, "id": name, "version": version, "license": license,
                   "headers": sorted(path.name for path in files
                                     if path.suffix in HEADERS and path.parent.resolve() == roots[name]),
                   "needs": needs}
            if header in ELSEWHERE:
                body = fetched(ELSEWHERE[header])
                one["from"] = {"url": ELSEWHERE[header], "size": len(body), "sha256": hashlib.sha256(body).hexdigest()}
            else:
                packed = {f"libraries/{name}/{path.resolve().relative_to(roots[name])}": path
                          for path in files if path.suffix in HEADERS}
                # Who made it and under what, with it.
                for path in folder.iterdir():
                    if IS_LICENSE.match(path.name):
                        packed[f"libraries/{name}/{path.name}"] = LICENSES[name] = path
                if (title, version) in published:
                    index["sources"].append(source(title, version, license, published[title, version]))
                if archive:
                    packed[f"lib/lib{name}.a"] = archive
                one["archive"] = bool(archive)
                one["pack"] = pack(f"library-{name}", packed)
                for chip in others if archive else []:
                    own, _ = compile_all(chip, name, compiled, [*base[chip], *roots.values()], pool)
                    index["chips"][chip]["libraries"][name] = pack(f"library-{name}-{chip}", {f"lib/lib{name}.a": own})
            index["libraries"].append(one)
            print(name, needs, one.get("pack", one.get("from")), flush=True)
    for name, path in LICENSES.items():
        (OUT / f"LICENSE-{name}.txt").write_bytes(path.read_bytes())
    (OUT / "files.json").write_text(json.dumps(index, indent=1) + "\n")


main()
