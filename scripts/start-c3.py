#!/usr/bin/env python3
"""Makes crates/app/assets/start-c3.hex out of start-c3.s beside it.

    docker run --rm -v "$PWD:/repo" -w /repo --entrypoint python3 protobench-esp-tools scripts/start-c3.py

It needs the assembler of the ESP32 core, which is in that image
(tools/esp-tools), and nothing else.
"""
import glob
import hashlib
import pathlib
import subprocess
import tempfile

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "crates/app/assets"
# Where it is put in the memory of the chip, far from what the ROM uses.
AT = 0x403C0000

tools = glob.glob("/opt/arduino/data/packages/esp32/tools/esp-rv32/*/bin")[0]
with tempfile.TemporaryDirectory() as made:
    made = pathlib.Path(made)
    run = lambda tool, *args: subprocess.run([f"{tools}/riscv32-esp-elf-{tool}", *map(str, args)], check=True)
    run("as", "-march=rv32imc_zicsr", "-o", made / "start.o", ASSETS / "start-c3.s")
    run("objcopy", "-O", "binary", "-j", ".text", made / "start.o", made / "start.bin")
    code = (made / "start.bin").read_bytes()
code += bytes(-len(code) % 4)

# The image as the ROM reads it: one piece, where it begins, the chip it is
# for, the sum of its bytes at the end of a line of 16, and the hash of it all.
image = bytes([0xE9, 1, 2, 0x20]) + AT.to_bytes(4, "little")
image += bytes([0xEE, 0, 0, 0, 5, 0]) + bytes(9) + b"\1"
image += AT.to_bytes(4, "little") + len(code).to_bytes(4, "little") + code
total = 0xEF
for byte in code:
    total ^= byte
image += bytes(15 - len(image) % 16) + bytes([total])
image += hashlib.sha256(image).digest()

lines = []
for at in range(0, len(image), 16):
    record = bytes([16]) + at.to_bytes(2, "big") + b"\0" + image[at : at + 16]
    lines.append(f":{record.hex()}{-sum(record) & 255:02x}".upper())
(ASSETS / "start-c3.hex").write_text("\n".join([*lines, ":00000001FF"]) + "\n")
