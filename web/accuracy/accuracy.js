// The page that tells how accurate Protobench is. Every number on it comes
// from accuracy.json, which a run left and nobody types: with no such file it
// says that nothing was published. What each measure is, in words, is in
// catalogue.json, and the runs before this one are in history.json.
// scripts/accuracy.sh makes the two files of numbers.

const REPOSITORY = "https://github.com/3dneweraai/protobench";
/// Cycles in a microsecond, on an Uno.
const CLOCK = 16;

const at = (id) => document.getElementById(id);
const make = (tag, text, name) => {
  const one = document.createElement(tag);
  if (text !== undefined) one.textContent = text;
  if (name) one.className = name;
  return one;
};
const draw = (tag, attributes, text) => {
  const one = document.createElementNS("http://www.w3.org/2000/svg", tag);
  for (const [name, value] of Object.entries(attributes)) one.setAttribute(name, value);
  if (text !== undefined) one.textContent = text;
  return one;
};

// What the browser keeps. Closed to a page, it is as if nothing was kept.
const kept = (key) => { try { return localStorage.getItem(key); } catch { return null; } };
const keep = (key, value) => { try { localStorage.setItem(key, value); } catch {} };
const spoken = navigator.languages?.[0] ?? navigator.language ?? "";
let portuguese = (kept("protobench.language") ?? spoken).toLowerCase().startsWith("pt");
const say = (english, inPortuguese) => (portuguese ? inPortuguese : english);
const of = (pair) => pair[portuguese ? 1 : 0];

const number = (value, digits = 0) =>
  new Intl.NumberFormat(portuguese ? "pt-BR" : "en", { maximumFractionDigits: digits }).format(value);
// Small ones by their first two digits, or 0.0004% would be told as 0%.
const small = (value) =>
  new Intl.NumberFormat(portuguese ? "pt-BR" : "en", { maximumSignificantDigits: 2 }).format(value);
const day = (date, how = { day: "numeric", month: "short", year: "numeric" }) => {
  const when = new Date(`${date}T12:00:00Z`);
  return Number.isNaN(when.getTime()) ? date
    : when.toLocaleDateString(portuguese ? "pt-BR" : "en", { ...how, timeZone: "UTC" });
};
const MONTH = { month: "short", year: "numeric" };
const DAY = { day: "numeric", month: "short" };

const AGAINST = {
  simavr: ["simavr", "simavr"],
  ngspice: ["ngspice", "ngspice"],
  datasheet: ["the datasheet", "a folha de dados"],
};

// How far apart, in words. A measure whose reference has no times to compare
// says so, and never that it is exact.
const far = (measure, worst, words) => {
  if (words?.untimed) return say("values and order, not times", "valores e ordem, sem os tempos");
  if (measure.unit === "percent") {
    return worst === 0 ? say("no difference", "nenhuma diferença") : say(`${small(worst)}% apart at most`, `até ${small(worst)}% de distância`);
  }
  if (measure.unit === "steps") {
    if (worst === 0) return say("the same number every time", "o mesmo número sempre");
    return say(`${number(worst)} of 1,024 apart at most`, `até ${number(worst)} de 1.024 de distância`);
  }
  if (worst === 0) return say("exact to the clock cycle", "exato até o ciclo de relógio");
  const cycles = say(worst === 1 ? "cycle" : "cycles", worst === 1 ? "ciclo" : "ciclos");
  const micros = `${small(worst / CLOCK)} µs`;
  return say(`${number(worst)} ${cycles} apart at most (${micros})`, `até ${number(worst)} ${cycles} de distância (${micros})`);
};

const sum = (cases, key) => cases.reduce((total, one) => total + one[key], 0);
const most = (cases) => cases.reduce((worst, one) => Math.max(worst, one.worst), 0);

// "98 of 100", with a mark that is not only a color.
const share = (matched, compared) => {
  const one = make("span");
  const whole = matched === compared;
  const mark = make("span", whole ? "✓" : "≠", whole ? "mark" : "mark off");
  mark.setAttribute("aria-hidden", "true");
  one.append(mark, make("b", say(`${number(matched)} of ${number(compared)}`, `${number(matched)} de ${number(compared)}`)),
    ` ${say("the same", "iguais")}`);
  return one;
};

const table = (heads, rows) => {
  const scroll = make("div", undefined, "scroll");
  const one = make("table");
  const head = one.createTHead().insertRow();
  for (const text of heads) {
    const cell = make("th", text);
    cell.scope = "col";
    head.append(cell);
  }
  const body = one.createTBody();
  for (const cells of rows) {
    const row = body.insertRow();
    for (const cell of cells) row.insertCell().append(cell);
  }
  scroll.append(one);
  return scroll;
};

