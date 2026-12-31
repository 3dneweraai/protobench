// The compiler of the page, tried with Node: every example in C has to be the
// same to the last byte as the one that was built with avr-gcc on a computer.
// `node --test scripts/compiler.test.mjs`; it needs `web/avr/`.

import assert from "node:assert/strict";
import { readFile, readdir } from "node:fs/promises";
import { test } from "node:test";

import { functions, includes, source } from "../web/compiler/sketch.js";
import { here, hex } from "./page-compiler.mjs";

const read = (path) => readFile(new URL(`../${path}`, import.meta.url), "utf8");
const examples = (await readdir(new URL("../examples/", import.meta.url), { recursive: true }));
const words = (text) => text.trim().split(/\s+/);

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
test("every example in C is the same as on a computer", async (t) => {
  const written = examples.filter((path) => /^(\w+)\/\1\.c$/.test(path));
  assert.ok(written.length > 10);
  for (const path of written) {
    await t.test(path, async () => {
      const { elf, said } = await all.compile(await read(`examples/${path}`), false);
      assert.ok(elf, said);
      assert.equal(said, "");
      assert.deepEqual(words(hex(elf)), words(await read(`examples/${path.replace(/c$/, "hex")}`)));
    });
  }
});

test("every sketch compiles, with nothing to warn of, and fits", async (t) => {
  for (const path of examples.filter((path) => path.endsWith(".ino"))) {
    await t.test(path, async () => {
      const { elf, said } = await all.compile(await read(`examples/${path}`), true);
      assert.ok(elf, said);
      assert.equal(said, "");
      const bytes = (words(hex(elf)).length - 1) * 16;
      assert.ok(bytes < 32_256, `${bytes} bytes`);
    });
  }
});

test("what is wrong is said of its line", async () => {
  const c = await all.compile("int main(void) {\n  return half;\n}\n", false);
  assert.equal(c.elf, null);
  assert.match(c.said, /^main\.c:2:10: error: 'half' undeclared/m);
  const ino = await all.compile("void setup() {}\nvoid loop() { half(); }\n", true);
  assert.match(ino.said, /^sketch\.ino:2:15: error: 'half' was not declared/m);
  const none = await all.compile("#include <IRremote.h>\nvoid setup() {}\nvoid loop() {}\n", true);
  assert.match(none.said, /^sketch\.ino:1:10: fatal error: IRremote\.h: No such file or directory/m);
  const main = await all.compile("int x;\n", false);
  assert.match(main.said, /undefined reference to `main'/);
  const large = await all.compile("char all[3000];\nint main(void) { return all[1]; }\n", false);
  assert.match(large.said, /not within region `data'|will not fit in region `/);
  assert.match(large.said, /data:/);
});
