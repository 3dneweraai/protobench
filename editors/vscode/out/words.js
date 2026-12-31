"use strict";
// What the command says and what a person types, read with nothing of the
// editor: tested by themselves.
Object.defineProperty(exports, "__esModule", { value: true });
exports.Typing = void 0;
exports.reasons = reasons;
exports.complaints = complaints;
exports.shown = shown;
exports.firmwareOf = firmwareOf;
const sentence = (text) => {
    const whole = text.charAt(0).toUpperCase() + text.slice(1);
    return /[.!?]$/.test(whole) ? whole : `${whole}.`;
};
/** Why a scenario did not pass, each with the line it is about. */
function reasons(outcome) {
    if (outcome.error !== undefined) {
        return [{ line: outcome.line, text: sentence(outcome.error) }];
    }
    const { failure } = outcome;
    if (!failure)
        return [];
    const hint = failure.hint ? `\n${failure.hint}` : "";
    const heard = outcome.serial.length
        ? `\nThe last the board said:\n${outcome.serial.map((line) => `  ${line}`).join("\n")}`
        : "";
    const after = `${hint}${heard}`;
    if (!failure.missed.length) {
        return [{ line: failure.line, text: `${failure.step}${after}` }];
    }
    return failure.missed.map(({ line, expected, seen }) => ({
        line, text: `${sentence(expected)} ${sentence(seen)}\nAt ${failure.at_ms} ms.${after}`,
    }));
}
/** What the compiler complains of, where it names a line of the program. */
function complaints(said) {
    const line = /^(?:.*[\\/])?[^\\/:\s]+\.(?:ino|c|cpp):(\d+):(\d+): (?:fatal )?(error|warning): (.*)$/gm;
    return [...said.matchAll(line)].map(([, at, column, kind, text]) => ({
        line: Number(at), column: Number(column), isError: kind === "error", text: text ?? "",
    }));
}
/** What a board says, for a terminal: it is text, and moves no cursor. */
function shown(said) {
    return said
        .replace(/\r/g, "")
        .replace(/[\u0000-\u0008\u000b-\u001f\u007f-\u009f]/g, "\ufffd")
        .replace(/\n/g, "\r\n");
}
/** A line being typed in a terminal, which echoes nothing by itself. */
class Typing {
    line = "";
    /** Takes what was typed, and answers what to echo and the lines that ended. */
    take(typed) {
        // An arrow or another key with no letter.
        if (typed.startsWith("\u001b"))
            return { echo: "", lines: [] };
        let echo = "";
        const lines = [];
        for (const letter of typed.replace(/\r\n/g, "\r")) {
            if (letter === "\r" || letter === "\n") {
                lines.push(this.line);
                this.line = "";
                echo += "\r\n";
            }
            else if (letter === "\u007f" || letter === "\b") {
                if (this.line) {
                    this.line = [...this.line].slice(0, -1).join("");
                    echo += "\b \b";
                }
            }
            else if (letter >= " ") {
                this.line += letter;
                echo += letter;
            }
        }
        return { echo, lines };
    }
}
exports.Typing = Typing;
/** Whether a text is the file of a project, and what its program is called. */
function firmwareOf(text) {
    try {
        const project = JSON.parse(text);
        if (typeof project !== "object" || project === null)
            return undefined;
        const { firmware, parts } = project;
        if (typeof firmware !== "string" || !Array.isArray(parts))
            return undefined;
        // It is a file beside the project, and leads nowhere else.
        return /^[^\\/]+\.hex$/i.test(firmware) ? firmware : undefined;
    }
    catch {
        return undefined;
    }
}
