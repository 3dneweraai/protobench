// The page's way to its compiler: a worker, made the first time something is
// compiled, and kept for the next while there is one soon.

import { KEPT } from "./kept.js";

/// How long a compile may take once everything it needs is here.
const PATIENCE = 60_000;
/// How long one that compiles nothing stays. It takes hundreds of megabytes,
/// and coming back takes it about a second: the browser has its files.
const IDLE = 120_000;

const base = new URL(`avr/${KEPT.version}/`, document.baseURI).href;
let worker = null;
let last = Promise.resolve();
let asked = 0;
let idle;

const leave = () => {
  clearTimeout(idle);
  worker?.terminate();
  worker = null;
};

const one = (code, isSketch, tell, define, variant, others) => new Promise((done) => {
  clearTimeout(idle);
  worker ??= new Worker(new URL("worker.js", import.meta.url), { type: "module" });
  const number = ++asked;
  let late;
  const wait = () => {
    clearTimeout(late);
    late = setTimeout(() => end({ late: true }, true), PATIENCE);
  };
  const end = (made, isOver = false) => {
    clearTimeout(late);
    if (worker) worker.onmessage = null;
    // One that is stuck, or broken, is not asked again.
    if (isOver) leave();
    else idle = setTimeout(leave, IDLE);
    done(made);
  };
  worker.onmessage = ({ data }) => {
    // What was coming for one that failed goes on coming.
    if (data.number !== number) return;
    // While something comes, it is the line that is slow and not the code.
    if (data.all) { wait(); tell(data.got, data.all); return; }
    if (data.done) end(data.done);
    else if (data.broke) { console.warn(data.broke); end({ said: data.broke }, true); }
    else end(data);
  };
  worker.onerror = (event) => {
    event.preventDefault();
    end({ unreachable: event.message || "worker.js" }, true);
  };
  wait();
  worker.postMessage({ number, code, isSketch, define, variant, others, base });
});

/// Compiles plain C, or an Arduino sketch: `{ elf, said }`, with no `elf` when
/// it does not compile; `{ unreachable, library }` when the compiler, or a
/// library, did not come; `{ late }` when it was stopped. `tell(got, all)`
/// hears of the bytes that come. `define` and `variant` are what the Arduino
/// core calls the board: left out, the Uno. `others` are the files it has
/// besides, each its name and its text. One at a time.
export const compile = (code, isSketch, tell = () => {}, define, variant, others = []) => {
  const next = last.then(() => one(code, isSketch, tell, define, variant, others));
  last = next.catch(() => {});
  return next;
};
