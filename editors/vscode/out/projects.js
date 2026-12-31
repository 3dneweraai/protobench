"use strict";
// The projects of the folder that is open.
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
exports.textOf = exports.isThere = void 0;
exports.projectIn = projectIn;
exports.projectOf = projectOf;
exports.sourceOf = sourceOf;
const vscode = __importStar(require("vscode"));
const words_1 = require("./words");
const isThere = async (file) => vscode.workspace.fs.stat(file).then(() => true, () => false);
exports.isThere = isThere;
const textOf = async (file) => new TextDecoder().decode(await vscode.workspace.fs.readFile(file));
exports.textOf = textOf;
async function projectAt(file) {
    const firmware = (0, words_1.firmwareOf)(await (0, exports.textOf)(file).catch(() => ""));
    if (firmware === undefined)
        return undefined;
    const folder = vscode.Uri.joinPath(file, "..");
    return { file, folder, hex: vscode.Uri.joinPath(folder, firmware) };
}
/** The project of a folder: `project.json`, or the only one there is. */
async function projectIn(folder) {
    const named = await projectAt(vscode.Uri.joinPath(folder, "project.json"));
    if (named)
        return named;
    const files = await vscode.workspace.fs.readDirectory(folder).then((all) => all, () => []);
    const names = files.map(([name]) => name).filter((name) => name.endsWith(".json"));
    const all = await Promise.all(names.map((name) => projectAt(vscode.Uri.joinPath(folder, name))));
    const found = all.filter((project) => project !== undefined);
    return found.length === 1 ? found[0] : undefined;
}
/** The project a file is of: the one beside it, or above it for a scenario. */
async function projectOf(file) {
    if (file.scheme !== "file")
        return undefined;
    const beside = await projectAt(file) ?? await projectIn(vscode.Uri.joinPath(file, ".."));
    return beside ?? (/[\\/]tests[\\/][^\\/]+$/.test(file.fsPath)
        ? projectIn(vscode.Uri.joinPath(file, "..", ".."))
        : undefined);
}
/** The source of the program: a sketch or C, with the name of the program. */
async function sourceOf(project) {
    for (const ending of [".ino", ".c"]) {
        const source = project.hex.with({ path: project.hex.path.replace(/\.hex$/i, ending) });
        if (await (0, exports.isThere)(source))
            return source;
    }
    return undefined;
}
