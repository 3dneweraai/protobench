// The bench of a project alone, for another page to have in an iframe:
// `…/embed/?owner/name`. Until somebody presses play it is a picture and a
// button, and costs the page it is in no more than that. See
// docs/project-page.md.
//
// What follows the project in the address is `&inputs`, `&serial` and `&code`,
// which open with the bench; `&plot`, the serial port as curves; `&theme=light` or `&theme=dark`, instead of the
// one of the page around it; `&language=en` or `&language=pt`; and `&play`,
// which waits for nobody.

import { colored } from "../p/code.js";
import { about, ask, file, isPlain, named, picture, text } from "../p/github.js";
import { TROUBLES } from "../p/troubles.js";

const PANELS = ["inputs", "serial", "code"];
/// Narrower than this only one of them shows at a time. As in embed.css.
const NARROW = 720;

const asked = new URLSearchParams(location.search.replace(/^\?[^&]*&?/, ""));
const kept = (() => { try { return localStorage.getItem("protobench.language"); } catch { return null; } })();
const portuguese = (asked.get("language") ?? kept ?? navigator.language ?? "").toLowerCase().startsWith("pt");
const say = (english, inPortuguese) => (portuguese ? inPortuguese : english);
const of = (pair) => pair[portuguese ? 1 : 0];

const at = (id) => document.getElementById(id);
const element = (name, set = {}, ...inside) => {
  const made = Object.assign(document.createElement(name), set);
  made.append(...inside);
  return made;
};
const project = named(location.search);
let bench = null;

// The colors of the page around it, which is what a browser answers here for
// a page in a frame, unless the address asks for the others.
const light = matchMedia("(prefers-color-scheme: light)");
const theme = () => {
  const wanted = asked.get("theme");
  const isDay = wanted === "light" || (wanted !== "dark" && light.matches);
  document.documentElement.dataset.theme = isDay ? "light" : "dark";
  bench?.day(isDay);
};
light.addEventListener("change", theme);

const tell = (words, again = null) => {
  at("said").hidden = !words;
  at("said").firstElementChild.textContent = words;
  const button = at("said").lastElementChild;
  button.hidden = !again;
  button.textContent = say("Try again", "Tentar de novo");
  button.onclick = again;
};
const trouble = (state) => {
  const told = TROUBLES[state];
  tell(`${of(told)}. ${told[portuguese ? 3 : 2]}`, state === "busy" || state === "away" ? begin : null);
  document.documentElement.dataset.state = state;
};

// ---- What stands beside the bench.

const open = new Set();
const show = () => {
  for (const id of PANELS) {
    at(id).hidden = !open.has(id);
    const tab = at("tabs").querySelector(`[data-panel="${id}"]`);
    tab.setAttribute("aria-expanded", String(open.has(id)));
  }
  at("panels").hidden = ![...open].some((id) => !at("tabs").querySelector(`[data-panel="${id}"]`).hidden);
  follow();
};
const toggle = (id) => {
  const opens = !open.has(id);
  if (opens && innerWidth < NARROW) open.clear();
  if (opens) open.add(id); else open.delete(id);
  show();
};

/// A button that is down for as long as a finger, or a key, is on it.
const hold = (name, part, key) => {
  const button = element("button", { type: "button", className: "wide hold", textContent: name });
  const press = (down) => {
    if (button.classList.contains("held") === down) return;
    button.classList.toggle("held", down);
    bench.press(part, key, down);
  };
  button.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    button.setPointerCapture(event.pointerId);
    press(true);
  });
  for (const end of ["pointerup", "pointercancel", "lostpointercapture", "blur"]) button.addEventListener(end, () => press(false));
  button.addEventListener("keydown", (event) => {
    if (event.key !== " " && event.key !== "Enter") return;
    event.preventDefault();
    press(true);
  });
  button.addEventListener("keyup", () => press(false));
  button.addEventListener("contextmenu", (event) => event.preventDefault());
  return button;
};

const amount = (value, step, unit) => {
  const number = value.toLocaleString(portuguese ? "pt-BR" : "en", { maximumFractionDigits: step < 1 ? 1 : 0 });
  return unit === "%" ? `${number}%` : `${number} ${unit}`;
};

