// Protobench beside the code: the bench, the serial port and the scenarios.
// It sends nothing anywhere: there is no telemetry in it.

import * as vscode from "vscode";
import { Bench } from "./bench";
import { NotThere, run, tell } from "./command";
import { type Project, isThere, projectOf, sourceOf } from "./projects";
import { Scenarios } from "./scenarios";
import { Serial } from "./serial";
import { complaints } from "./words";

/** What the tests of the extension look at. */
export interface Api { bench: Bench; scenarios: Scenarios; said(): string }

export function activate(context: vscode.ExtensionContext): Api {
  const output = vscode.window.createOutputChannel("Protobench");
  const faults = vscode.languages.createDiagnosticCollection("protobench program");
  const scenarios = new Scenarios(output);
  const complain = (why: unknown) => {
    output.appendLine(why instanceof Error ? why.message : String(why));
    void tell(why);
  };
  const serial: Serial = new Serial((line) => bench.type(line));
  const bench: Bench = new Bench(context.extensionUri, () => serial, complain);
  let heard = "";
  bench.onDidSay((said) => { heard = (heard + said).slice(-100_000); });

  /** Compiles the program of a project. Whether there is a new one. */
  const build = async (project: Project, source: vscode.Uri): Promise<boolean> => {
    const status = vscode.window.setStatusBarMessage("$(sync~spin) Protobench: compiling…");
    try {
      const { code, out, error } = await run(["build", project.file.fsPath], project.folder.fsPath);
      output.append(error + out);
      const found = complaints(error).map(({ line, column, isError, text }) => {
        const at = new vscode.Position(Math.max(line - 1, 0), Math.max(column - 1, 0));
        const kind = isError ? vscode.DiagnosticSeverity.Error : vscode.DiagnosticSeverity.Warning;
        const fault = new vscode.Diagnostic(new vscode.Range(at, at), text, kind);
        fault.source = "Protobench";
        return fault;
      });
      faults.set(source, found);
      if (code === 0) return true;
      const isMarked = found.some(({ severity }) => severity === vscode.DiagnosticSeverity.Error);
      if (!isMarked) complain(error.trim());
      else vscode.window.setStatusBarMessage("$(error) Protobench: it did not compile", 5_000);
      return false;
    } finally {
      status.dispose();
    }
  };

  /** The project of what is in front, or the only one of the folder. */
  const project = async (): Promise<Project | undefined> => {
    const active = vscode.window.activeTextEditor?.document.uri;
    const found = active && await projectOf(active);
    if (found) return found;
    if (bench.shows) return bench.shows;
    const files = await vscode.workspace.findFiles("**/*.json", "**/{node_modules,target,.git}/**", 500);
    const all = new Map<string, Project>();
    for (const file of files) {
      const one = await projectOf(file);
      if (one) all.set(one.file.toString(), one);
    }
    if (all.size === 1) return [...all.values()][0];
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

  const open = async (): Promise<void> => {
    const found = await project();
    if (!found) return;
    if (!await isThere(found.hex)) {
      const source = await sourceOf(found);
      if (!source || !await build(found, source)) return;
    }
    await bench.open(found);
  };

  const buildAndRun = async (found: Project | undefined): Promise<void> => {
    if (!found) return;
    const source = await sourceOf(found);
    if (source && !await build(found, source)) return;
    const isThere = bench.shows?.file.toString() === found.file.toString();
    if (!isThere) return bench.open(found);
    serial.again();
    await bench.put(true);
  };

  const guarded = (what: () => Promise<void>) => () => what().catch(complain);
  const seen = async (editor: vscode.TextEditor | undefined): Promise<void> => {
    const has = editor ? await projectOf(editor.document.uri) !== undefined : false;
    await vscode.commands.executeCommand("setContext", "protobench.hasProject", has);
  };
  context.subscriptions.push(
    output, faults, scenarios, serial, bench,
    vscode.commands.registerCommand("protobench.openBench", guarded(open)),
    vscode.commands.registerCommand("protobench.buildAndRun", guarded(async () => buildAndRun(await project()))),
    vscode.commands.registerCommand("protobench.showSerial", () => serial.show()),
    vscode.window.onDidChangeActiveTextEditor((editor) => void seen(editor)),
    vscode.workspace.onDidSaveTextDocument(async ({ uri }) => {
      // The program is compiled for who is looking at the bench. With the
      // bench put away, a save is only a save.
      const shown = bench.shows;
      const settings = vscode.workspace.getConfiguration("protobench");
      if (!shown || !settings.get<boolean>("runOnSave", true)) return;
      const source = await sourceOf(shown);
      if (source?.toString() !== uri.toString()) return;
      await buildAndRun(shown).catch(complain);
    }),
  );
  void seen(vscode.window.activeTextEditor);
  void scenarios.refresh().catch((why) => {
    if (!(why instanceof NotThere)) complain(why);
  });
  return { bench, scenarios, said: () => heard };
}
