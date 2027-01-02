// Programs that other people wrote, and that run on real boards, run here as
// they are: fetched at the commit each list of scripts/real-programs/ names,
// compiled unchanged for the board, and held to what a person would see.
//
//     node scripts/real-programs.mjs [--program PATH] [--board ID] [--only PATTERN]
//                                    [--list NAME] [--out FOLDER] [--blank] [--write]
//
// It asks `protobench mcp` to `build` the circuit with the program, as an
// assistant would, and `protobench test` tries what has to be seen. None of
// those programs is in this repository: they go under target/real-programs.
// What does not run is in the lists too, with why: one that begins to run fails
// here until its line says so.
//
// With `--blank` each circuit gets a program that does nothing, and what has to
// be seen must not be: a list that asks for nothing proves nothing. What came of
// all of them is in docs/real-programs.md, in both languages, which `--write`
// writes and a whole run compares.

import { execFileSync, spawn, spawnSync } from "node:child_process";
import { appendFile, mkdir, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { basename, dirname, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

import { BOARDS, count, guide, table } from "./real-programs/tell.mjs";

const root = fileURLToPath(new URL("../", import.meta.url));
const given = (name) => {
  const at = process.argv.indexOf(`--${name}`);
  return at < 0 ? undefined : process.argv[at + 1];
};
const out = resolve(given("out") ?? join(root, "target/real-programs"));
const program = resolve(given("program") ?? join(root, "target/release/protobench"));
const isBlank = process.argv.includes("--blank");
const wanted = new RegExp(given("only") ?? "");

/// The repository of a list at its commit, and nothing of it is run here.
const fetched = async ({ id, address, commit }, libraries) => {
  const folder = join(out, "from", id);
  const git = (...args) => execFileSync("git", ["-C", folder, "-c", "core.hooksPath=/dev/null", ...args],
    { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], env: { ...process.env, GIT_TERMINAL_PROMPT: "0" } }).trim();
  await mkdir(folder, { recursive: true });
  const has = () => { try { return git("rev-parse", "--show-toplevel") === folder && git("rev-parse", "HEAD") === commit; } catch { return false; } };
  if (!has()) {
    await rm(folder, { recursive: true, force: true });
    await mkdir(folder, { recursive: true });
    // Only what is compiled: one of them has 2 GB of pictures beside it.
    git("init", "-q");
    git("remote", "add", "origin", address);
    git("sparse-checkout", "set", "--no-cone", ".gitmodules", ...["ino", "pde", "h", "hpp", "c", "cpp"].map((end) => `*.${end}`));
    git("fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", commit);
    git("checkout", "-q", "--force", "FETCH_HEAD");
  }
  if (!has()) throw new Error(`${address} is not at ${commit}`);
  // A library of another author is at the commit that this one keeps it at.
  const others = libraries.filter((path) => git("ls-tree", "HEAD", path).startsWith("160000"));
  if (others.length) git("submodule", "--quiet", "update", "--init", "--depth", "1", "--", ...others);
  return folder;
};

/// `protobench mcp`, asked one thing at a time.
const bench = () => {
  const server = spawn(program, ["mcp"], { stdio: ["pipe", "pipe", "inherit"] });
  const waiting = new Map();
  let last = 0;
  createInterface({ input: server.stdout }).on("line", (line) => {
    const { id, result, error } = JSON.parse(line);
    waiting.get(id)?.({ result, error });
    waiting.delete(id);
  });
  server.on("exit", (code) => {
    for (const answer of waiting.values()) answer({ error: { message: `protobench ended with ${code}` } });
  });
  const ask = (method, params) => new Promise((answer) => {
    waiting.set(++last, answer);
    server.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: last, method, params })}\n`);
  });
  return {
    start: () => ask("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "real-programs", version: "1" } }),
    /// What a tool says. One that refuses is an error.
    async call(name, args) {
      const { result, error } = await ask("tools/call", { name, arguments: args });
      const said = error?.message ?? result.content.filter((one) => one.type === "text").map((one) => one.text).join("\n");
      if (error || result.isError) throw new Error(said);
      return said;
    },
    end: () => server.stdin.end(),
  };
};

const BLANK = "void setup() {}\nvoid loop() {}\n";

/// Runs one on a board: nothing when all that should be seen was, and what went
/// wrong otherwise.
const tried = async (tools, one, board, sources, from) => {
  const file = join(sources, one.path);
  const name = basename(one.path).replace(/\.\w+$/, "");
  const folder = join(out, board, from.id, one.id);
  await rm(folder, { recursive: true, force: true });
  await mkdir(folder, { recursive: true });
  const path = join(folder, `${name}.json`);
  const { parts, nets, generators } = typeof one.circuit === "function" ? one.circuit(board) : one.circuit;
  // The other tabs of a sketch go after it, as docs/program-files.md says, and
  // so do the files of a library its author keeps with it and the bench has not.
  const tabs = async (folder) => (await readdir(folder)).filter((other) => /\.(ino|h|hpp|c|cpp)$/.test(other)).sort().map((other) => join(folder, other));
  const beside = (await Promise.all([dirname(file), ...(one.libraries ?? []).map((name) => join(sources, name))].map(tabs))).flat().filter((other) => other !== file);
  const code = async () => {
    const [main, ...others] = await Promise.all([file, ...beside].map((one) => readFile(one, "utf8")));
    return [main, ...others.map((body, n) => `//// file: ${basename(beside[n])}\n${body}`)].join("\n");
  };
  try {
    const asked = { path, name, board, parts, nets, code: isBlank ? BLANK : await code() };
    await tools.call("build", asked).catch((error) => {
      // What has no room on the breadboard goes on the desk, as anyone does.
      if (!error.message.startsWith("no room left")) throw error;
      return tools.call("build", { ...asked, layout: "loose" });
    });
    if (generators) await tools.call("drive", { path, generators });
    // A scenario is YAML, which JSON is too.
    await mkdir(join(folder, "tests"));
    await writeFile(join(folder, "tests", `${name}.yaml`), JSON.stringify({ name, ...(one.dangers && { dangers: one.dangers }), steps: typeof one.sees === "function" ? one.sees(board) : one.sees }));
    const { status, stdout, stderr } = spawnSync(program, ["test", path, "--no-build"], { encoding: "utf8" });
    return status === 0 && /^1 passed, 0 failed/m.test(stdout) ? null : stdout + stderr;
  } catch (error) {
    return error.message;
  }
};

