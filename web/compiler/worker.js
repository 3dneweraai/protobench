// Where the page compiles: apart from the bench, which goes on meanwhile.

import { Unreachable, compiler } from "./compile.js";

let made = null;

onmessage = async ({ data: { code, isSketch, base } }) => {
  made ??= compiler({
    get: (address) => fetch(new URL(address, base), { credentials: "omit", referrerPolicy: "no-referrer" }),
    script: (name) => import(new URL(name, base)),
    tell: (got, all) => postMessage({ got, all }),
  });
  try {
    postMessage({ done: await made.compile(code, isSketch) });
  } catch (error) {
    postMessage(error instanceof Unreachable
      ? { unreachable: error.message, library: error.library ?? null }
      : { broke: String(error?.stack ?? error) });
  }
};
