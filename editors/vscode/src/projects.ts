// The projects of the folder that is open.

import * as vscode from "vscode";
import { firmwareOf } from "./words";

export interface Project {
  /** Its file. */
  file: vscode.Uri;
  folder: vscode.Uri;
  /** Its program, compiled. */
  hex: vscode.Uri;
}

export const isThere = async (file: vscode.Uri): Promise<boolean> =>
  vscode.workspace.fs.stat(file).then(() => true, () => false);

export const textOf = async (file: vscode.Uri): Promise<string> =>
  new TextDecoder().decode(await vscode.workspace.fs.readFile(file));

async function projectAt(file: vscode.Uri): Promise<Project | undefined> {
  const firmware = firmwareOf(await textOf(file).catch(() => ""));
  if (firmware === undefined) return undefined;
  const folder = vscode.Uri.joinPath(file, "..");
  return { file, folder, hex: vscode.Uri.joinPath(folder, firmware) };
}

/** The project of a folder: `project.json`, or the only one there is. */
export async function projectIn(folder: vscode.Uri): Promise<Project | undefined> {
  const named = await projectAt(vscode.Uri.joinPath(folder, "project.json"));
  if (named) return named;
  const files = await vscode.workspace.fs.readDirectory(folder).then((all) => all, () => []);
  const names = files.map(([name]) => name).filter((name) => name.endsWith(".json"));
  const all = await Promise.all(names.map((name) => projectAt(vscode.Uri.joinPath(folder, name))));
  const found = all.filter((project) => project !== undefined);
  return found.length === 1 ? found[0] : undefined;
}

/** The project a file is of: the one beside it, or above it for a scenario. */
export async function projectOf(file: vscode.Uri): Promise<Project | undefined> {
  if (file.scheme !== "file") return undefined;
  const beside = await projectAt(file) ?? await projectIn(vscode.Uri.joinPath(file, ".."));
  return beside ?? (/[\\/]tests[\\/][^\\/]+$/.test(file.fsPath)
    ? projectIn(vscode.Uri.joinPath(file, "..", ".."))
    : undefined);
}

/** The source of the program: a sketch or C, with the name of the program. */
export async function sourceOf(project: Project): Promise<vscode.Uri | undefined> {
  for (const ending of [".ino", ".c"]) {
    const source = project.hex.with({ path: project.hex.path.replace(/\.hex$/i, ending) });
    if (await isThere(source)) return source;
  }
  return undefined;
}
