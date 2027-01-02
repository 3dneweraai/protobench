# What a new project on a board with an ESP32-C3 starts with, in
# `start-c3.hex`: it does nothing, for ever. The ROM loads it as it would load a
# bootloader, and leaves the watchdogs of the start on: here they are put off.
# `scripts/start-c3.py` makes the one from the other.
    .option norvc
start:
    # That of the part that is always on, and the one over it.
    li   t0, 0x60008000
    li   t1, 0x50d83aa1
    sw   t1, 0xa8(t0)
    sw   zero, 0x90(t0)
    li   t1, 0x8f1d312a
    sw   t1, 0xb0(t0)
    lw   t1, 0xac(t0)
    li   t2, 0x80000000
    or   t1, t1, t2
    sw   t1, 0xac(t0)
    # That of the first group of timers.
    li   t0, 0x6001f000
    li   t1, 0x50d83aa1
    sw   t1, 0x64(t0)
    sw   zero, 0x48(t0)
rest:
    wfi
    j    rest
