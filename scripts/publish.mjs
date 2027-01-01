// Makes the folder that goes to the site out of `web/`, once it is built.
//
// A host of files, as GitHub Pages is, lets a browser and the servers on the
// way keep each file for some minutes, each by itself: after a new site goes
// up, somebody may get the script of one with the WebAssembly of another, and
// that opens nothing. So what a page runs is in a folder named after what is in
// it, `v/<hash>/`, which never changes, and each page says which one is its. A
// page that was kept still finds its own: the folders of the last sites stay
// for a while.
//
// Usage: node scripts/publish.mjs web site versions
// `versions` keeps those folders from one time to the next. It may not be there.

import { createHash } from "node:crypto";
import { cp, mkdir, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

/// Where what a page runs is, and what of it that is.
const FOLDERS = ["compiler", "embed", "gallery", "p", "pkg", "shop"];
const RUNS = /\.(css|js|wasm)$/;
/// For how long after another took its place a folder stays, and how many do. A
/// page that is left open asks for the bench when somebody presses play.
const DAY = 24 * 60 * 60 * 1000;
const MOST = 5;

const PAGES = ["index.html", "embed/index.html", "gallery/index.html", "p/index.html", "shop/index.html"];
/// What of its own a page asks for: a script, a style, or a module a script in
/// it imports.
const OWN = /((?:src|href)=|from )"((?![a-z]+:|\/)[^"]+\.(?:css|js))"/g;

export const publish = async (web, site, versions, now = new Date()) => {
  const files = [];
  for (const folder of FOLDERS) {
    for (const name of (await readdir(join(web, folder))).sort()) if (RUNS.test(name)) files.push(`${folder}/${name}`);
  }
  const hash = createHash("sha256");
  for (const file of files) {
    const bytes = await readFile(join(web, file));
    hash.update(`${file} ${bytes.length}\n`).update(bytes);
  }
  const its = hash.digest("hex").slice(0, 16);

  const kept = JSON.parse(await readFile(join(versions, "versions.json"), "utf8").catch(() => "{}"));
  for (const name of Object.keys(kept)) if (name !== its) kept[name] ??= now.toISOString();
  kept[its] = null;
  const last = Object.keys(kept).filter((name) => kept[name] && now - new Date(kept[name]) < DAY)
    .sort((one, other) => kept[other].localeCompare(kept[one])).slice(0, MOST);
  for (const name of Object.keys(kept)) {
    if (name === its || last.includes(name)) continue;
    delete kept[name];
    await rm(join(versions, name), { recursive: true, force: true });
  }
  for (const file of files) await cp(join(web, file), join(versions, its, file));
  await writeFile(join(versions, "versions.json"), `${JSON.stringify(kept, null, 2)}\n`);

  await rm(site, { recursive: true, force: true });
  await mkdir(site, { recursive: true });
  await cp(web, site, { recursive: true });
  await cp(versions, join(site, "v"), { recursive: true });
  for (const page of PAGES) {
    // As the page itself finds them: beside it, or in the folder over it.
    const [folder, up] = page.includes("/") ? [page.split("/")[0], "../"] : ["", "./"];
    const text = await readFile(join(site, page), "utf8");
    await writeFile(join(site, page), text.replace(OWN, (_, before, address) => {
      const file = join(folder, address);
      if (!files.includes(file)) throw new Error(`${page} asks for ${address}, which is not there`);
      return `${before}"${up}v/${its}/${file}"`;
    }));
  }
  return { its, kept: Object.keys(kept) };
};

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const [web, site, versions] = process.argv.slice(2);
  if (!versions) throw new Error("Usage: node scripts/publish.mjs web site versions");
  const { its, kept } = await publish(web, site, versions);
  console.log(`${site} runs ${its}, and has ${kept.length - 1} from before`);
}
