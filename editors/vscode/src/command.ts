// The `protobench` command, which compiles and tries what is in the folder.

import { spawn } from "node:child_process";
import * as vscode from "vscode";

export interface Ended { code: number; out: string; error: string }

/** The command is not on this computer, or not where the settings say. */
export class NotThere extends Error {}

export function commandOf(): string {
  return vscode.workspace.getConfiguration("protobench").get<string>("command") || "protobench";
}

/** Runs it to its end, or until that is no longer wanted. */
export function run(args: string[], cwd: string, token?: vscode.CancellationToken): Promise<Ended> {
  const command = commandOf();
  return new Promise((done, failed) => {
    const child = spawn(command, args, { cwd, shell: false, windowsHide: true });
    let [out, error] = ["", ""];
    child.stdout.setEncoding("utf8").on("data", (text: string) => { out += text; });
    child.stderr.setEncoding("utf8").on("data", (text: string) => { error += text; });
    const stop = token?.onCancellationRequested(() => child.kill());
    child.on("error", (why: NodeJS.ErrnoException) => {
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
export async function tell(why: unknown): Promise<void> {
  const text = why instanceof Error ? why.message : String(why);
  if (!(why instanceof NotThere)) {
    void vscode.window.showErrorMessage(`Protobench: ${text}`);
    return;
  }
  const [how, where] = ["How to install it", "Say where it is"];
  const picked = await vscode.window.showErrorMessage(text, how, where);
  if (picked === how) {
    void vscode.env.openExternal(vscode.Uri.parse("https://github.com/3dneweraai/protobench#readme"));
  } else if (picked === where) {
    void vscode.commands.executeCommand("workbench.action.openSettings", "protobench.command");
  }
}
