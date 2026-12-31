"use strict";
var __createBinding = (this && this.__createBinding) || (Object.create ? (function(o, m, k, k2) {
    if (k2 === undefined) k2 = k;
    var desc = Object.getOwnPropertyDescriptor(m, k);
    if (!desc || ("get" in desc ? !m.__esModule : desc.writable || desc.configurable)) {
      desc = { enumerable: true, get: function() { return m[k]; } };
    }
    Object.defineProperty(o, k2, desc);
}) : (function(o, m, k, k2) {
    if (k2 === undefined) k2 = k;
    o[k2] = m[k];
}));
var __setModuleDefault = (this && this.__setModuleDefault) || (Object.create ? (function(o, v) {
    Object.defineProperty(o, "default", { enumerable: true, value: v });
}) : function(o, v) {
    o["default"] = v;
});
var __importStar = (this && this.__importStar) || (function () {
    var ownKeys = function(o) {
        ownKeys = Object.getOwnPropertyNames || function (o) {
            var ar = [];
            for (var k in o) if (Object.prototype.hasOwnProperty.call(o, k)) ar[ar.length] = k;
            return ar;
        };
        return ownKeys(o);
    };
    return function (mod) {
        if (mod && mod.__esModule) return mod;
        var result = {};
        if (mod != null) for (var k = ownKeys(mod), i = 0; i < k.length; i++) if (k[i] !== "default") __createBinding(result, mod, k[i]);
        __setModuleDefault(result, mod);
        return result;
    };
})();
Object.defineProperty(exports, "__esModule", { value: true });
const assert = __importStar(require("node:assert/strict"));
const node_test_1 = require("node:test");
const words_1 = require("../words");
const outcome = {
    name: "It lights", line: 1, passed: false, simulated_ms: 51, serial: ["hello"],
    failure: {
        line: 5, at_ms: 51, step: "expect: {D1: lit}", hint: "It came true 20 ms later.",
        missed: [{ line: 6, expected: "D1 should be lit", seen: "it was dark" }],
    },
};
(0, node_test_1.test)("a failure says what should be, what was, and on which line", () => {
    assert.deepEqual((0, words_1.reasons)(outcome), [{
            line: 6,
            text: "D1 should be lit. It was dark.\nAt 51 ms.\nIt came true 20 ms later.\nThe last the board said:\n  hello",
        }]);
    const { failure: _, ...rest } = outcome;
    assert.deepEqual((0, words_1.reasons)({ ...rest, error: "the chip stopped" }), [{ line: 1, text: "The chip stopped." }]);
    assert.deepEqual((0, words_1.reasons)({ ...rest, passed: true }), []);
});
(0, node_test_1.test)("what the compiler complains of is found by its line", () => {
    const said = "blink.c is newer\n/tmp/x/program.c:12:5: error: 'PORTZ' undeclared\n"
        + "C:\\Temp\\sketch.ino:3:1: warning: unused\nprogram.c:12: note: again\n";
    assert.deepEqual((0, words_1.complaints)(said), [
        { line: 12, column: 5, isError: true, text: "'PORTZ' undeclared" },
        { line: 3, column: 1, isError: false, text: "unused" },
    ]);
});
(0, node_test_1.test)("what a board says moves no cursor", () => {
    assert.equal((0, words_1.shown)("T\t= 5\r\n\u001b[31mred\n"), "T\t= 5\r\n\ufffd[31mred\r\n");
});
(0, node_test_1.test)("a line is typed with its mistakes mended", () => {
    const typing = new words_1.Typing();
    assert.deepEqual(typing.take("om\u007f"), { echo: "om\b \b", lines: [] });
    assert.deepEqual(typing.take("\u001b[A"), { echo: "", lines: [] });
    assert.deepEqual(typing.take("n\r"), { echo: "n\r\n", lines: ["on"] });
    assert.deepEqual(typing.take("\u007f"), { echo: "", lines: [] });
    assert.deepEqual(typing.take("a\r\nb\r"), { echo: "a\r\nb\r\n", lines: ["a", "b"] });
});
(0, node_test_1.test)("a project is told from any other file, and its program is beside it", () => {
    assert.equal((0, words_1.firmwareOf)('{"firmware": "blink.hex", "parts": []}'), "blink.hex");
    for (const text of ["", "[]", "null", '{"name": "x"}', '{"firmware": "../a.hex", "parts": []}',
        '{"firmware": "a.sh", "parts": []}']) {
        assert.equal((0, words_1.firmwareOf)(text), undefined, text);
    }
});
