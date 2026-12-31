"use strict";
// Opens a real VS Code with the extension in it, on a folder of projects made
// for this, and runs what is in `inside.ts` there.
//
// PROTOBENCH_COMMAND is the command it uses, PROTOBENCH_PICTURE where a
// picture of the screen goes, and PROTOBENCH_VSCODE the VS Code to open, in
// place of one that is downloaded.
Object.defineProperty(exports, "__esModule", { value: true });
const promises_1 = require("node:fs/promises");
const node_os_1 = require("node:os");
const node_path_1 = require("node:path");
const test_electron_1 = require("@vscode/test-electron");
async function main() {
    const extension = (0, node_path_1.resolve)(__dirname, "../..");
    const repository = (0, node_path_1.resolve)(extension, "../..");
    const folder = await (0, promises_1.mkdtemp)((0, node_path_1.join)((0, node_os_1.tmpdir)(), "protobench-vscode-"));
    for (const name of ["blink", "talk"]) {
        await (0, promises_1.cp)((0, node_path_1.join)(repository, "examples", name), (0, node_path_1.join)(folder, name), { recursive: true });
    }
    await (0, promises_1.cp)((0, node_path_1.join)(repository, ".github/fixtures/failing"), (0, node_path_1.join)(folder, "failing"), { recursive: true });
    await (0, promises_1.mkdir)((0, node_path_1.join)(folder, ".vscode"));
    await (0, promises_1.writeFile)((0, node_path_1.join)(folder, ".vscode/settings.json"), JSON.stringify({
        "protobench.command": process.env.PROTOBENCH_COMMAND ?? "protobench",
        "telemetry.telemetryLevel": "off",
        "workbench.startupEditor": "none",
    }));
    try {
        await (0, test_electron_1.runTests)({
            ...process.env.PROTOBENCH_VSCODE && { vscodeExecutablePath: process.env.PROTOBENCH_VSCODE },
            extensionDevelopmentPath: extension,
            extensionTestsPath: (0, node_path_1.join)(__dirname, "inside.js"),
            launchArgs: [folder, "--disable-extensions", "--disable-workspace-trust", "--no-sandbox",
                "--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"],
        });
    }
    finally {
        await (0, promises_1.rm)(folder, { recursive: true, force: true });
    }
}
main().catch((why) => {
    console.error(why);
    process.exit(1);
});
