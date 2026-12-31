// Opens a real VS Code with the extension in it, on a folder of projects made
// for this, and runs what is in `inside.ts` there.
//
// PROTOBENCH_COMMAND is the command it uses, PROTOBENCH_PICTURE where a
// picture of the screen goes, and PROTOBENCH_VSCODE the VS Code to open, in
// place of one that is downloaded.

import { cp, mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { runTests } from "@vscode/test-electron";

async function main(): Promise<void> {
  const extension = resolve(__dirname, "../..");
  const repository = resolve(extension, "../..");
  const folder = await mkdtemp(join(tmpdir(), "protobench-vscode-"));
  for (const name of ["blink", "talk"]) {
    await cp(join(repository, "examples", name), join(folder, name), { recursive: true });
  }
  await cp(join(repository, ".github/fixtures/failing"), join(folder, "failing"), { recursive: true });
  await mkdir(join(folder, ".vscode"));
  await writeFile(join(folder, ".vscode/settings.json"), JSON.stringify({
    "protobench.command": process.env.PROTOBENCH_COMMAND ?? "protobench",
    "telemetry.telemetryLevel": "off",
    "workbench.startupEditor": "none",
  }));
  try {
    await runTests({
      ...process.env.PROTOBENCH_VSCODE && { vscodeExecutablePath: process.env.PROTOBENCH_VSCODE },
      extensionDevelopmentPath: extension,
      extensionTestsPath: join(__dirname, "inside.js"),
      launchArgs: [folder, "--disable-extensions", "--disable-workspace-trust", "--no-sandbox",
        "--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"],
    });
  } finally {
    await rm(folder, { recursive: true, force: true });
  }
}

main().catch((why) => {
  console.error(why);
  process.exit(1);
});