const names = (await readdir(new URL("real-programs/", import.meta.url))).filter((name) => !["tell.mjs", "with.mjs"].includes(name));
// A file has one list, or some.
const lists = (await Promise.all(names.sort().map(async (name) => (await import(`./real-programs/${name}`)).default))).flat()
  .filter(({ id }) => !given("list") || given("list") === id);
const tools = bench();
await tools.start();
const rows = [];
let wrong = 0;
let blanks = 0;
for (const { programs, ...from } of lists) {
  const sources = await fetched(from, [...new Set(programs.flatMap(({ libraries = [] }) => libraries))]);
  for (const one of programs) {
    if (!wanted.test(one.path)) continue;
    const row = { ...one, from, on: {} };
    rows.push(row);
    for (const board of BOARDS) {
      if (given("board") && given("board") !== board) continue;
      const not = one.not?.[board] ?? one.not?.all;
      if (not) { row.on[board] = { not }; continue; }
      const gap = one.gap?.[board] ?? one.gap?.all;
      if (isBlank && (gap || one.isQuiet)) continue;
      // One the bench has not the parts for is counted, and not tried.
      if (!one.sees) { row.on[board] = { gap }; continue; }
      const started = Date.now();
      const said = await tried(tools, one, board, sources, from);
      const seconds = ((Date.now() - started) / 1000).toFixed(1);
      row.on[board] = said ? { gap: gap ?? "?" } : { runs: true };
      if (isBlank) {
        blanks++;
        if (said && !said.includes("FAIL")) throw new Error(said);
        if (!said) { wrong++; console.log(`! ${board} ${one.path}: a program that does nothing does as well`); }
        continue;
      }
      // As the list says it goes.
      const isAsTold = Boolean(said) === Boolean(gap);
      if (!isAsTold) wrong++;
      const how = said ? "does not run" : "runs";
      console.log(`${isAsTold ? "  " : "! "}${board} ${one.path}: ${how}, in ${seconds} s${gap ? ` (${gap.en})` : ""}`);
      if (!isAsTold) console.log(said ? said.replace(/^/gm, "      ") : "      its line says it does not: take that away");
    }
  }
}
tools.end();
if (isBlank) {
  console.log(`${blanks} circuits with a program that does nothing: ${wrong} could not tell`);
  process.exit(wrong ? 1 : 0);
}
const isWhole = !given("only") && !given("list") && !given("board");
for (const [language, name] of isWhole ? [["en", "real-programs.md"], ["pt", "real-programs.pt-BR.md"]] : []) {
  const file = join(root, "docs", name);
  const was = await readFile(file, "utf8");
  const now = was.replace(/(<!-- told -->\n)[^]*(<!-- \/told -->)/, (_, from, to) => `${from}${guide(lists, rows, language)}\n${to}`);
  if (process.argv.includes("--write")) await writeFile(file, now);
  else if (now !== was) { wrong++; console.log(`! docs/${name} says something else: write it with --write`); }
}
const told = `${count(rows, "en")}\n\n${table(rows, "en")}\n`;
await writeFile(join(out, "told.md"), told);
await writeFile(join(out, "told.json"), JSON.stringify(rows.map(({ path, from, on }) => ({ from: from.id, path, on })), null, 1));
console.log(`\n${count(rows, "en")}`);
if (process.env.GITHUB_STEP_SUMMARY) await appendFile(process.env.GITHUB_STEP_SUMMARY, told);
process.exitCode = wrong ? 1 : 0;
