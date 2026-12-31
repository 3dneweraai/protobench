"use strict";
// Run inside VS Code, by `run.ts`.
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
exports.run = run;
const assert = __importStar(require("node:assert/strict"));
const node_child_process_1 = require("node:child_process");
const vscode = __importStar(require("vscode"));
const projects_1 = require("../projects");
const later = (ms) => new Promise((done) => { setTimeout(done, ms); });
async function until(what, is, seconds = 60) {
    for (let tries = 0; !is(); tries++) {
        if (tries > seconds * 10)
            throw new Error(`it took too long: ${what}`);
        await later(100);
    }
}
const tests = [
    ["the scenarios of each project are in the Test Explorer", async ({ scenarios }) => {
            await scenarios.refresh();
            const names = [];
            scenarios.controller.items.forEach((project) => {
                assert.equal(project.error, undefined);
                project.children.forEach((file) => file.children.forEach((one) => {
                    names.push(`${project.label}/${file.label}: ${one.label}`);
                }));
            });
            assert.ok(names.includes("blink/blink.yaml: The button holds it on"), names.join("\n"));
            assert.ok(names.includes("failing/held.yaml: The button turns the light off"), names.join("\n"));
            assert.equal(scenarios.controller.items.size, 3);
        }],
    ["each one passes or fails, and a failure is on its line", async ({ scenarios }, folder) => {
            const token = new vscode.CancellationTokenSource().token;
            await scenarios.run(new vscode.TestRunRequest(), token);
            const at = (path) => vscode.Uri.joinPath(folder, path).toString();
            const passed = [...scenarios.ended].filter(([id]) => id.startsWith(at("blink/tests/blink.yaml")));
            assert.deepEqual(passed.map(([, { state }]) => state), ["passed", "passed"]);
            const failed = [...scenarios.ended].find(([id]) => id.startsWith(at("failing/tests/held.yaml")))?.[1];
            assert.equal(failed?.state, "failed");
            const message = failed.messages[0];
            assert.match(String(message?.message), /^D1 should be dark\. It /);
            assert.equal(message?.location?.uri.toString(), at("failing/tests/held.yaml"));
            assert.equal(message.location.range.start.line, 5);
        }],
    ["what is no scenario yet is said on its line, as it is saved", async ({ scenarios }, folder) => {
            const file = vscode.Uri.joinPath(folder, "blink/tests/wrong.yaml");
            await vscode.workspace.fs.writeFile(file, new TextEncoder().encode("steps:\n  - press: S9\n"));
            const said = () => vscode.languages.getDiagnostics(file);
            await until("the flaw is marked", () => said().length > 0);
            assert.equal(said()[0]?.range.start.line, 1);
            await vscode.workspace.fs.delete(file);
            await until("the mark goes with the file", () => said().length === 0);
            assert.equal(scenarios.controller.items.size, 3);
        }],
    ["the bench opens beside the code and the board is heard", async (api, folder) => {
            const source = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(folder, "talk/talk.c"));
            await vscode.window.showTextDocument(source);
            await vscode.commands.executeCommand("protobench.openBench");
            assert.equal(api.bench.shows?.file.path.endsWith("talk/talk.json"), true);
            await until("the board says hello", () => api.said().includes("Hello. Type on, off or knob."), 180);
            api.bench.type("on");
            await until("the board answers", () => api.said().includes("The light is on."));
            assert.ok(vscode.window.terminals.some(({ name }) => name === "Protobench serial"));
            const picture = process.env.PROTOBENCH_PICTURE;
            if (picture) {
                await later(2_000);
                (0, node_child_process_1.execFileSync)("import", ["-window", "root", picture]);
            }
        }],
    ["a save compiles the program and the bench runs it", async (api, folder) => {
            const file = vscode.Uri.joinPath(folder, "talk/talk.c");
            const editor = await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(file));
            const swap = async (from, to) => {
                const at = editor.document.getText().indexOf(from);
                assert.ok(at >= 0, from);
                const range = new vscode.Range(editor.document.positionAt(at), editor.document.positionAt(at + from.length));
                await editor.edit((edit) => edit.replace(range, to));
                await editor.document.save();
            };
            await swap("Hello.", "Good day.");
            await until("the new program says it", () => api.said().includes("Good day."), 120);
            // One that does not compile is marked on its line, and the board goes on.
            await swap("int main(void) {", "int main(void) { nonsense;");
            const marks = () => vscode.languages.getDiagnostics(file)
                .filter(({ source, severity }) => source === "Protobench" && severity === vscode.DiagnosticSeverity.Error);
            await until("the fault is marked", () => marks().length > 0);
            const line = editor.document.positionAt(editor.document.getText().indexOf("nonsense")).line;
            assert.equal(marks()[0]?.range.start.line, line);
            api.bench.type("off");
            await until("the board still answers", () => api.said().includes("The light is off."));
            await swap("int main(void) { nonsense;", "int main(void) {");
            await until("the mark goes", () => marks().length === 0);
        }],
    ["a change of the project file is on the bench by itself", async ({ bench }, folder) => {
            const file = vscode.Uri.joinPath(folder, "talk/talk.json");
            const text = new TextDecoder().decode(await vscode.workspace.fs.readFile(file));
            let puts = 0;
            const heard = bench.onDidPut(() => { puts++; });
            await vscode.workspace.fs.writeFile(file, new TextEncoder().encode(text.replace('"Talk"', '"Talk more"')));
            await until("it is put", () => puts > 0);
            heard.dispose();
        }],
    ["a folder with two projects and no project.json is nobody's", async (_, folder) => {
            assert.ok(await (0, projects_1.projectIn)(vscode.Uri.joinPath(folder, "blink")));
            const [from, to] = ["blink/blink.json", "blink/other.json"].map((name) => vscode.Uri.joinPath(folder, name));
            assert.ok(from && to);
            await vscode.workspace.fs.copy(from, to);
            assert.equal(await (0, projects_1.projectIn)(vscode.Uri.joinPath(folder, "blink")), undefined);
            await vscode.workspace.fs.delete(to);
        }],
];
async function run() {
    const extension = vscode.extensions.getExtension("3dneweraai.protobench");
    assert.ok(extension, "the extension is not there");
    const api = await extension.activate();
    const folder = vscode.workspace.workspaceFolders?.[0]?.uri;
    assert.ok(folder);
    let failed = 0;
    for (const [name, test] of tests) {
        try {
            await test(api, folder);
            console.log(`ok   ${name}`);
        }
        catch (why) {
            failed++;
            console.error(`FAIL ${name}\n`, why);
        }
    }
    if (failed)
        throw new Error(`${failed} of ${tests.length} failed`);
}
