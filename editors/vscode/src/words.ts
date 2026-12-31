// What the command says and what a person types, read with nothing of the
// editor: tested by themselves.

export interface Flaw { line: number; said: string }

/** What `protobench test --list` answers. */
export interface Listing {
  files: { file: string; flaws: Flaw[]; scenarios: { name: string; line: number }[] }[];
}

/** What `protobench test --json` writes. */
export interface Report {
  project: string;
  passed: boolean;
  files: { file: string; flaws: Flaw[]; scenarios: Outcome[] }[];
}

export interface Outcome {
  name: string;
  line: number;
  passed: boolean;
  simulated_ms: number;
  serial: string[];
  error?: string;
  failure?: {
    line: number;
    at_ms: number;
    step: string;
    missed: { line: number; expected: string; seen: string }[];
    hint: string | null;
  };
}

/** Something to say about a line of a file, from 1. */
export interface Said { line: number; text: string }

const sentence = (text: string): string => {
  const whole = text.charAt(0).toUpperCase() + text.slice(1);
  return /[.!?]$/.test(whole) ? whole : `${whole}.`;
};

/** Why a scenario did not pass, each with the line it is about. */
export function reasons(outcome: Outcome): Said[] {
  if (outcome.error !== undefined) {
    return [{ line: outcome.line, text: sentence(outcome.error) }];
  }
  const { failure } = outcome;
  if (!failure) return [];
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

export interface Complaint extends Said { column: number; isError: boolean }

/** What the compiler complains of, where it names a line of the program. */
export function complaints(said: string): Complaint[] {
  const line = /^(?:.*[\\/])?[^\\/:\s]+\.(?:ino|c|cpp):(\d+):(\d+): (?:fatal )?(error|warning): (.*)$/gm;
  return [...said.matchAll(line)].map(([, at, column, kind, text]) => ({
    line: Number(at), column: Number(column), isError: kind === "error", text: text ?? "",
  }));
}

/** What a board says, for a terminal: it is text, and moves no cursor. */
export function shown(said: string): string {
  return said
    .replace(/\r/g, "")
    .replace(/[\u0000-\u0008\u000b-\u001f\u007f-\u009f]/g, "\ufffd")
    .replace(/\n/g, "\r\n");
}

/** A line being typed in a terminal, which echoes nothing by itself. */
export class Typing {
  private line = "";

  /** Takes what was typed, and answers what to echo and the lines that ended. */
  take(typed: string): { echo: string; lines: string[] } {
    // An arrow or another key with no letter.
    if (typed.startsWith("\u001b")) return { echo: "", lines: [] };
    let echo = "";
    const lines: string[] = [];
    for (const letter of typed.replace(/\r\n/g, "\r")) {
      if (letter === "\r" || letter === "\n") {
        lines.push(this.line);
        this.line = "";
        echo += "\r\n";
      } else if (letter === "\u007f" || letter === "\b") {
        if (this.line) {
          this.line = [...this.line].slice(0, -1).join("");
          echo += "\b \b";
        }
      } else if (letter >= " ") {
        this.line += letter;
        echo += letter;
      }
    }
    return { echo, lines };
  }
}

/** Whether a text is the file of a project, and what its program is called. */
export function firmwareOf(text: string): string | undefined {
  try {
    const project: unknown = JSON.parse(text);
    if (typeof project !== "object" || project === null) return undefined;
    const { firmware, parts } = project as Record<string, unknown>;
    if (typeof firmware !== "string" || !Array.isArray(parts)) return undefined;
    // It is a file beside the project, and leads nowhere else.
    return /^[^\\/]+\.hex$/i.test(firmware) ? firmware : undefined;
  } catch {
    return undefined;
  }
}
