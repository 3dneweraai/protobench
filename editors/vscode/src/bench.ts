// The bench beside the code: the browser version of Protobench in a panel,
// served from the extension. The page may load what is in the extension and
// nothing else: it reaches no network at all.

import { randomBytes } from "node:crypto";
import * as vscode from "vscode";
import { type Project, isThere, textOf } from "./projects";
import type { Serial } from "./serial";

/** What the page tells. */
interface Told { ready?: boolean; said?: string; put?: number; refused?: string; failed?: string }

export class Bench implements vscode.Disposable {
  private panel: vscode.WebviewPanel | undefined;
  private isReady = false;
  private follows: vscode.Disposable[] = [];
  private project: Project | undefined;
  private count = 0;
  private settling: NodeJS.Timeout | undefined;
  private readonly puts = new vscode.EventEmitter<number>();
  private readonly says = new vscode.EventEmitter<string>();
  /** A project was put on the bench, and which time that was. */
  readonly onDidPut = this.puts.event;
  readonly onDidSay = this.says.event;

  constructor(
    private readonly extension: vscode.Uri,
    private readonly serial: () => Serial,
    private readonly tell: (why: unknown) => void,
  ) {}

  /** The project that is on it. */
  get shows(): Project | undefined {
    return this.project;
  }

  async open(project: Project): Promise<void> {
    const isOther = this.project?.file.toString() !== project.file.toString()
      || this.project.hex.toString() !== project.hex.toString();
    this.project = project;
    if (isOther) this.follow(project);
    if (!this.panel) this.make();
    else this.panel.reveal(undefined, true);
    this.serial().show();
    await this.put(isOther);
  }

  /** Puts the files as they are now on the bench. `again` turns the board on
   * again even when nothing changed. */
  async put(again: boolean): Promise<void> {
    const { panel, project } = this;
    if (!panel || !project || !this.isReady) return;
    try {
      const [text, hex] = await Promise.all([textOf(project.file), textOf(project.hex)]);
      const number = ++this.count;
      await panel.webview.postMessage({ project: text, hex, again, number });
    } catch (why) {
      this.tell(why);
    }
  }

  type(line: string): void {
    void this.panel?.webview.postMessage({ type: line });
  }

  private make(): void {
    const media = vscode.Uri.joinPath(this.extension, "media");
    const panel = vscode.window.createWebviewPanel(
      "protobench.bench", "Protobench",
      { viewColumn: vscode.ViewColumn.Beside, preserveFocus: true },
      { enableScripts: true, retainContextWhenHidden: true, localResourceRoots: [media] },
    );
    this.panel = panel;
    panel.webview.onDidReceiveMessage((told: Told) => {
      if (told.ready) {
        this.isReady = true;
        void this.put(true);
      }
      if (told.said !== undefined) {
        this.serial().said(told.said);
        this.says.fire(told.said);
      }
      if (told.put !== undefined) this.puts.fire(told.put);
      if (told.refused !== undefined) this.tell(told.refused);
      if (told.failed !== undefined) this.tell(`the bench did not open: ${told.failed}`);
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
  private follow(project: Project): void {
    this.unfollow();
    for (const file of [project.file, project.hex]) {
      const name = file.path.slice(file.path.lastIndexOf("/") + 1);
      const pattern = new vscode.RelativePattern(project.folder, escaped(name));
      const watcher = vscode.workspace.createFileSystemWatcher(pattern);
      const changed = () => {
        // The project and its program may be written one after the other.
        clearTimeout(this.settling);
        this.settling = setTimeout(async () => {
          if (await isThere(project.hex)) await this.put(false);
        }, 150);
      };
      this.follows.push(watcher, watcher.onDidChange(changed), watcher.onDidCreate(changed));
    }
  }

  private unfollow(): void {
    clearTimeout(this.settling);
    this.follows.forEach((one) => one.dispose());
    this.follows = [];
  }

  dispose(): void {
    this.unfollow();
    this.panel?.dispose();
    this.puts.dispose();
    this.says.dispose();
  }
}

/** A name as it is, in a pattern. */
const escaped = (name: string): string => name.replace(/[[\]{}*?]/g, "[$&]");

function page(webview: vscode.Webview, media: vscode.Uri): string {
  const nonce = randomBytes(18).toString("base64");
  const from = (name: string) => webview.asWebviewUri(vscode.Uri.joinPath(media, name)).toString();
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