/// One control for each thing a visitor changes, and what sets it again when
/// it was changed on the bench itself.
let controls = [];
const makeControls = () => {
  const told = JSON.parse(bench.controls() ?? "[]").slice(0, 100);
  controls = told.map((one) => {
    const { part, way, look } = one;
    const name = of(one.name);
    const title = element("span", {}, element("b", { textContent: one.title.slice(0, 80), dir: "auto" }), ` ${of(one.what)}`);
    const label = element("div", { className: "label" }, title);
    const row = element("li", {}, label);
    row.dataset.look = look;
    const called = `${one.title.slice(0, 80)}, ${name}`;
    let set = () => {};
    if (look === "hold") {
      const button = hold(name, part, 0);
      button.setAttribute("aria-label", called);
      row.append(button);
    } else if (look === "keys") {
      const keys = element("div", { className: "keys" }, ...one.keys.map((key, n) => hold(key, part, n)));
      keys.style.gridTemplateColumns = `repeat(${one.across}, 1fr)`;
      row.append(keys);
    } else if (look === "tick") {
      const box = element("input", { type: "checkbox" });
      box.onchange = () => bench.turn(part, way, box.checked ? 1 : 0);
      row.append(element("label", { className: "tick" }, box, name));
      set = (now) => { box.checked = now; };
    } else if (look === "clicks") {
      let now = one.at;
      const output = element("output");
      const step = (by, words) => element("button", { type: "button", className: "wide", textContent: words,
        onclick: () => { set(now + by); bench.turn(part, way, now); } });
      set = (to) => { now = to; output.textContent = String(to); };
      label.append(output);
      row.append(element("div", { className: "clicks" }, step(-1, say("− 1 click", "− 1 clique")), step(1, say("+ 1 click", "+ 1 clique"))));
    } else if (look === "date") {
      // Seconds since 2000, of no zone: the page writes and reads them as if
      // they were of Greenwich, and so changes none.
      const began = Date.UTC(2000, 0, 1);
      const written = (at) => new Date(began + at * 1000).toISOString().slice(0, 19);
      const field = element("input", { type: "datetime-local", step: 1, min: written(one.ends[0]), max: written(one.ends[1]) });
      field.setAttribute("aria-label", called);
      field.onchange = () => {
        const at = (Date.parse(`${field.value}Z`) - began) / 1000;
        if (Number.isFinite(at)) bench.turn(part, way, at);
      };
      set = (now) => { field.value = written(now); };
      row.append(field);
    } else if (look === "slide") {
      const slider = element("input", { type: "range", min: one.ends[0], max: one.ends[1], step: one.step });
      slider.setAttribute("aria-label", called);
      const output = element("output");
      set = (now) => {
        slider.value = now;
        output.textContent = amount(now, one.step, one.unit);
        slider.setAttribute("aria-valuetext", output.textContent);
      };
      slider.oninput = () => { set(Number(slider.value)); bench.turn(part, way, Number(slider.value)); };
      label.append(output);
      row.append(slider);
    }
    if (one.at !== undefined) set(one.at);
    return { part, way, row, set, at: one.at };
  });
  at("inputs").querySelector("ul").replaceChildren(...controls.map(({ row }) => row));
};
const followControls = () => {
  for (const { part, way, at: now } of JSON.parse(bench.controls() ?? "[]")) {
    const control = controls.find((one) => one.part === part && one.way === way);
    if (!control || now === undefined || now === control.at) continue;
    control.at = now;
    // Not under the hand of who is turning it.
    if (!control.row.contains(document.activeElement)) control.set(now);
  }
};

let heard = "";
const followSerial = () => {
  const told = bench.serial() ?? "[]";
  if (told === heard) return;
  heard = told;
  const lines = JSON.parse(told);
  const pre = at("serial").querySelector("pre");
  const wasAtEnd = pre.scrollHeight - pre.scrollTop - pre.clientHeight < 24;
  pre.replaceChildren(...(lines.length > 0
    ? lines.map(([line, typed]) => element("span", { textContent: `${typed ? "> " : ""}${line}\n`, className: typed ? "typed" : "" }))
    : [element("span", { className: "empty", textContent: say("The board has said nothing yet.", "A placa ainda não disse nada.") })]));
  if (wasAtEnd) pre.scrollTop = pre.scrollHeight;
};