const opened = new Set();
const measure = (found, words, catalogue) => {
  const one = make("details");
  one.id = found.id;
  one.open = opened.has(found.id);
  one.addEventListener("toggle", () => (one.open ? opened.add(found.id) : opened.delete(found.id)));
  const [matched, compared] = [sum(found.cases, "matched"), sum(found.cases, "compared")];
  const line = make("summary");
  const name = make("div");
  // One newer than the words of the page goes by its id.
  name.append(make("h3", words ? of(words.title) : found.id),
    make("small", say(`against ${of(AGAINST[found.against])}`, `contra ${of(AGAINST[found.against])}`)));
  const told = make("div", undefined, "found");
  told.append(share(matched, compared), make("span", far(found, most(found.cases), words), "far"));
  line.append(name, told);
  const inside = make("div", undefined, "inside");
  if (words) inside.append(make("p", of(words.about)));
  inside.append(table(
    [say("What", "O quê"), say("Compared", "Comparações"), say("The same", "Iguais"), say("Farthest", "Maior distância")],
    found.cases.map((one) => {
      const what = make("div", portuguese ? catalogue.cases?.[one.name] ?? one.name : one.name);
      // As the run wrote them, for whoever looks for the reason.
      for (const differs of one.differs ?? []) what.append(make("p", differs, "raw"));
      return [what, number(one.compared), number(one.matched), far(found, one.worst, words)];
    })));
  if (words?.known?.length) {
    const known = make("ul", undefined, "known");
    known.append(...words.known.map((limit) => make("li", of(limit))));
    inside.append(known);
  }
  one.append(line, inside);
  return one;
};

const groups = (report, catalogue) => {
  const known = new Map(report.measures.map((one) => [one.id, one]));
  const shown = [];
  for (const group of catalogue.groups ?? []) {
    const lines = [];
    for (const words of group.measures) {
      const found = known.get(words.id);
      if (!found) continue;
      known.delete(words.id);
      lines.push(measure(found, words, catalogue));
    }
    if (lines.length) shown.push([of(group.title), of(group.about), lines]);
  }
  if (known.size) shown.push([say("More", "Mais"), "", [...known.values()].map((found) => measure(found, null, catalogue))]);
  at("groups").replaceChildren(...shown.map(([title, about, lines]) => {
    const section = make("section");
    const sheet = make("div", undefined, "sheet");
    sheet.append(...lines);
    section.append(make("h2", title), make("p", about, "about"), sheet);
    return section;
  }));
};

