// What the lists are written with: what a circuit is made of, and what is done
// and seen.

export const all = (...some) => ({ parts: some.flatMap((one) => one.parts), nets: some.flatMap((one) => one.nets) });
export const nothing = { parts: [], nets: [] };
export const knob = (pin, id = "P1", ends = ["GND", "5V"]) => ({
  parts: [{ id, kind: "potentiometer", turn: 0.5 }],
  nets: [[ends[0], `${id}.1`], [pin, `${id}.OUT`], [ends[1], `${id}.2`]],
});
export const light = (pin, id = "D1", color = "red") => ({
  parts: [{ id, kind: "led", color }, { id: `R${id}`, kind: "resistor", ohms: 220 }],
  nets: [[pin, `R${id}.1`], [`R${id}.2`, `${id}.+`], [`${id}.-`, "GND"]],
});
export const lights = (...pins) => all(...pins.map((pin) => light(`D${pin}`, `D${pin}`)));
/// A button to 5 V, and 10 kΩ that hold the pin low.
export const button = (pin, id = "S1", kind = "button") => ({
  parts: [{ id, kind }, { id: `R${id}`, kind: "resistor", ohms: 10e3 }],
  nets: [["5V", `${id}.1`], [pin, `${id}.2`, `R${id}.1`], [`R${id}.2`, "GND"]],
});
/// A light sensor to 5 V, and 10 kΩ to ground.
export const eye = (pin, id = "E1", ohms = 10e3) => ({
  parts: [{ id, kind: "light_sensor" }, { id: `R${id}`, kind: "resistor", ohms }],
  nets: [["5V", `${id}.1`], [pin, `${id}.2`, `R${id}.1`], [`R${id}.2`, "GND"]],
});
export const speaker = (pin, id = "B1") => ({
  parts: [{ id, kind: "passive_buzzer" }, { id: `R${id}`, kind: "resistor", ohms: 100 }],
  nets: [[pin, `R${id}.1`], [`R${id}.2`, `${id}.+`], [`${id}.-`, "GND"]],
});
export const servo = (pin, id = "M1") => ({ parts: [{ id, kind: "servo" }], nets: [["GND", `${id}.GND`], ["5V", `${id}.VCC`], [pin, `${id}.SIG`]] });

// What is done and seen.
export const wait = (time) => ({ wait: time });
export const see = (expect, within = "1 s") => ({ expect, within });
export const says = (prints, within = "2 s") => see({ serial: { prints } }, within);
export const turn = (turn, set = "P1") => ({ set, turn });
export const shines = (light, set = "E1") => ({ set, light });
export const type = (text) => ({ type: text });
/// One light after the other, each once the last one is dark.
export const inTurn = (...pins) => pins.map((pin, n) => see({ [`D${pin}`]: "lit", ...(n && { [`D${pins[n - 1]}`]: "dark" }) }, "250 ms"));

export const in_place = (en, pt) => ({ stands: { en: `with ${en}`, pt: `com ${pt}` } });

export const [SDA, SCL] = [(board) => (board === "mega" ? "D20" : "A4"), (board) => (board === "mega" ? "D21" : "A5")];
/// A part on the two wires of I²C, which are others on a Mega.
export const wired = (kind, id = "U1") => (board) => ({ parts: [{ id, kind }], nets: [["GND", `${id}.GND`], ["5V", `${id}.VCC`], [SDA(board), `${id}.SDA`], [SCL(board), `${id}.SCL`]] });

/// A strip of eight lights, behind the resistor its makers ask for.
export const strip = (pin, id = "L1") => ({ parts: [{ id, kind: "ws2812" }, { id: `R${id}`, kind: "resistor", ohms: 470 }], nets: [["5V", `${id}.VCC`], ["GND", `${id}.GND`], [pin, `R${id}.1`], [`R${id}.2`, `${id}.DIN`]] });
export const eight = (n) => in_place(`eight lights in the place of ${n}`, `oito luzes no lugar de ${n}`);
/// So many of the eight in a color, and the others dark.
export const shine = (color, within, lit = 8) => see({ L1: { colors: Array.from({ length: 8 }, (_, n) => (n < lit ? color : "off")) } }, within);

/// Lists of the examples of libraries, and what begins one of them.
export const shelf = () => {
  const lists = [];
  /// A list, and what adds to it: one program, by the folder it is in.
  const library = (id, name, address, commit, license, { end = "ino", under = "examples" } = {}) => {
    const programs = [];
    lists.push({ id, name: { en: name, pt: name }, address, commit, license, programs });
    const add = (path, circuit, sees, more = {}) => {
      const last = path.split("/").at(-1);
      programs.push({ id: path.replaceAll("/", "-"), path: `${under === "examples" && path.includes("/examples/") ? path : `${under}/${path}`}/${last}.${end}`, circuit, sees, ...more });
    };
    add.lacks = (path, en, pt) => add(path, null, null, { gap: { all: { en, pt } } });
    add.not = (path, en, pt) => add(path, null, null, { not: { all: { en, pt } } });
    return add;
  };
  return { lists, library };
};
