// What a link to a project shows where it is shared: its name, what it does
// and its picture.
//
// The page of a project is made in the browser of whoever opens it, by a place
// that serves files, and what looks at a link to draw a card for it runs no
// script. So a link may come here, `/owner/name`: a person goes on to the page
// at once, and whoever draws cards is told what the project is. It keeps
// nothing and knows no secret, and the page works without it.
//
// Everything it reads was written by anyone, and is text in what it says.

import { opening } from "../../web/p/code.js";
import { file, isPlain, named } from "../../web/p/github.js";

const PAGE = "https://3dneweraai.github.io/protobench/p/";

/// Reads a file of GitHub up to `most` bytes: `null` when it does not come or
/// is larger, and `undefined` when GitHub says there is none.
const read = async (url, most) => {
  let answer;
  try {
    answer = await fetch(url, { headers: { "User-Agent": "protobench" }, signal: AbortSignal.timeout(5000),
      // The same for everyone who asks in the next minutes.
      cf: { cacheEverything: true, cacheTtlByStatus: { "200-299": 600, 404: 60 } } });
    if (answer.status === 404) return undefined;
    if (!answer.ok) return null;
    const pieces = [];
    let size = 0;
    for await (const piece of answer.body) {
      size += piece.length;
      if (size > most) return null;
      pieces.push(piece);
    }
    return await new Blob(pieces).text();
  } catch {
    return null;
  }
};

const isThere = async (url) => {
  try {
    const answer = await fetch(url, { method: "HEAD", headers: { "User-Agent": "protobench" }, signal: AbortSignal.timeout(5000) });
    return answer.ok && Number(answer.headers.get("content-length") ?? 0) <= 512 * 1024;
  } catch {
    return false;
  }
};

/// One line of text, with no letter that cannot be seen or that turns the
/// others around, and no longer than `most`.
const line = (text, most) => {
  if (typeof text !== "string") return "";
  const clean = [...text.slice(0, most * 4).replace(/[\p{Cc}\p{Cf}\p{Zl}\p{Zp}\p{Cs}\p{Co}\s]+/gu, " ").trim()];
  return clean.length > most ? `${clean.slice(0, most - 1).join("").trimEnd()}…` : clean.join("");
};
const safe = (text) => text.replace(/[&<>"'`]/g, (letter) => `&#${letter.codePointAt(0)};`);

/// What takes a person whose browser does not say it is one to the page.
const GO = "location.replace(document.links[0].href)";
const hash = async (text) => {
  const bytes = new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text)));
  return btoa(String.fromCharCode(...bytes));
};

const say = async (status, { title, about, picture, at, to, isKept }) => {
  const tags = [["og:type", "website"], ["og:site_name", "Protobench"], ["og:title", title], ["og:description", about],
    ["og:url", at], ["og:image", picture], ["og:image:type", picture && "image/png"], ["og:image:alt", picture && `The bench of ${title}`]]
    .filter(([, value]) => value).map(([name, value]) => `<meta property="${name}" content="${safe(value)}">`);
  const page = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>${safe(title)}</title>
<meta name="description" content="${safe(about)}">
<meta name="twitter:card" content="${picture ? "summary_large_image" : "summary"}">
${tags.join("\n")}
<link rel="canonical" href="${safe(to)}">
</head><body><p><a href="${safe(to)}">${safe(title)}</a></p><p>${safe(about)}</p>
<script>${GO}</script></body></html>
`;
  return new Response(page, {
    status,
    headers: {
      "Content-Type": "text/html; charset=utf-8",
      "Content-Security-Policy": `default-src 'none'; script-src 'sha256-${await hash(GO)}'; base-uri 'none'; form-action 'none'`,
      "X-Content-Type-Options": "nosniff",
      "Referrer-Policy": "no-referrer",
      "Cache-Control": isKept ? "public, max-age=600" : "no-store",
      Vary: "Sec-Fetch-Mode",
    },
  });
};

/// Answers for `/owner/name`, after the path it is `under` where it is served.
export const card = async (request, under = "") => {
  if (request.method !== "GET" && request.method !== "HEAD") return new Response(null, { status: 405, headers: { Allow: "GET, HEAD" } });
  const { origin, pathname } = new URL(request.url);
  const project = named(pathname.slice(under.length).replace(/^\//, "").replace(/\/$/, ""));
  const to = project ? `${PAGE}?${project}` : new URL("..", PAGE).href;
  // A browser that opens a link says so, and what draws cards does not.
  if (request.headers.get("Sec-Fetch-Mode") === "navigate") {
    return new Response(null, { status: 302, headers: { Location: to, "Cache-Control": "no-store", Vary: "Sec-Fetch-Mode" } });
  }
  const general = "Circuits on a breadboard, that run in the browser.";
  if (!project) return say(404, { title: "Protobench", about: general, at: to, to });

  const at = `${origin}${under}/${project}`;
  const [told, hasPicture] = await Promise.all([read(file(project, "project.json"), 512 * 1024), isThere(file(project, "preview.png"))]);
  let its = null;
  try { its = JSON.parse(told); } catch {}
  // Nothing is said in the name of a repository that is no project.
  if (told === undefined || (told && !Array.isArray(its?.parts))) return say(404, { title: "Protobench", about: general, at: to, to });
  const source = isPlain(its?.source) ? await read(file(project, its.source), 256 * 1024) : null;
  const author = line(its?.author, 80);
  const about = line(opening(source ?? ""), 200)
    || `A circuit on a breadboard${author && `, by ${author}`}. It runs in your browser, with its schematic, its code and what to buy.`;
  return say(200, {
    title: line(its?.name, 90) || project,
    about,
    picture: hasPicture ? file(project, "preview.png") : "",
    at,
    to,
    // GitHub did not answer: the next one asks again.
    isKept: Boolean(told),
  });
};

export default { fetch: (request) => card(request) };
