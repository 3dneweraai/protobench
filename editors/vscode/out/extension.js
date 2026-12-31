"use strict";
// Protobench beside the code: the bench, the serial port and the scenarios.
// It sends nothing anywhere: there is no telemetry in it.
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
exports.activate = activate;
const vscode = __importStar(require("vscode"));
const bench_1 = require("./bench");
const command_1 = require("./command");
const projects_1 = require("./projects");
const scenarios_1 = require("./scenarios");
const serial_1 = require("./serial");
const words_1 = require("./words");
function activate(context) {
    const output = vscode.window.createOutputChannel("Protobench");
    const faults = vscode.languages.createDiagnosticCollection("protobench program");
    const scenarios = new scenarios_1.Scenarios(output);
    const complain = (why) => {
        output.appendLine(why instanceof Error ? why.message : String(why));
        void (0, command_1.tell)(why);
    };
    const serial = new serial_1.Serial((line) => bench.type(line));
    const bench = new bench_1.Bench(context.extensionUri, () => serial, complain);
    let heard = "";
    bench.onDidSay((said) => { heard = (heard + said).slice(-100_000); });
    /** Compiles the program of a project. Whether there is a new one. */
    const build = async (project, source) => {
        const status = vscode.window.setStatusBarMessage("$(sync~spin) Protobench: compiling…");
        try {
            const { code, out, error } = await (0, command_1.run)(["build", project.file.fsPath], project.folder.fsPath);
            output.append(error + out);
            const found = (0, words_1.complaints)(error).map(({ line, column, isError, text }) => {
                const at = new vscode.Position(Math.max(line - 1, 0), Math.max(column - 1, 0));
                const kind = isError ? vscode.DiagnosticSeverity.Error : vscode.DiagnosticSeverity.Warning;
                const fault = new vscode.Diagnostic(new vscode.Range(at, at), text, kind);
                fault.source = "Protobench";
                return fault;
            });
            faults.set(source, found);
            if (code === 0)
                return true;
            const isMarked = found.some(({ severity }) => severity === vscode.DiagnosticSeverity.Error);
            if (!isMarked)
                complain(error.trim());
            else
                vscode.window.setStatusBarMessage("$(error) Protobench: it did not compile", 5_000);
            return false;
        }
        finally {
            status.dispose();
        }
    };
    /** The project of what is in front, or the only one of the folder. */
    const project = async () => {
        const active = vscode.window.activeTextEditor?.document.uri;
        const found = active && await (0, projects_1.projectOf)(active);
        if (found)
            return found;
        if (bench.shows)
            return bench.shows;
        const files = await vscode.workspace.findFiles("**/*.json", "**/{node_modules,target,.git}/**", 500);
        const all = new Map();
        for (const file of files) {
            const one = await (0, projects_1.projectOf)(file);
            if (one)
                all.set(one.file.toString(), one);
        }
        if (all.size === 1)
            return [...all.values()][0];
        if (!all.size) {
            complain("there is no project in this folder: it is a file such as project.json, made by Protobench");
            return undefined;
        }
        const picks = [...all.values()].map((one) => ({
            label: vscode.workspace.asRelativePath(one.file), project: one,
        }));
        const picked = await vscode.window.showQuickPick(picks, { placeHolder: "Which project?" });
        return picked?.project;
    };
    const open = async () => {
        const found = await project();
        if (!found)
            return;
        if (!await (0, projects_1.isThere)(found.hex)) {
            const source = await (0, projects_1.sourceOf)(found);
            if (!source || !await build(found, source))
                return;
        }
        await bench.open(found);
    };
    const buildAndRun = async (found) => {
        if (!found)
            return;
        const source = await (0, projects_1.sourceOf)(found);
        if (source && !await build(found, source))
            return;
        const isThere = bench.shows?.file.toString() === found.file.toString();
        if (!isThere)
            return bench.open(found);
        serial.again();
        await bench.put(true);
    };
    const guarded = (what) => () => what().catch(complain);
    const seen = async (editor) => {
        const has = editor ? await (0, projects_1.projectOf)(editor.document.uri) !== undefined : false;
        await vscode.commands.executeCommand("setContext", "protobench.hasProject", has);
    };
    context.subscriptions.push(output, faults, scenarios, serial, bench, vscode.commands.registerCommand("protobench.openBench", guarded(open)), vscode.commands.registerCommand("protobench.buildAndRun", guarded(async () => buildAndRun(await project()))), vscode.commands.registerCommand("protobench.showSerial", () => serial.show()), vscode.window.onDidChangeActiveTextEditor((editor) => void seen(editor)), vscode.workspace.onDidSaveTextDocument(async ({ uri }) => {
        // The program is compiled for who is looking at the bench. With the
        // bench put away, a save is only a save.
        const shown = bench.shows;
        const settings = vscode.workspace.getConfiguration("protobench");
        if (!shown || !settings.get("runOnSave", true))
            return;
        const source = await (0, projects_1.sourceOf)(shown);
        if (source?.toString() !== uri.toString())
            return;
        await buildAndRun(shown).catch(complain);
    }));
    void seen(vscode.window.activeTextEditor);
    void scenarios.refresh().catch((why) => {
        if (!(why instanceof command_1.NotThere))
            complain(why);
    });
    return { bench, scenarios, said: () => heard };
}