// The numbers it says, as curves: drawn as the plotter of the window does,
// with the round numbers that one draws them between.
let views = asked.has("plot") ? "plot" : "text";
const drawing = (name, set) => {
  const made = document.createElementNS("http://www.w3.org/2000/svg", name);
  for (const [key, value] of Object.entries(set)) made.setAttribute(key, value);
  return made;
};
let drawn = "";
const followPlot = () => {
  const svg = at("plot").querySelector("svg");
  const { clientWidth: wide, clientHeight: tall } = svg;
  const told = bench.plot() ?? "";
  if (`${told} ${wide} ${tall}` === drawn) return;
  drawn = `${told} ${wide} ${tall}`;
  const { names, lines, marks, shown } = JSON.parse(told || "{}");
  at("plot").dataset.empty = lines?.length > 0 ? "no" : "yes";
  if (!lines?.length || wide < 40 || tall < 40) return;
  const [low, high] = [marks[0][0], marks.at(-1)[0]];
  const left = 8 + 6.5 * Math.max(...marks.map(([, words]) => words.length));
  const x = (n) => left + (wide - left - 6) * (shown - lines.length + n) / (shown - 1);
  const y = (value) => 8 + (tall - 16) * (1 - (value - low) / (high - low));
  const near = (number) => number.toFixed(1);
  svg.replaceChildren(...marks.flatMap(([value, words]) => {
    const label = drawing("text", { x: left - 6, y: near(y(value) + 3.5), "text-anchor": "end" });
    label.textContent = words;
    return [drawing("line", { x1: left, x2: wide - 6, y1: near(y(value)), y2: near(y(value)) }), label];
  }), ...names.map((_, curve) => {
    // What was not said in a line goes on in the next.
    const points = lines.flatMap((line, n) => (line[curve] === null ? [] : [`${near(x(n))},${near(y(line[curve]))}`]));
    if (points.length === 1) points.push(points[0]);
    return drawing("polyline", { points: points.join(" "), class: `curve c${curve % 4}${curve > 3 ? " dashed" : ""}` });
  }));
  const last = lines.at(-1);
  const digits = Math.min(6, Math.max(0, 1 - Math.floor(Math.log10((high - low) / 5))));
  const said = names.map((name, curve) => element("li", { className: `c${curve % 4}${curve > 3 ? " dashed" : ""}` },
    element("b", { textContent: name.slice(0, 40), dir: "auto" }),
    ` ${last[curve] === null ? "–" : last[curve].toLocaleString(portuguese ? "pt-BR" : "en", { maximumFractionDigits: digits })}`));
  at("plot").querySelector("ul").replaceChildren(...said);
  svg.setAttribute("aria-label", `${say("Plot", "Gráfico")}: ${said.map((one) => one.textContent).join(", ")}`);
};
const view = (which) => {
  views = which;
  for (const button of at("serial").querySelectorAll("[data-view]")) button.setAttribute("aria-pressed", String(button.dataset.view === which));
  at("serial").querySelector("pre").hidden = which === "plot";
  at("plot").hidden = which !== "plot";
  follow();
};

let written = null;
let source;
const showCode = async () => {
  if (source !== undefined) return;
  source = null;
  const its = isPlain(written.name) ? await ask(file(written.at, written.name), 256 * 1024) : null;
  source = text(its ?? {});
  if (source) at("source").replaceChildren(colored(source, 1500).made);
  else at("source").textContent = say("This project does not say what its program was made from.", "Este projeto não diz do que o programa foi feito.");
};

// ---- What it is doing, a few times a second: the bench does not call.

const follow = () => {
  if (!bench) return;
  const told = bench.state();
  if (told === undefined) {
    // It broke, and nothing of it runs any more.
    clearInterval(clock);
    bench = null;
    at("bar").hidden = true;
    at("panels").hidden = true;
    document.documentElement.dataset.state = "stopped";
    tell(say("The bench stopped working here.", "A bancada parou de funcionar aqui."), () => location.reload());
    return;
  }
  const state = JSON.parse(told);
  at("run").dataset.runs = state.running ? "yes" : "no";
  const name = state.running ? say("Pause", "Pausar") : say("Run", "Rodar");
  at("run").setAttribute("aria-label", name);
  at("run").title = name;
  at("sound").hidden = !state.sounds;
  // A browser lets a page be heard only after a click, and the one that
  // started this may have been in another page.
  at("sound").dataset.waits = state.held_back ? "yes" : "no";
  const number = (value, digits) => value.toLocaleString(portuguese ? "pt-BR" : "en", { minimumFractionDigits: digits, maximumFractionDigits: digits });
  at("clock").textContent = `${number(state.seconds, 1)} s${state.running && state.pace ? ` · ${number(state.pace, 2)}×` : ""}`;
  if ((at("said").dataset.error ?? "") !== (state.error ?? "")) {
    at("said").dataset.error = state.error ?? "";
    tell((state.error ?? "").slice(0, 300));
  }
  if (open.has("inputs")) followControls();
  if (open.has("serial")) if (views === "plot") followPlot(); else followSerial();
  if (open.has("code")) showCode();
};
let clock = 0;

