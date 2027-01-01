// The compiler of the page, tried with Node: every example in C has to be the
// same to the last byte as the same GCC makes it on a computer. An avr-gcc of a
// distribution is not that one: Debian's has fixes of after the release.
// `node --test scripts/compiler.test.mjs`; it needs `web/avr/`. To compare, it
// needs the image of tools/avr-tools too, and `PROTOBENCH_NATIVE`, the folder
// of what `docker build --target native --output <folder> tools/avr-web` makes.

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { copyFile, mkdtemp, readFile, readdir, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { test } from "node:test";

import { KEPT } from "../web/compiler/kept.js";
import { functions, includes, source } from "../web/compiler/sketch.js";
import { here, hex } from "./page-compiler.mjs";

const read = (path) => readFile(new URL(`../${path}`, import.meta.url), "utf8");
const examples = (await readdir(new URL("../examples/", import.meta.url), { recursive: true }));
/// What is in the flash, whatever lines the file has it in.
const bytes = (text) => text.trim().split(/\s+/).filter((line) => line.slice(7, 9) === "00").flatMap((line) => {
  const at = parseInt(line.slice(3, 7), 16);
  return [...Buffer.from(line.slice(9, -2), "hex")].map((byte, n) => `${(at + n).toString(16)}: ${byte.toString(16)}`);
});

test("what a sketch declares ahead is what the Arduino IDE does", () => {
  const code = `// void no() { }
#define LED 13
struct Point { int x; };
Call later = blink;
const char *names[] = {"a{", "b}"};
void setup() { blink(); }
void loop() { twice<int>(2); }
Point make(int x) { return Point{x}; }
template <typename T> T twice(T a) { return a * 2; }
void def(int a = 3) { (void)a; }
#ifdef NOTHING
void hidden(None t) { }
#endif
ISR(TIMER2_OVF_vect) { }
class Box { public: void put() { } };
void blink() { digitalWrite(LED, '}'); /* } */ }
`;
  assert.deepEqual(functions(code).map(({ name }) => name), ["setup", "loop", "make", "hidden", "blink"]);
  const lines = source(code).split("\n");
  assert.deepEqual(lines.slice(0, 2), ["#include <Arduino.h>", '#line 1 "sketch.ino"']);
  // Before what first names one of them, and the lines go on as they were.
  const at = lines.indexOf("void setup();");
  assert.equal(lines[at - 1], "struct Point { int x; };");
  assert.deepEqual(lines.slice(at, at + 9), ["void setup();", "void loop();", "Point make(int x);",
    "#ifdef NOTHING", "void hidden(None t);", "#endif", "void blink();", '#line 4 "sketch.ino"', "Call later = blink;"]);
  assert.equal(source("#include <Arduino.h>\nint x;\n"), '#line 1 "sketch.ino"\n#include <Arduino.h>\nint x;\n');
  assert.deepEqual(includes('// #include <No.h>\n # include <Servo.h> // yes\n#include "Wire.h"\n'), ["Servo.h", "Wire.h"]);
});

const all = here();
const native = process.env.PROTOBENCH_NATIVE;
// On GitHub nothing is left out.
const skip = !native && !process.env.CI && "PROTOBENCH_NATIVE does not say where the GCC to compare with is";
test("every example in C is the same as on a computer", { skip }, async (t) => {
  const written = examples.filter((path) => /^(\w+)\/\1\.c$/.test(path));
  assert.ok(written.length > 10);
  const folder = await mkdtemp(join(tmpdir(), "protobench-c-"));
  for (const path of written) await copyFile(new URL(`../examples/${path}`, import.meta.url), join(folder, basename(path)));
  // As crates/app/src/firmware/here.rs does, with `cc1` from that folder,
  // which does not know where Debian keeps the headers.
  execFileSync("docker", ["run", "--rm", "--network", "none", "-v", `${folder}:/work`, "-v", `${native}:/native:ro`, "-w", "/work",
    "-u", `${process.getuid()}:${process.getgid()}`, "protobench-avr-tools", "sh", "-ec", `for source in *.c; do
      avr-gcc -B/native/ -mmcu=atmega328p -DF_CPU=16000000UL -Os -g -std=gnu11 -Wall \\
        -isystem /usr/lib/gcc/avr/14.2.0/include -isystem /usr/lib/avr/include -o one.elf $source
      avr-objcopy -O ihex -R .eeprom one.elf \${source%.c}.hex
    done`]);
  for (const path of written) {
    await t.test(path, async () => {
      const { elf, said } = await all.compile(await read(`examples/${path}`), false);
      assert.ok(elf, said);
      assert.equal(said, "");
      const theirs = await readFile(join(folder, basename(path).replace(/c$/, "hex")), "utf8");
      assert.deepEqual(bytes(hex(elf)), bytes(theirs));
    });
  }
  await rm(folder, { recursive: true });
});

test("every library of the container is here, with what a sketch includes", { skip: !process.env.CI && "web/avr/ may be of before the last one" }, async () => {
  const lines = (await read("tools/avr-tools/Dockerfile")).matchAll(/^ {4}'([^@']+)@([^|']+)\|([^|']+)\|[^|']+' \\$/gm);
  const { version } = KEPT;
  const { libraries } = JSON.parse(await read(`web/avr/${version}/files.json`));
  const asked = [...lines].map(([, name, version, header]) => ({ name, version, header }));
  assert.ok(asked.length > 20);
  for (const { name, version, header } of asked) {
    const there = libraries.find((one) => one.name === name);
    assert.equal(there?.version, version, name);
    assert.ok(there.headers.includes(header), `${name} has no ${header}`);
  }
});

