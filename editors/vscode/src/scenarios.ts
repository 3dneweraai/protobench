// The scenarios of the projects in the Test Explorer.

import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import * as vscode from "vscode";
import { NotThere, run, tell } from "./command";
import { type Project, projectIn } from "./projects";
import { type Listing, type Report, reasons } from "./words";

const FILES = "**/tests/*.{yaml,yml}";
const ELSEWHERE = "**/{node_modules,target,.git}/**";

/** How a scenario ended, kept for the tests of the extension: the editor does
 * not say it back. */
export interface Ended { state: "passed" | "failed" | "errored"; messages: vscode.TestMessage[] }

export class Scenarios implements vscode.Disposable {
  readonly controller = vscode.tests.createTestController("protobench", "Protobench");
  readonly ended = new Map<string, Ended>();
  private readonly projects = new Map<string, Project>();
  private readonly complaints = vscode.languages.createDiagnosticCollection("protobench scenarios");
  private readonly watcher = vscode.workspace.createFileSystemWatcher(FILES);
  private settling: NodeJS.Timeout | undefined;
  /** Whether it was said that the command is not there: once is enough. */
  private isSaid = false;

  constructor(private readonly output: vscode.OutputChannel) {
    this.controller.refreshHandler = () => this.refresh();
    this.controller.resolveHandler = async (item) => { if (!item) await this.refresh(); };
    this.controller.createRunProfile("Run", vscode.TestRunProfileKind.Run,
      (request, token) => this.run(request, token), true);
    const soon = () => {
      clearTimeout(this.settling);
      this.settling = setTimeout(() => void this.refresh(), 200);
    };
    this.watcher.onDidChange(soon);
    this.watcher.onDidCreate(soon);
    this.watcher.onDidDelete(soon);
  }

  /** Reads again which scenarios there are. */
  async refresh(): Promise<void> {
    const files = await vscode.workspace.findFiles(FILES, ELSEWHERE);
    const folders = new Map(files.map((file) => {
      const folder = vscode.Uri.joinPath(file, "..", "..");
      return [folder.toString(), folder];
    }));
    const found: vscode.TestItem[] = [];
    this.complaints.clear();
    this.projects.clear();
    for (const folder of folders.values()) {
      const project = await projectIn(folder);
      if (project) found.push(await this.list(project));
    }
    this.controller.items.replace(found);
  }

  private async list(project: Project): Promise<vscode.TestItem> {
    const id = project.file.toString();
    const name = vscode.workspace.asRelativePath(project.folder);
    const top = this.controller.createTestItem(id, basename(name), project.file);
    this.projects.set(id, project);
    try {
      const { code, out, error } = await run(["test", project.file.fsPath, "--list"], project.folder.fsPath);
      if (code !== 0) throw new Error(error.trim());
      const { files } = JSON.parse(out) as Listing;
      for (const { file, scenarios, flaws } of files) {
        const uri = vscode.Uri.joinPath(project.folder, file);
        const item = this.controller.createTestItem(uri.toString(), basename(file), uri);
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
    } catch (why) {
      top.error = why instanceof Error ? why.message : String(why);
      if (why instanceof NotThere && !this.isSaid) {
        this.isSaid = true;
        void tell(why);
      }
    }
    return top;
  }

  /** Tries what was asked for, a project at a time. */
  async run(request: vscode.TestRunRequest, token: vscode.CancellationToken): Promise<void> {
    // What is typed and not saved yet is what the person means to try.
    await vscode.workspace.saveAll(false);
    const test = this.controller.createTestRun(request);
    const excluded = new Set(request.exclude?.map((item) => item.id));
    const wanted = new Map<string, Map<string, vscode.TestItem>>();
    const want = (item: vscode.TestItem): void => {
      if (excluded.has(item.id)) return;
      if (item.children.size) {
        item.children.forEach(want);
        return;
      }
      let top = item;
      while (top.parent) top = top.parent;
      const items = wanted.get(top.id) ?? new Map<string, vscode.TestItem>();
      wanted.set(top.id, items.set(item.id, item));
    };
    if (request.include) request.include.forEach(want);
    else this.controller.items.forEach(want);
    try {
      for (const [id, items] of wanted) {
        const project = this.projects.get(id);
        if (project && !token.isCancellationRequested) await this.try(test, project, items, token);
      }
    } finally {
      test.end();
    }
  }

  private async try(
    test: vscode.TestRun, project: Project, items: Map<string, vscode.TestItem>,
    token: vscode.CancellationToken,
  ): Promise<void> {
    const folder = await mkdtemp(join(tmpdir(), "protobench-"));
    const json = join(folder, "report.json");
    const left = new Map(items);
    const args = ["test", project.file.fsPath, "--json", json];
    for (const item of items.values()) {
      test.started(item);
      const name = item.uri ? `tests/${basename(item.uri.path)}` : "";
      const line = item.id.split("#")[1];
      if (name) args.push("--scenario", line ? `${name}:${line}` : name);
    }
    const end = (item: vscode.TestItem, state: Ended["state"], messages: vscode.TestMessage[], ms?: number) => {
      left.delete(item.id);
      this.ended.set(item.id, { state, messages });
      if (state === "passed") test.passed(item, ms);
      else if (state === "failed") test.failed(item, messages, ms);
      else test.errored(item, messages, ms);
    };
    try {
      const { out, error } = await run(args, project.folder.fsPath, token);
      test.appendOutput(`${error}${out}`.replace(/\r?\n/g, "\r\n"));
      const report = await readFile(json, "utf8").then((text) => JSON.parse(text) as Report, () => undefined);
      for (const { file, flaws, scenarios } of report?.files ?? []) {
        const uri = vscode.Uri.joinPath(project.folder, file);
        const said = (all: { line: number; text: string }[]) => all.map(({ line, text }) => {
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
          if (!item) continue;
          const state = outcome.passed ? "passed" : outcome.error === undefined ? "failed" : "errored";
          end(item, state, said(reasons(outcome)), outcome.simulated_ms);
        }
      }
      const why = error.trim() || "it was not tried";
      for (const item of [...left.values()]) {
        if (token.isCancellationRequested) test.skipped(item);
        else end(item, "errored", [new vscode.TestMessage(why)]);
      }
    } catch (why) {
      this.output.appendLine(String(why));
      const text = why instanceof Error ? why.message : String(why);
      for (const item of [...left.values()]) end(item, "errored", [new vscode.TestMessage(text)]);
    } finally {
      await rm(folder, { recursive: true, force: true });
    }
  }

  dispose(): void {
    clearTimeout(this.settling);
    this.watcher.dispose();
    this.complaints.dispose();
    this.controller.dispose();
  }
}

/** A line of a file, from 1, whole. */
const lineOf = (line: number): vscode.Range =>
  new vscode.Range(Math.max(line - 1, 0), 0, Math.max(line - 1, 0), 1_000);
