"use strict";
// The bench beside the code: the browser version of Protobench in a panel,
// served from the extension. The page may load what is in the extension and
// nothing else: it reaches no network at all.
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
exports.Bench = void 0;
const node_crypto_1 = require("node:crypto");
const vscode = __importStar(require("vscode"));
const projects_1 = require("./projects");
class Bench {
    extension;
    serial;
    tell;
    panel;
    isReady = false;
    follows = [];
    project;
    count = 0;
    settling;
    puts = new vscode.EventEmitter();
    says = new vscode.EventEmitter();
    /** A project was put on the bench, and which time that was. */
    onDidPut = this.puts.event;
    onDidSay = this.says.event;
    constructor(extension, serial, tell) {
        this.extension = extension;
        this.serial = serial;
        this.tell = tell;
    }
    /** The project that is on it. */
    get shows() {
        return this.project;
    }
    async open(project) {
        const isOther = this.project?.file.toString() !== project.file.toString()
            || this.project.hex.toString() !== project.hex.toString();
        this.project = project;
        if (isOther)
            this.follow(project);
        if (!this.panel)
            this.make();
        else
            this.panel.reveal(undefined, true);
        this.serial().show();
        await this.put(isOther);
    }
    /** Puts the files as they are now on the bench. `again` turns the board on
     * again even when nothing changed. */
    async put(again) {
        const { panel, project } = this;
        if (!panel || !project || !this.isReady)
            return;
        try {
            const [text, hex] = await Promise.all([(0, projects_1.textOf)(project.file), (0, projects_1.textOf)(project.hex)]);
            const number = ++this.count;
            await panel.webview.postMessage({ project: text, hex, again, number });
        }
        catch (why) {
            this.tell(why);
        }
    }
    type(line) {
        void this.panel?.webview.postMessage({ type: line });
    }
    make() {
        const media = vscode.Uri.joinPath(this.extension, "media");
        const panel = vscode.window.createWebviewPanel("protobench.bench", "Protobench", { viewColumn: vscode.ViewColumn.Beside, preserveFocus: true }, { enableScripts: true, retainContextWhenHidden: true, localResourceRoots: [media] });
        this.panel = panel;
        panel.webview.onDidReceiveMessage((told) => {
            if (told.ready) {
                this.isReady = true;
                void this.put(true);
            }
            if (told.said !== undefined) {
                this.serial().said(told.said);
                this.says.fire(told.said);
            }
            if (told.put !== undefined)
                this.puts.fire(told.put);
            if (told.refused !== undefined)
                this.tell(told.refused);
            if (told.failed !== undefined)
                this.tell(`the bench did not open: ${told.failed}`);
        });
        panel.onDidDispose(() => {
            this.panel = undefined;
            this.isReady = false;
            this.project = undefined;
            this.unfollow();
        });
        panel.webview.html = page(panel.webview, media);
    }
    /** Shows the files again when anything writes them: the editor, a build, an
     * assistant, the window of Protobench. */
    follow(project) {
        this.unfollow();
        for (const file of [project.file, project.hex]) {
            const name = file.path.slice(file.path.lastIndexOf("/") + 1);
            const pattern = new vscode.RelativePattern(project.folder, escaped(name));
            const watcher = vscode.workspace.createFileSystemWatcher(pattern);
            const changed = () => {
                // The project and its program may be written one after the other.
                clearTimeout(this.settling);
                this.settling = setTimeout(async () => {
                    if (await (0, projects_1.isThere)(project.hex))
                        await this.put(false);
                }, 150);
            };
            this.follows.push(watcher, watcher.onDidChange(changed), watcher.onDidCreate(changed));
        }
    }
    unfollow() {
        clearTimeout(this.settling);
        this.follows.forEach((one) => one.dispose());
        this.follows = [];
    }
    dispose() {
        this.unfollow();
        this.panel?.dispose();
        this.puts.dispose();
        this.says.dispose();
    }
}
exports.Bench = Bench;
/** A name as it is, in a pattern. */
const escaped = (name) => name.replace(/[[\]{}*?]/g, "[$&]");
function page(webview, media) {
    const nonce = (0, node_crypto_1.randomBytes)(18).toString("base64");
    const from = (name) => webview.asWebviewUri(vscode.Uri.joinPath(media, name)).toString();
    const portuguese = vscode.env.language.toLowerCase().startsWith("pt");
    const [language, loading, failed] = portuguese
        ? ["pt", "Carregando a bancada…",
            "O Protobench não conseguiu abrir aqui. Ele precisa de WebGPU ou WebGL 2."]
        : ["en", "Loading the bench…", "Protobench could not start here. It needs WebGPU or WebGL 2."];
    const policy = [
        "default-src 'none'",
        `script-src 'nonce-${nonce}' ${webview.cspSource} 'wasm-unsafe-eval'`,
        `style-src ${webview.cspSource} 'unsafe-inline'`,
        `connect-src ${webview.cspSource}`,
        `img-src ${webview.cspSource} blob: data:`,
    ].join("; ");
    return `<!doctype html>
<html lang="${language}">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="${policy}">
<link rel="stylesheet" href="${from("bench.css")}">
<title>Protobench</title>
</head>
<body>
<canvas id="bench"></canvas>
<div id="note" role="status" data-failed="${failed}">${loading}</div>
<script type="module" nonce="${nonce}" src="${from("bench.js")}"></script>
</body>
</html>`;
}
