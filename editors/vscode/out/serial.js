"use strict";
// What the board says, in a terminal, and what is typed there to it.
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
exports.Serial = void 0;
const vscode = __importStar(require("vscode"));
const words_1 = require("./words");
class Serial {
    type;
    writes = new vscode.EventEmitter();
    terminal;
    isOpen = false;
    /** What was said before the terminal drew. */
    early = "";
    closed = vscode.window.onDidCloseTerminal((terminal) => {
        if (terminal === this.terminal)
            this.terminal = undefined;
    });
    constructor(type) {
        this.type = type;
    }
    /** Shows it, and leaves the cursor where the person is typing. */
    show() {
        if (!this.terminal) {
            const typing = new words_1.Typing();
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
                    handleInput: (typed) => {
                        const { echo, lines } = typing.take(typed);
                        this.write(echo);
                        lines.forEach((line) => this.type(line));
                    },
                },
            });
        }
        this.terminal.show(true);
    }
    write(text) {
        if (this.isOpen)
            this.writes.fire(text);
        else
            this.early = (this.early + text).slice(-20_000);
    }
    said(text) {
        this.write((0, words_1.shown)(text));
    }
    /** The board was turned on again: what comes now is of another run. */
    again() {
        this.write("\r\n\u001b[2m— the board was turned on —\u001b[0m\r\n");
    }
    dispose() {
        this.closed.dispose();
        this.terminal?.dispose();
        this.writes.dispose();
    }
}
exports.Serial = Serial;
