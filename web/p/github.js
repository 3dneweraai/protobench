// What a page reads of a project on GitHub: its files, as GitHub serves them
// to anyone, and what GitHub says of the repository. Nothing is signed and
// nobody is asked for an account. What came is kept by the browser, so a
// project that was seen shows again with no network, or when GitHub asks to
// wait: it answers somebody with no account sixty questions an hour. The files
// are not among those, so only one question is asked for each project.
//
// Anyone can put anything in a repository, so every answer has a size past
// which it is not read.

const FILES = "https://raw.githubusercontent.com/";
const API = "https://api.github.com/repos/";
const KEPT = "protobench.projects";
/// How many answers are kept, and for how long one of the API is not asked again.
const MOST_KEPT = 60;
const FRESH = 10 * 60_000;

/// The project an address names: `owner/name`, first after its `?`, whatever
/// the place it was shared in put behind it. `null` when it names none. It
/// takes only what GitHub lets an account and a repository be called.
export const named = (query) => {
  const first = query.replace(/^\?/, "").split("&")[0].replace(/^open=/, "").replace(/=$/, "").replace(/%2f/i, "/");
  const [, owner, name] = first.match(/^([a-z0-9](?:-?[a-z0-9]){0,38})\/([\w-][\w.-]{0,99})$/i) ?? [];
  return !owner || /\.git$/i.test(name) ? null : `${owner}/${name}`;
};

/// A name that is only a name: nothing in it leads out of the repository.
export const isPlain = (name) => typeof name === "string" && /^[\w-][\w.-]{0,99}$/.test(name);

/// Where a file of a project is, for a program and for a person.
export const file = (at, name) => `${FILES}${at}/HEAD/${name}`;
export const repository = (at) => `https://github.com/${at}`;

const shelf = async () => { try { return await caches.open(KEPT); } catch { return null; } };

const keep = async (url, bytes) => {
  const kept = await shelf();
  try {
    await kept?.delete(url);
    await kept?.put(url, new Response(bytes, { headers: { "x-kept": String(Date.now()) } }));
    // What came first leaves first.
    const all = (await kept?.keys()) ?? [];
    for (const old of all.slice(0, Math.max(0, all.length - MOST_KEPT))) await kept.delete(old);
  } catch {
    // No room, or a browser that keeps nothing: it is asked for again.
  }
};

const find = async (url) => {
  try {
    const answer = await (await shelf())?.match(url);
    if (!answer) return null;
    return { bytes: new Uint8Array(await answer.arrayBuffer()), since: Number(answer.headers.get("x-kept")) };
  } catch {
    return null;
  }
};

/// Reads an answer up to `most` bytes, and leaves the rest where it is.
const read = async (answer, most) => {
  const pieces = [];
  let size = 0;
  let cut = false;
  const from = answer.body.getReader();
  while (!cut) {
    const { done, value } = await from.read();
    if (done) break;
    cut = size + value.length > most;
    pieces.push(cut ? value.subarray(0, most - size) : value);
    size += pieces.at(-1).length;
  }
  if (cut) from.cancel().catch(() => {});
  const bytes = new Uint8Array(size);
  let at = 0;
  for (const piece of pieces) { bytes.set(piece, at); at += piece.length; }
  return { bytes, cut };
};

/// Asks for something. `state` is `there`, with the `bytes` of it, whether it
/// was `cut` at `most`, and `since` when it was kept if it is not from now;
/// or why it did not come: `missing`, `busy` when GitHub asks to wait, `away`
/// when it cannot be reached. With `keeps` off, nothing of it is kept.
export const ask = async (url, most, fresh = 0, keeps = true) => {
  const before = await find(url);
  if (before && Date.now() - before.since < fresh) return { state: "there", cut: false, ...before, since: null };
  let answer = null;
  let state = "away";
  try {
    answer = await fetch(url, { credentials: "omit", referrerPolicy: "no-referrer", signal: AbortSignal.timeout(12_000) });
    if (answer.ok) {
      const { bytes, cut } = await read(answer, most);
      if (!cut && keeps) await keep(url, bytes);
      return { state: "there", bytes, cut, since: null };
    }
    if ([404, 410, 451].includes(answer.status)) state = "missing";
    if ([403, 429].includes(answer.status)) state = "busy";
  } catch {
    // No network, or an answer that stopped half way.
  }
  // What is not there any more is not shown from before: whoever made it may
  // have taken it away.
  if (state === "missing") await (await shelf())?.delete(url).catch(() => {});
  return before && state !== "missing" ? { state: "there", cut: false, ...before } : { state };
};

export const text = (answer) => (answer.state === "there" ? new TextDecoder().decode(answer.bytes) : null);

/// What GitHub says of the repository: only what is used, and only if it is
/// what it should be.
export const about = async (at) => {
  const answer = await ask(API + at, 256 * 1024, FRESH);
  let told = null;
  try { told = JSON.parse(text(answer)); } catch {}
  if (told === null || typeof told !== "object") return { state: answer.state === "there" ? "away" : answer.state };
  return {
    state: "there",
    at: named(String(told.full_name)) ?? at,
    description: typeof told.description === "string" ? told.description.slice(0, 500) : "",
    stars: Number.isSafeInteger(told.stargazers_count) ? told.stargazers_count : 0,
    pushed: Number.isNaN(Date.parse(told.pushed_at)) ? null : new Date(told.pushed_at),
  };
};

/// The picture of the bench, as an address for an `img`, or `null`. It is
/// shown only when it is a PNG no larger than the ones Protobench writes: a
/// few bytes can ask for a picture that takes all the memory there is. A list
/// of many projects does not keep theirs, which would put away the ones that
/// were opened.
export const picture = async (at, keeps = true) => {
  const { state, bytes, cut } = await ask(file(at, "preview.png"), 512 * 1024, 0, keeps);
  if (state !== "there" || cut || bytes.length < 33) return null;
  const isPng = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a].every((byte, n) => bytes[n] === byte);
  const sides = new DataView(bytes.buffer, bytes.byteOffset);
  const fits = (side) => side >= 1 && side <= 1024;
  if (!isPng || !fits(sides.getUint32(16)) || !fits(sides.getUint32(20))) return null;
  return URL.createObjectURL(new Blob([bytes], { type: "image/png" }));
};