// How many comparisons came out different, run by run. One line, so its title
// says what it is, and a table under it says all the hover does.
// Drawn as wide as there is room for, so that its letters are of one size.
const [HIGH, LEFT, RIGHT, TOP, BOTTOM] = [190, 44, 60, 14, 26];
const history = (days) => {
  const runs = days.map((run) => {
    const all = Object.values(run.measures);
    const compared = sum(all, "compared");
    return { date: run.date, commit: run.commit, compared, off: compared - sum(all, "matched") };
  });
  at("history").hidden = !runs.length;
  if (!runs.length) return;
  at("history").querySelector("h2").textContent = say("Differences, run by run", "Diferenças, medição a medição");
  at("history").querySelector(".about").textContent = say(
    "How many comparisons came out different in each run that was published. More comparisons may bring more of them to light.",
    "Quantas comparações deram diferente em cada medição publicada. Mais comparações podem revelar mais delas.");
  const box = at("history").querySelector(".chart");
  const { paddingLeft, paddingRight } = getComputedStyle(box);
  const WIDE = Math.max(240, box.clientWidth - parseFloat(paddingLeft) - parseFloat(paddingRight));
  const rows = table([say("Day", "Dia"), "Commit", say("Compared", "Comparações"), say("Different", "Diferentes")],
    [...runs].reverse().map((run) => [day(run.date), run.commit.slice(0, 7), number(run.compared), number(run.off)]));
  // A line takes two points.
  if (runs.length < 2) {
    box.replaceChildren(rows);
    return;
  }
  const top = Math.max(1, ...runs.map((run) => run.off));
  const step = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1_000, 2_000, 5_000].find((step) => top / step <= 4) ?? top;
  const roof = Math.ceil(top / step) * step;
  const x = (n) => LEFT + n * (WIDE - LEFT - RIGHT) / (runs.length - 1);
  const y = (value) => HIGH - BOTTOM - value * (HIGH - TOP - BOTTOM) / roof;
  const picture = draw("svg", { viewBox: `0 0 ${WIDE} ${HIGH}`, role: "img", tabindex: "0",
    "aria-label": say(`From ${number(runs[0].off)} to ${number(runs.at(-1).off)} differences`,
      `De ${number(runs[0].off)} a ${number(runs.at(-1).off)} diferenças`) });
  for (let value = 0; value <= roof; value += step) {
    picture.append(draw("line", { class: "grid", x1: LEFT, x2: WIDE - RIGHT, y1: y(value), y2: y(value) }),
      draw("text", { x: LEFT - 10, y: y(value) + 4, "text-anchor": "end" }, number(value)));
  }
  // The month is enough of a history that is longer than a year.
  const [from, to] = [runs[0].date, runs.at(-1).date];
  const how = from.slice(0, 4) === to.slice(0, 4) ? DAY : MONTH;
  picture.append(draw("text", { x: LEFT, y: HIGH - 6 }, day(from, how)),
    draw("text", { x: WIDE - RIGHT, y: HIGH - 6, "text-anchor": "end" }, day(to, how)));
  const hair = draw("line", { class: "hair", y1: TOP, y2: HIGH - BOTTOM, visibility: "hidden" });
  const last = runs.length - 1;
  const dot = draw("circle", { class: "dot", r: 5, cx: x(last), cy: y(runs[last].off) });
  picture.append(hair, draw("path", { class: "line", d: runs.map((run, n) => `${n ? "L" : "M"}${x(n)} ${y(run.off)}`).join("") }),
    dot, draw("text", { class: "end", x: x(last) + 12, y: y(runs[last].off) + 4 }, number(runs[last].off)));
  const tip = make("div", undefined, "tip");
  tip.hidden = true;
  let here = last;
  const point = (n) => {
    here = Math.min(last, Math.max(0, n));
    const run = runs[here];
    hair.setAttribute("x1", x(here));
    hair.setAttribute("x2", x(here));
    hair.setAttribute("visibility", "visible");
    dot.setAttribute("cx", x(here));
    dot.setAttribute("cy", y(run.off));
    tip.replaceChildren(make("b", say(`${number(run.off)} different`, `${number(run.off)} diferentes`)),
      make("span", say(`of ${number(run.compared)}`, `de ${number(run.compared)}`)),
      make("span", `${day(run.date)} · ${run.commit.slice(0, 7)}`));
    tip.hidden = false;
    // Beside the hair, on the side with room.
    const [plot, outer] = [picture.getBoundingClientRect(), box.getBoundingClientRect()];
    const middle = plot.left - outer.left + x(here) * plot.width / WIDE;
    const room = middle + 12 + tip.offsetWidth < outer.width;
    tip.style.left = `${Math.max(4, room ? middle + 12 : middle - 12 - tip.offsetWidth)}px`;
  };
  const leave = () => {
    tip.hidden = true;
    hair.setAttribute("visibility", "hidden");
    dot.setAttribute("cx", x(last));
    dot.setAttribute("cy", y(runs[last].off));
  };
  picture.addEventListener("pointermove", (event) => {
    const { left, width } = picture.getBoundingClientRect();
    point(Math.round(((event.clientX - left) * WIDE / width - LEFT) / (WIDE - LEFT - RIGHT) * last));
  });
  picture.addEventListener("pointerleave", leave);
  picture.addEventListener("focus", () => point(last));
  picture.addEventListener("blur", leave);
  picture.addEventListener("keydown", (event) => {
    const by = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    if (!by) return;
    event.preventDefault();
    point(here + by);
  });
  const all = make("details");
  all.open = box.querySelector("details")?.open ?? false;
  all.append(make("summary", say("As a table", "Em tabela")), rows);
  box.replaceChildren(picture, tip, all);
};

const ran = (report) => {
  const line = at("run");
  const commit = make("a", report.commit.slice(0, 7));
  commit.href = `${REPOSITORY}/commit/${report.commit}`;
  line.replaceChildren(say(`Measured on ${day(report.date)}, at commit `, `Medido em ${day(report.date)}, no commit `), commit);
  // Only the log of a run there: the address comes from a file.
  if (typeof report.run === "string" && report.run.startsWith(`${REPOSITORY}/actions/runs/`)) {
    const log = make("a", say("the log of the run", "o registro da medição"));
    log.href = report.run;
    line.append(" · ", log);
  }
};