// ---- The bench, and the page around it that goes on scrolling.

const live = (canvas) => {
  const around = at("bench");
  const isLarge = () => document.fullscreenElement !== null;
  // The wheel is of the page, until the bench is clicked, and again once the
  // pointer leaves it. A pinch is always of the bench.
  let entered = false;
  around.addEventListener("pointerdown", (event) => { entered = event.pointerType === "mouse"; }, { capture: true });
  around.addEventListener("pointerleave", () => { entered = false; });
  around.addEventListener("wheel", (event) => {
    if (!entered && !event.ctrlKey && !isLarge()) event.stopImmediatePropagation();
  }, { capture: true, passive: true });
  // Two fingers are of the bench. One that the browser takes to scroll with
  // is not there any more.
  around.addEventListener("touchstart", (event) => {
    if (event.touches.length > 1 && event.cancelable) event.preventDefault();
  }, { capture: true, passive: false });
  around.addEventListener("touchcancel", () => bench?.let_go(), { capture: true });
  // No key is of the bench, and Tab does not stop at it: all that is on it to
  // press and to turn is in a list too.
  around.addEventListener("keydown", (event) => event.stopImmediatePropagation(), { capture: true });
  // Neither does it at the field that is not seen, where text would be written
  // on the canvas: that gives the focus to the canvas, which keeps it.
  for (const one of [canvas, ...around.querySelectorAll("input")]) one.tabIndex = -1;
  // With nobody looking at it, it stands still.
  let isSeen = true;
  const rest = () => bench?.rest(!isSeen || document.hidden);
  new IntersectionObserver((all) => { isSeen = all.at(-1).isIntersecting; rest(); }).observe(around);
  document.addEventListener("visibilitychange", rest);
};

const begin = async () => {
  at("start").hidden = true;
  document.documentElement.dataset.state = "loading";
  tell(say("Loading the bench…", "Carregando a bancada…"));
  // The bench itself comes meanwhile.
  const coming = import("../pkg/protobench.js").then(async (its) => { await its.default(); return its; });
  coming.catch(() => {});
  let its = project;
  let answer = await ask(file(its, "project.json"), 512 * 1024);
  if (answer.state === "missing") {
    const now = await about(its);
    if (now.state !== "there") return trouble(now.state);
    if (now.at.toLowerCase() === its.toLowerCase()) return trouble("invalid");
    its = now.at;
    answer = await ask(file(its, "project.json"), 512 * 1024);
  }
  if (answer.state !== "there") return trouble(answer.state);
  const told = text(answer);
  let names = null;
  try { names = JSON.parse(told); } catch {}
  if (answer.cut || !isPlain(names?.firmware)) return trouble("invalid");
  const program = await ask(file(its, names.firmware), 256 * 1024);
  if (program.state !== "there" || program.cut) return trouble(program.state === "away" || program.state === "busy" ? program.state : "invalid");

  let Bench;
  try { ({ Bench } = await coming); } catch (error) {
    console.warn(error);
    return trouble("away");
  }
  const canvas = element("canvas");
  at("bench").append(canvas);
  try {
    bench = await Bench.open(canvas, told, text(program), portuguese ? "pt" : "en");
  } catch (error) {
    canvas.remove();
    console.warn(error);
    // What a project has wrong is told in words, and a browser that cannot
    // draw, by an error of its own.
    if (typeof error === "string" && navigator.gpu === undefined && !document.createElement("canvas").getContext("webgl2")) return blind();
    return typeof error === "string" ? trouble("invalid") : blind();
  }
  written = { at: its, name: names.source };
  tell("");
  at("picture").hidden = true;
  at("bar").hidden = false;
  if (typeof names.name === "string" && names.name.trim()) document.title = `${names.name.slice(0, 120)} · Protobench`;
  theme();
  live(canvas);
  makeControls();
  at("tabs").querySelector('[data-panel="inputs"]').hidden = controls.length === 0;
  const wanted = PANELS.filter((id) => (asked.has(id) || (id === "serial" && asked.has("plot"))) && (id !== "inputs" || controls.length > 0));
  for (const id of innerWidth < NARROW ? wanted.slice(0, 1) : wanted) open.add(id);
  show();
  clock = setInterval(follow, 150);
  at("run").focus({ preventScroll: true });
  document.documentElement.dataset.state = "there";
};
const blind = () => {
  document.documentElement.dataset.state = "blind";
  tell(say("The bench could not start here. It needs a browser with WebGPU or WebGL 2.",
    "A bancada não conseguiu abrir aqui. Ela precisa de um navegador com WebGPU ou WebGL 2."));
};

