"use strict";
// The `protobench` command, which compiles and tries what is in the folder.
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
exports.NotThere = void 0;
exports.commandOf = commandOf;
exports.run = run;
exports.tell = tell;
const node_child_process_1 = require("node:child_process");
const vscode = __importStar(require("vscode"));
/** The command is not on this computer, or not where the settings say. */
class NotThere extends Error {
}
exports.NotThere = NotThere;
function commandOf() {
    return vscode.workspace.getConfiguration("protobench").get("command") || "protobench";
}
/** Runs it to its end, or until that is no longer wanted. */
function run(args, cwd, token) {
    const command = commandOf();
    return new Promise((done, failed) => {
        const child = (0, node_child_process_1.spawn)(command, args, { cwd, shell: false, windowsHide: true });
        let [out, error] = ["", ""];
        child.stdout.setEncoding("utf8").on("data", (text) => { out += text; });
        child.stderr.setEncoding("utf8").on("data", (text) => { error += text; });
        const stop = token?.onCancellationRequested(() => child.kill());
        child.on("error", (why) => {
            stop?.dispose();
            failed(why.code === "ENOENT"
                ? new NotThere(`There is no ${command} on this computer. The bench is shown without it, `
                    + "and it is what compiles the program and tries the scenarios.")
                : why);
        });
        child.on("close", (code) => {
            stop?.dispose();
            done({ code: code ?? -1, out, error });
        });
    });
}
/** Says why something did not work, with the way to mend it when it is known. */
async function tell(why) {
    const text = why instanceof Error ? why.message : String(why);
    if (!(why instanceof NotThere)) {
        void vscode.window.showErrorMessage(`Protobench: ${text}`);
        return;
    }
    const [how, where] = ["How to install it", "Say where it is"];
    const picked = await vscode.window.showErrorMessage(text, how, where);
    if (picked === how) {
        void vscode.env.openExternal(vscode.Uri.parse("https://github.com/3dneweraai/protobench#readme"));
    }
    else if (picked === where) {
        void vscode.commands.executeCommand("workbench.action.openSettings", "protobench.command");
    }
}