const show = ({ report, catalogue, days }) => {
  document.documentElement.lang = portuguese ? "pt-BR" : "en";
  document.title = `${say("How accurate it is", "Quão exato é")} · Protobench`;
  at("languages").setAttribute("aria-label", say("Language", "Idioma"));
  for (const button of at("languages").children) {
    button.setAttribute("aria-pressed", String((button.dataset.language === "pt") === portuguese));
  }
  at("title").textContent = say("How accurate it is", "Quão exato é");
  at("about").textContent = say(
    "Protobench is compared with what everyone trusts: the datasheet of the chip, simavr for programs and ngspice for circuits. "
      + "Each line below is one comparison, made many times over by a program. Open it to see what was compared, and where it is not the same.",
    "O Protobench é comparado com o que todos usam como referência: a folha de dados do chip, o simavr para programas e o ngspice para circuitos. "
      + "Cada linha abaixo é uma comparação, repetida muitas vezes por um programa. Abra para ver o que foi comparado e onde não dá igual.");
  at("nothing").hidden = report !== null && report !== undefined;
  at("nothing").textContent = report === null
    ? say("No run has been published yet, so there is no number to show. You can make one with the command below.",
      "Nenhuma medição foi publicada ainda, então não há número para mostrar. Você pode fazer uma com o comando abaixo.")
    : say("The numbers could not be read. Try again later.", "Não foi possível ler os números. Tente de novo mais tarde.");
  if (report) {
    ran(report);
    groups(report, catalogue);
  } else {
    at("run").replaceChildren();
    at("groups").replaceChildren();
  }
  history(report ? days : []);

  const missing = catalogue.missing ?? [];
  at("missing").hidden = !missing.length;
  at("missing").querySelector("h2").textContent = say("What it does not simulate", "O que ele não simula");
  at("missing").querySelector(".about").textContent = say(
    "Of the boards, only the Arduino Uno is simulated. Of its chip, the ATmega328P, these are left out: a program that uses one of them stops with a message that says what it was.",
    "Das placas, só o Arduino Uno é simulado. Do chip dele, o ATmega328P, ficam de fora os itens abaixo: um programa que usa um deles para com uma mensagem que diz o que foi.");
  at("missing").querySelector("ul").replaceChildren(...missing.map((one) => make("li", of(one))));

  at("again").querySelector("h2").textContent = say("Check it yourself", "Confira você mesmo");
  at("again").querySelector(".about").textContent = say(
    "One command makes all of these numbers again on your computer, and compares them with the ones on this page.",
    "Um comando refaz todos esses números no seu computador e os compara com os desta página.");
  at("command").textContent = [`git clone ${REPOSITORY}`, "cd protobench", ...(report ? [`git checkout ${report.commit.slice(0, 12)}`] : []),
    "scripts/accuracy.sh"].join("\n");
  at("copy").textContent = say("Copy", "Copiar");
  at("needs").textContent = say(
    "It takes Rust, and on Debian or Ubuntu the packages libsimavr-dev, libelf-dev, make and libngspice0. "
      + "Without them, “scripts/accuracy.sh datasheet” makes the part that is compared with the datasheet.",
    "É preciso ter o Rust e, no Debian ou no Ubuntu, os pacotes libsimavr-dev, libelf-dev, make e libngspice0. "
      + "Sem eles, “scripts/accuracy.sh datasheet” faz a parte comparada com a folha de dados.");
};

// `null` is a file that is not there, and `undefined` one that makes no sense.
const read = async (name, isRight) => {
  try {
    const answer = await fetch(name, { cache: "no-cache" });
    if (answer.status === 404) return null;
    const found = answer.ok ? await answer.json() : undefined;
    return isRight(found) ? found : undefined;
  } catch {
    return undefined;
  }
};
const isCase = (one) => typeof one?.name === "string" && [one.compared, one.matched, one.worst].every(Number.isFinite);
const isReport = (one) => typeof one?.commit === "string" && typeof one.date === "string" && Array.isArray(one.measures)
  && one.measures.length > 0 && one.measures.every((measure) => typeof measure?.id === "string"
    && Object.hasOwn(AGAINST, measure.against) && Array.isArray(measure.cases) && measure.cases.every(isCase));
const isHistory = (all) => Array.isArray(all) && all.every((run) => typeof run?.commit === "string"
  && typeof run.date === "string" && Object.values(run.measures ?? {}).every((one) => Number.isFinite(one?.compared) && Number.isFinite(one.matched)));

const [report, catalogue, days] = await Promise.all([
  read("accuracy.json", isReport),
  read("catalogue.json", (one) => Array.isArray(one?.groups)),
  read("history.json", isHistory),
]);
const all = { report, catalogue: catalogue ?? {}, days: days ?? [] };
show(all);
for (const button of at("languages").children) {
  button.addEventListener("click", () => {
    portuguese = button.dataset.language === "pt";
    keep("protobench.language", button.dataset.language);
    show(all);
  });
}
let width = innerWidth;
addEventListener("resize", () => {
  if (innerWidth === width) return;
  width = innerWidth;
  history(all.report ? all.days : []);
});
at("copy").addEventListener("click", async () => {
  try {
    await navigator.clipboard.writeText(at("command").textContent);
  } catch {
    return;
  }
  at("copy").textContent = say("Copied", "Copiado");
  at("copy").classList.add("done");
  setTimeout(() => {
    at("copy").textContent = say("Copy", "Copiar");
    at("copy").classList.remove("done");
  }, 1_600);
});
document.documentElement.dataset.ready = "yes";