// ---- The words, and what each button does.

document.documentElement.lang = portuguese ? "pt-BR" : "en";
theme();
const names = { inputs: ["Controls", "Controles"], serial: ["Serial", "Serial"], code: ["Code", "Código"] };
for (const id of PANELS) {
  at(id).querySelector("h2").textContent = of(names[id]);
  const tab = at("tabs").querySelector(`[data-panel="${id}"]`);
  tab.textContent = of(names[id]);
  tab.onclick = () => toggle(id);
}
at("start").firstElementChild.textContent = say("Run it", "Rodar");
at("bar").setAttribute("aria-label", say("The bench", "A bancada"));
at("run").onclick = () => { bench?.run(at("run").dataset.runs !== "yes"); follow(); };
for (const [id, english, inPortuguese] of [["again", "Start over", "Recomeçar"], ["sound", "Sound", "Som"], ["large", "Full screen", "Tela cheia"]]) {
  at(id).setAttribute("aria-label", say(english, inPortuguese));
  at(id).title = say(english, inPortuguese);
}
at("again").onclick = () => { bench?.restart(); follow(); };
at("sound").setAttribute("aria-pressed", "true");
at("sound").lastElementChild.textContent = say("Click to hear it", "Clique pra ouvir");
// Any click or key lets it be heard. One on the button that asks for it does
// that, and does not mute it at once.
let waited = false;
for (const kind of ["pointerdown", "keydown"]) at("sound").addEventListener(kind, () => { waited = at("sound").dataset.waits === "yes"; });
at("sound").onclick = () => {
  if (waited) { waited = false; return; }
  const loud = at("sound").getAttribute("aria-pressed") !== "true";
  at("sound").setAttribute("aria-pressed", String(loud));
  bench?.mute(!loud);
};
at("large").hidden = !document.fullscreenEnabled;
at("large").onclick = () => (document.fullscreenElement ? document.exitFullscreen() : at("all").requestFullscreen()).catch(() => {});
for (const [which, english, inPortuguese] of [["text", "Text", "Texto"], ["plot", "Plot", "Gráfico"]]) {
  const button = at("serial").querySelector(`[data-view="${which}"]`);
  button.textContent = say(english, inPortuguese);
  button.onclick = () => view(which);
}
at("plot").lastElementChild.textContent = say("Lines of numbers become curves here: 512, or 1.2, 3.4, or light:512,warm:23.5",
  "Linhas de números viram curvas aqui: 512, ou 1.2, 3.4, ou luz:512,calor:23.5");
view(views);
const typed = at("serial").querySelector("input");
typed.placeholder = say("Write to the board", "Escreva pra placa");
typed.setAttribute("aria-label", typed.placeholder);
at("serial").querySelector("form button").textContent = say("Send", "Enviar");
at("serial").querySelector("form").onsubmit = (event) => {
  event.preventDefault();
  bench?.type_line(typed.value);
  typed.value = "";
  follow();
};

if (!project) {
  at("start").hidden = true;
  at("name").hidden = true;
  at("open").hidden = true;
  trouble("unnamed");
} else {
  at("name").textContent = project;
  at("name").href = `../p/?${project}`;
  at("open").textContent = say("Open in Protobench", "Abrir no Protobench");
  at("open").href = `../?open=${project}`;
  at("start").onclick = begin;
  document.documentElement.dataset.state = "still";
  const drawn = picture(project).then((its) => {
    if (!its) return;
    at("picture").src = its;
    at("picture").hidden = bench !== null;
    at("picture").alt = say(`The bench of ${project}`, `A bancada de ${project}`);
  });
  if (asked.has("play")) await begin(); else await drawn;
}
document.documentElement.dataset.ready = "yes";