test("every sketch compiles, with nothing to warn of, and fits", async (t) => {
  for (const path of examples.filter((path) => path.endsWith(".ino"))) {
    await t.test(path, async () => {
      const { elf, said } = await all.compile(await read(`examples/${path}`), true);
      assert.ok(elf, said);
      assert.equal(said, "");
      const { length } = bytes(hex(elf));
      assert.ok(length > 400 && length <= 32_256, `${length} bytes`);
    });
  }
});

test("a sketch for a Nano has the pins of a Nano", async () => {
  const pins = "void setup() { Serial.begin(9600); Serial.println(NUM_ANALOG_INPUTS); }\n"
    + "#ifdef ARDUINO_AVR_NANO\nvoid loop() { Serial.println(analogRead(A7)); }\n#endif\n";
  const nano = await all.compile(pins, true, "ARDUINO_AVR_NANO", "eightanaloginputs");
  assert.ok(nano.elf, nano.said);
  assert.equal(nano.said, "");
  // For an Uno it has no loop(), and one that is not here is not guessed.
  assert.equal((await all.compile(pins, true)).elf, null);
  assert.match((await all.compile(pins, true, "ARDUINO_AVR_MEGA2560", "mega")).said, /no variant mega/);
});

test("what is wrong is said of its line", async () => {
  const c = await all.compile("int main(void) {\n  return half;\n}\n", false);
  assert.equal(c.elf, null);
  assert.match(c.said, /^main\.c:2:10: error: 'half' undeclared/m);
  const ino = await all.compile("void setup() {}\nvoid loop() { half(); }\n", true);
  assert.match(ino.said, /^sketch\.ino:2:15: error: 'half' was not declared/m);
  const none = await all.compile("#include <PubSubClient.h>\nvoid setup() {}\nvoid loop() {}\n", true);
  assert.match(none.said, /^sketch\.ino:1:10: fatal error: PubSubClient\.h: No such file or directory/m);
  const main = await all.compile("int x;\n", false);
  assert.match(main.said, /undefined reference to `main'/);
  const large = await all.compile("char all[3000];\nint main(void) { return all[1]; }\n", false);
  assert.match(large.said, /not within region `data'|will not fit in region `/);
  assert.match(large.said, /data:/);
});
