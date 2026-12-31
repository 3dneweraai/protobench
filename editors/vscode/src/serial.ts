// What the board says, in a terminal, and what is typed there to it.

import * as vscode from "vscode";
import { Typing, shown } from "./words";

export class Serial implements vscode.Disposable {
  private readonly writes = new vscode.EventEmitter<string>();
  private terminal: vscode.Terminal | undefined;
  private isOpen = false;
  /** What was said before the terminal drew. */
  private early = "";
  private readonly closed = vscode.window.onDidCloseTerminal((terminal) => {
    if (terminal === this.terminal) this.terminal = undefined;
  });

  constructor(private readonly type: (line: string) => void) {}

  /** Shows it, and leaves the cursor where the person is typing. */
  show(): void {
    if (!this.terminal) {
      const typing = new Typing();
      this.isOpen = false;
      this.terminal = vscode.window.createTerminal({
        name: "Protobench serial",
        iconPath: new vscode.ThemeIcon("circuit-board"),
        pty: {
          onDidWrite: this.writes.event,
          open: () => {
            this.isOpen = true;
            this.writes.fire(this.early);
            this.early = "";
          },
          close: () => { this.isOpen = false; },
          handleInput: (typed: string) => {
            const { echo, lines } = typing.take(typed);
            this.write(echo);
            lines.forEach((line) => this.type(line));
          },
        },
      });
    }
    this.terminal.show(true);
  }

  private write(text: string): void {
    if (this.isOpen) this.writes.fire(text);
    else this.early = (this.early + text).slice(-20_000);
  }

  said(text: string): void {
    this.write(shown(text));
  }

  /** The board was turned on again: what comes now is of another run. */
  again(): void {
    this.write("\r\n\u001b[2m— the board was turned on —\u001b[0m\r\n");
  }

  dispose(): void {
    this.closed.dispose();
    this.terminal?.dispose();
    this.writes.dispose();
  }
}
