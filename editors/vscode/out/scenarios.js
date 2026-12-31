"use strict";
// The scenarios of the projects in the Test Explorer.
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
exports.Scenarios = void 0;
const promises_1 = require("node:fs/promises");
const node_os_1 = require("node:os");
const node_path_1 = require("node:path");
const vscode = __importStar(require("vscode"));
const command_1 = require("./command");
const projects_1 = require("./projects");
const words_1 = require("./words");
const FILES = "**/tests/*.{yaml,yml}";
const ELSEWHERE = "**/{node_modules,target,.git}/**";
class Scenarios {
    output;
    controller = vscode.tests.createTestController("protobench", "Protobench");
    ended = new Map();
    projects = new Map();
    complaints = vscode.languages.createDiagnosticCollection("protobench scenarios");
    watcher = vscode.workspace.createFileSystemWatcher(FILES);
    settling;
    /** Whether it was said that the command is not there: once is enough. */
    isSaid = false;
    constructor(output) {
        this.output = output;
        this.controller.refreshHandler = () => this.refresh();
        this.controller.resolveHandler = async (item) => { if (!item)
            await this.refresh(); };
        this.controller.createRunProfile("Run", vscode.TestRunProfileKind.Run, (request, token) => this.run(request, token), true);
        const soon = () => {
            clearTimeout(this.settling);
            this.settling = setTimeout(() => void this.refresh(), 200);
        };
        this.watcher.onDidChange(soon);
        this.watcher.onDidCreate(soon);
        this.watcher.onDidDelete(soon);
    }
    /** Reads again which scenarios there are. */
    async refresh() {
        const files = await vscode.workspace.findFiles(FILES, ELSEWHERE);
        const folders = new Map(files.map((file) => {
            const folder = vscode.Uri.joinPath(file, "..", "..");
            return [folder.toString(), folder];
        }));
        const found = [];
        this.complaints.clear();
        this.projects.clear();
        for (const folder of folders.values()) {
            const project = await (0, projects_1.projectIn)(folder);
            if (project)
                found.push(await this.list(project));
        }
        this.controller.items.replace(found);
    }
    async list(project) {
        const id = project.file.toString();
        const name = vscode.workspace.asRelativePath(project.folder);
        const top = this.controller.createTestItem(id, (0, node_path_1.basename)(name), project.file);
        this.projects.set(id, project);
        try {
            const { code, out, error } = await (0, command_1.run)(["test", project.file.fsPath, "--list"], project.folder.fsPath);
            if (code !== 0)
                throw new Error(error.trim());
            const { files } = JSON.parse(out);
            for (const { file, scenarios, flaws } of files) {
                const uri = vscode.Uri.joinPath(project.folder, file);
                const item = this.controller.createTestItem(uri.toString(), (0, node_path_1.basename)(file), uri);
                for (const { name, line } of scenarios) {
                    const one = this.controller.createTestItem(`${uri}#${line}`, name, uri);
                    one.range = lineOf(line);
                    // As they are in the file, and not by their names.
                    one.sortText = String(line).padStart(6, "0");
                    item.children.add(one);
                }
                if (flaws.length) {
                    item.error = flaws.map(({ line, said }) => `Line ${line}: ${said}`).join("\n");
                    this.complaints.set(uri, flaws.map(({ line, said }) => {
                        const complaint = new vscode.Diagnostic(lineOf(line), said);
                        complaint.source = "Protobench";
                        return complaint;
                    }));
                }
                top.children.add(item);
            }
        }
        catch (why) {
            top.error = why instanceof Error ? why.message : String(why);
            if (why instanceof command_1.NotThere && !this.isSaid) {
                this.isSaid = true;
                void (0, command_1.tell)(why);
            }
        }
        return top;
    }
    /** Tries what was asked for, a project at a time. */
    async run(request, token) {
        // What is typed and not saved yet is what the person means to try.
        await vscode.workspace.saveAll(false);
        const test = this.controller.createTestRun(request);
        const excluded = new Set(request.exclude?.map((item) => item.id));
        const wanted = new Map();
        const want = (item) => {
            if (excluded.has(item.id))
                return;
            if (item.children.size) {
                item.children.forEach(want);
                return;
            }
            let top = item;
            while (top.parent)
                top = top.parent;
            const items = wanted.get(top.id) ?? new Map();
            wanted.set(top.id, items.set(item.id, item));
        };
        if (request.include)
            request.include.forEach(want);
        else
            this.controller.items.forEach(want);
        try {
            for (const [id, items] of wanted) {
                const project = this.projects.get(id);
                if (project && !token.isCancellationRequested)
                    await this.try(test, project, items, token);
            }
        }
        finally {
            test.end();
        }
    }
    async try(test, project, items, token) {
        const folder = await (0, promises_1.mkdtemp)((0, node_path_1.join)((0, node_os_1.tmpdir)(), "protobench-"));
        const json = (0, node_path_1.join)(folder, "report.json");
        const left = new Map(items);
        const args = ["test", project.file.fsPath, "--json", json];
        for (const item of items.values()) {
            test.started(item);
            const name = item.uri ? `tests/${(0, node_path_1.basename)(item.uri.path)}` : "";
            const line = item.id.split("#")[1];
            if (name)
                args.push("--scenario", line ? `${name}:${line}` : name);
        }
        const end = (item, state, messages, ms) => {
            left.delete(item.id);
            this.ended.set(item.id, { state, messages });
            if (state === "passed")
                test.passed(item, ms);
            else if (state === "failed")
                test.failed(item, messages, ms);
            else
                test.errored(item, messages, ms);
        };
        try {
            const { out, error } = await (0, command_1.run)(args, project.folder.fsPath, token);
            test.appendOutput(`${error}${out}`.replace(/\r?\n/g, "\r\n"));
            const report = await (0, promises_1.readFile)(json, "utf8").then((text) => JSON.parse(text), () => undefined);
            for (const { file, flaws, scenarios } of report?.files ?? []) {
                const uri = vscode.Uri.joinPath(project.folder, file);
                const said = (all) => all.map(({ line, text }) => {
                    const message = new vscode.TestMessage(text);
                    message.location = new vscode.Location(uri, lineOf(line));
                    return message;
                });
                const whole = items.get(uri.toString());
                if (whole && flaws.length) {
                    end(whole, "errored", said(flaws.map(({ line, said }) => ({ line, text: said }))));
                }
                for (const outcome of scenarios) {
                    const item = items.get(`${uri}#${outcome.line}`);
                    if (!item)
                        continue;
                    const state = outcome.passed ? "passed" : outcome.error === undefined ? "failed" : "errored";
                    end(item, state, said((0, words_1.reasons)(outcome)), outcome.simulated_ms);
                }
            }
            const why = error.trim() || "it was not tried";
            for (const item of [...left.values()]) {
                if (token.isCancellationRequested)
                    test.skipped(item);
                else
                    end(item, "errored", [new vscode.TestMessage(why)]);
            }
        }
        catch (why) {
            this.output.appendLine(String(why));
            const text = why instanceof Error ? why.message : String(why);
            for (const item of [...left.values()])
                end(item, "errored", [new vscode.TestMessage(text)]);
        }
        finally {
            await (0, promises_1.rm)(folder, { recursive: true, force: true });
        }
    }
    dispose() {
        clearTimeout(this.settling);
        this.watcher.dispose();
        this.complaints.dispose();
        this.controller.dispose();
    }
}
exports.Scenarios = Scenarios;
/** A line of a file, from 1, whole. */
const lineOf = (line) => new vscode.Range(Math.max(line - 1, 0), 0, Math.max(line - 1, 0), 1_000);
