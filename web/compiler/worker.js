// Where the page compiles: apart from the bench, which goes on meanwhile.

import { Unreachable, compiler } from "./compile.js";

let made = null;
// Which compile is answered: what comes late of one that failed is not of the
// next.
let asked = 0;

/// What came of this version of the compiler, kept by the browser for the next
/// visit: a host of files has a page ask for each again after some minutes. A
/// browser that keeps nothing, or lets nobody in, only fetches it again.
const KEPT = "protobench-compiler ";
const fetched = async (address, base) => {
  const ask = () => fetch(address, { credentials: "omit", referrerPolicy: "no-referrer" });
  if (!address.href.startsWith(base) || !globalThis.caches) return ask();
  const kept = await caches.open(KEPT + base).catch(() => null);
  const there = await kept?.match(address).catch(() => null);
  if (there) return there;
  const response = await ask();
  // It is kept only if it comes whole.
  if (response.ok) kept?.put(address, response.clone()).catch(() => {});
  return response;
};
/// Forgets the compilers of before, or every one of them.
const forget = async (base) => {
  const names = await globalThis.caches?.keys() ?? [];
  const old = names.filter((name) => name.startsWith(KEPT) && name !== KEPT + base);
  await Promise.all(old.map((name) => caches.delete(name)));
};

onmessage = async ({ data: { number, code, isSketch, define, variant, others, base } }) => {
  asked = number;
  made ??= compiler({
    get: (address) => fetched(new URL(address, base), base),
    script: (name) => import(new URL(name, base)),
    tell: (got, all) => postMessage({ number: asked, got, all }),
  });
  try {
    postMessage({ number, done: await made.compile(code, isSketch, define, variant, others) });
    forget(base).catch(() => {});
  } catch (error) {
    const isAway = error instanceof Unreachable;
    // What was kept may be what is wrong, unless something only did not come.
    if (!isAway || error.isBroken) await forget().catch(() => {});
    postMessage(isAway
      ? { number, unreachable: error.message, library: error.library ?? null }
      : { number, broke: String(error?.stack ?? error) });
  }
};
