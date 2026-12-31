// Makes what stays at the address the site had before it had one of its own,
// https://3dneweraai.github.io/protobench/: pages that send whoever comes to
// the same place in the new one, with the query and the fragment as they
// came, so that a link somebody kept still opens what it named.
//
// That address is shared with every other site of the organization, which
// read what a page kept there. So the account somebody connected there is
// forgotten on the way: it is connected again where nobody else reads it.
//
// Usage: node scripts/moved.mjs moved

import { mkdir, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

export const SITE = "https://protobench.3dneweraai.com";
/// The folders the site had, each a page of its own. Anything else that is
/// asked for gets `404.html`, which goes on the same way.
const PAGES = ["", "accuracy/", "embed/", "p/", "shop/"];

/// Where in the new site what was asked for here is.
export const there = (pathname, search = "", fragment = "") =>
  `${SITE}${pathname.replace(/^\/protobench(?=\/|$)/, "") || "/"}${search}${fragment}`;

const page = (folder) => `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>Protobench</title>
<meta name="robots" content="noindex">
<link rel="canonical" href="${SITE}/${folder}">
<script>
try { localStorage.removeItem("protobench.account"); } catch {}
const there = ${there};
const SITE = ${JSON.stringify(SITE)};
location.replace(there(location.pathname, location.search, location.hash));
</script>
</head><body><p><a href="${SITE}/${folder}">Protobench is at ${SITE.replace("https://", "")} now.
O Protobench agora fica em ${SITE.replace("https://", "")}.</a></p></body></html>
`;

export const moved = async (to) => {
  for (const folder of PAGES) {
    await mkdir(join(to, folder), { recursive: true });
    await writeFile(join(to, folder, "index.html"), page(folder));
  }
  await writeFile(join(to, "404.html"), page(""));
};

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const [to] = process.argv.slice(2);
  if (!to) {
    console.error("usage: node scripts/moved.mjs <folder>");
    process.exit(2);
  }
  await moved(to);
}
