import * as assert from "node:assert/strict";
import { test } from "node:test";
import { type Outcome, Typing, complaints, firmwareOf, reasons, shown } from "../words";

const outcome: Outcome = {
  name: "It lights", line: 1, passed: false, simulated_ms: 51, serial: ["hello"],
  failure: {
    line: 5, at_ms: 51, step: "expect: {D1: lit}", hint: "It came true 20 ms later.",
    missed: [{ line: 6, expected: "D1 should be lit", seen: "it was dark" }],
  },
};

test("a failure says what should be, what was, and on which line", () => {
  assert.deepEqual(reasons(outcome), [{
    line: 6,
    text: "D1 should be lit. It was dark.\nAt 51 ms.\nIt came true 20 ms later.\nThe last the board said:\n  hello",
  }]);
  const { failure: _, ...rest } = outcome;
  assert.deepEqual(reasons({ ...rest, error: "the chip stopped" }), [{ line: 1, text: "The chip stopped." }]);
  assert.deepEqual(reasons({ ...rest, passed: true }), []);
});

test("what the compiler complains of is found by its line", () => {
  const said = "blink.c is newer\n/tmp/x/program.c:12:5: error: 'PORTZ' undeclared\n"
    + "C:\\Temp\\sketch.ino:3:1: warning: unused\nprogram.c:12: note: again\n";
  assert.deepEqual(complaints(said), [
    { line: 12, column: 5, isError: true, text: "'PORTZ' undeclared" },
    { line: 3, column: 1, isError: false, text: "unused" },
  ]);
});

test("what a board says moves no cursor", () => {
  assert.equal(shown("T\t= 5\r\n\u001b[31mred\n"), "T\t= 5\r\n\ufffd[31mred\r\n");
});

test("a line is typed with its mistakes mended", () => {
  const typing = new Typing();
  assert.deepEqual(typing.take("om\u007f"), { echo: "om\b \b", lines: [] });
  assert.deepEqual(typing.take("\u001b[A"), { echo: "", lines: [] });
  assert.deepEqual(typing.take("n\r"), { echo: "n\r\n", lines: ["on"] });
  assert.deepEqual(typing.take("\u007f"), { echo: "", lines: [] });
  assert.deepEqual(typing.take("a\r\nb\r"), { echo: "a\r\nb\r\n", lines: ["a", "b"] });
});

test("a project is told from any other file, and its program is beside it", () => {
  assert.equal(firmwareOf('{"firmware": "blink.hex", "parts": []}'), "blink.hex");
  for (const text of ["", "[]", "null", '{"name": "x"}', '{"firmware": "../a.hex", "parts": []}',
    '{"firmware": "a.sh", "parts": []}']) {
    assert.equal(firmwareOf(text), undefined, text);
  }
});
