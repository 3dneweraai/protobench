// Compiles a program for the board of the project here, with no server: avr-gcc, its assembler
// and its linker are WebAssembly, and each step is one of them made anew, with
// the files it needs in memory. tools/avr-web makes them, from the versions of
// the container a desktop compiles in: a program in C is the same to the last
// byte. It runs in a worker of the page (worker.js), and in Node for its test.

import { includes, source } from "./sketch.js";

/// A compiler that cannot be reached, which is not what is wrong with the code.
export class Unreachable extends Error {}

/// What avr-gcc is told of each chip, by its name there: the family it is
/// compiled and linked as, how many 64 KB its flash has, and where its memory
/// begins for the linker.
const CHIPS = {
  atmega328p: { family: "avr5", flash: 1, data: "0x800100", defined: ["-D__AVR_ATmega328P__", "-D__AVR_RODATA_IN_RAM__=1"] },
  atmega2560: { family: "avr6", flash: 4, data: "0x800200", defined: ["-D__AVR_ATmega2560__"] },
};
/// The one whose files are in the packs that name none.
const FIRST = "atmega328p";
const forChip = (chip) => {
  const { family, flash, defined } = CHIPS[chip];
  return ["-imultilib", family, ...defined, `-D__AVR_DEVICE_NAME__=${chip}`, `-mn-flash=${flash}`, "-mno-skip-bug",
    "-quiet", "-mdouble=32", "-mlong-double=64", `-mmcu=${family}`];
};
const HEADERS = ["-nostdinc", "-isystem", "/gcc/include", "-isystem", "/avr/include"];
const ASSEMBLE = ["--gdwarf-5", "-mgcc-isr", "-mno-skip-bug"];
/// As `avr-gcc -Os -g -std=gnu11 -Wall` does.
const C = ["-D", "F_CPU=16000000UL", "-g", "-Os", "-Wall", "-std=gnu11"];
/// As the Arduino IDE compiles for a board, but for the optimization at link
/// time, which is a program that starts others.
const ARDUINO = ["-D", "F_CPU=16000000L", "-D", "ARDUINO=10607", "-D", "ARDUINO_ARCH_AVR",
  "-g", "-Os", "-ffunction-sections", "-fdata-sections", "-I/core"];
const CPP = [...ARDUINO, "-std=gnu++11", "-fpermissive", "-fno-exceptions", "-fno-threadsafe-statics",
  "-fno-rtti", "-fno-enforce-eh-specs"];

/// The chip of each variant of the core, and where its pins are told. One that
/// is the Uno's but for something says only that, in `pins`.
const VARIANTS = {
  standard: { chip: FIRST, folder: "/variant" },
  // The chip in the flat package of a Nano has two more analog pins.
  eightanaloginputs: {
    chip: FIRST,
    folder: "/variants/eightanaloginputs",
    pins: '#include "/variant/pins_arduino.h"\n#undef NUM_ANALOG_INPUTS\n#define NUM_ANALOG_INPUTS 8\n',
  },
  mega: { chip: "atmega2560", folder: "/variants/mega" },
};

const text = new TextDecoder();

const unpacked = (body, how = "gzip") => new Response(body).body.pipeThrough(new DecompressionStream(how));

/// The files of a tar, by their names.
const untar = (bytes) => {
  const files = new Map();
  const word = (from, length) => text.decode(bytes.subarray(from, from + length)).replace(/\0.*$/s, "");
  for (let at = 0; at + 512 <= bytes.length && bytes[at];) {
    const size = parseInt(word(at + 124, 12), 8);
    const folder = word(at + 345, 155);
    files.set(`/${folder ? `${folder}/` : ""}${word(at, 100)}`, bytes.subarray(at + 512, at + 512 + size));
    at += 512 + Math.ceil(size / 512) * 512;
  }
  return files;
};

/// The files of a zip, by their names.
const unzip = async (bytes) => {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let end = bytes.length - 22;
  while (end >= 0 && view.getUint32(end, true) !== 0x06054b50) end--;
  if (end < 0) throw new Error("not a zip");
  const files = new Map();
  let at = view.getUint32(end + 16, true);
  for (let left = view.getUint16(end + 10, true); left > 0; left--) {
    const [how, size] = [view.getUint16(at + 10, true), view.getUint32(at + 20, true)];
    const [name, extra, comment] = [28, 30, 32].map((n) => view.getUint16(at + n, true));
    const local = view.getUint32(at + 42, true);
    const from = local + 30 + view.getUint16(local + 26, true) + view.getUint16(local + 28, true);
    const body = bytes.subarray(from, from + size);
    const named = text.decode(bytes.subarray(at + 46, at + 46 + name));
    if (!named.endsWith("/")) {
      files.set(named, how ? new Uint8Array(await new Response(unpacked(body, "deflate-raw")).arrayBuffer()) : body);
    }
    at += 46 + name + extra + comment;
  }
  return files;
};

/// Makes the compiler. `get(address)` answers a file as a `Response`, by its
/// name beside the others or by its whole address; `script(name)` is the
/// module of a tool. `tell(got, all)` hears of the bytes that come.
export const compiler = ({ get, script, tell = () => {} }) => {
  const kept = new Map();
  /// What is asked for once and kept, unless it did not come.
  const once = (name, make) => {
    if (!kept.has(name)) {
      kept.set(name, make().catch((error) => { kept.delete(name); throw error; }));
    }
    return kept.get(name);
  };
  const fetched = async (address) => {
    let response;
    try {
      response = await get(address);
    } catch (error) {
      throw new Unreachable(`${address}: ${error.message}`);
    }
    if (!response.ok) throw new Unreachable(`${address}: ${response.status}`);
    return response;
  };
  const index = () => once("files.json", async () => (await fetched("files.json")).json());
  /// How much is coming, of how much, for who waits for it.
  const coming = { got: 0, all: 0 };
  const counted = (response, size) => {
    coming.all += size;
    return response.body.pipeThrough(new TransformStream({
      transform(chunk, out) {
        coming.got += chunk.length;
        tell(coming.got, coming.all);
        out.enqueue(chunk);
      },
    }));
  };
  const came = async (stream, what) => {
    try {
      return await stream;
    } catch (error) {
      // It stopped on the way, or what came is not what it should be.
      throw Object.assign(new Unreachable(`${what}: ${error.message}`), { isBroken: true });
    }
  };

  const pack = ({ file, size }) => once(file, async () => {
    const body = unpacked(counted(await fetched(file), size));
    return untar(new Uint8Array(await came(new Response(body).arrayBuffer(), file)));
  });
  const tool = (name) => once(name, async () => {
    const { size } = (await index()).tools[name];
    const [{ default: make }, response] = await Promise.all([
      script(`${name}.js`).catch((error) => { throw new Unreachable(`${name}.js: ${error.message}`); }),
      fetched(`${name}.wasm.gz`),
    ]);
    const body = unpacked(counted(response, size));
    const compiled = WebAssembly.compileStreaming(new Response(body, { headers: { "content-type": "application/wasm" } }));
    return { make, module: await came(compiled, name) };
  });

  /// Runs a tool on these files, and answers what it left and what it said.
  const run = async (name, given, files, wanted) => {
    const { make, module } = await tool(name);
    const said = [];
    const made = await make({
      print: (line) => said.push(line),
      printErr: (line) => said.push(line),
      instantiateWasm: (imports, done) => {
        WebAssembly.instantiate(module, imports).then((instance) => done(instance, module));
        return {};
      },
    });
    made.FS.mkdirTree("/work");
    for (const [path, body] of files) {
      made.FS.mkdirTree(path.slice(0, path.lastIndexOf("/")) || "/");
      made.FS.writeFile(path, body);
    }
    made.FS.chdir("/work");
    let ended;
    try {
      ended = made.callMain(given);
    } catch (error) {
      // The compiler itself broke, or took all the memory there is.
      ended = 1;
      said.push(`${name}: ${error.message ?? error}`);
    }
    const left = made.FS.analyzePath(wanted).exists ? made.FS.readFile(wanted) : null;
    return { ok: ended === 0 && left !== null, said: said.join("\n").trim(), left };
  };

  /// One source to one object.
  const object = async (chip, name, given, file, files) => {
    const compiled = await run(name, [...forChip(chip), ...given, file, "-o", "out.s"], files, "/work/out.s");
    if (!compiled.ok) return compiled;
    const assembled = await run("as", [...ASSEMBLE, `-mmcu=${CHIPS[chip].family}`, "-o", "out.o", "out.s"], [["/work/out.s", compiled.left]], "/work/out.o");
    return { ...assembled, said: [compiled.said, assembled.said].filter(Boolean).join("\n") };
  };

  /// What is compiled for a chip, by the packs it is in.
  const packsOf = async (chip) => {
    const { packs, libraries, chips } = await index();
    if (chip === FIRST) return { packs, libraries: Object.fromEntries(libraries.map(({ id, pack: its }) => [id, its])) };
    // A compiler of before there was a second chip knows only the first.
    return chips?.[chip];
  };
  const link = async (chip, given, files, libraries) => {
    const { family, data } = CHIPS[chip];
    const c = await pack((await packsOf(chip)).packs.c);
    return run("ld", [`-m${family}`, "-T", `/lib/${family}.ld`, "-Tdata", data, "-o", "out.elf", `/lib/crt${chip}.o`, "-L/lib",
      "--print-memory-usage", ...given, "--start-group", ...libraries, "-lgcc", "-lm", "-lc", `-l${chip}`, "--end-group"],
    [...files, ...linked(c)], "/work/out.elf");
  };
  const linked = (files) => [...files].filter(([path]) => path.startsWith("/lib/"));
  const headers = (files) => [...files].filter(([path]) => !path.startsWith("/lib/"));

  /// The files of a program but its first, where it is compiled, and each that
  /// is compiled by itself: what it is given is by its ending.
  const besides = async (chip, others, given, files) => {
    const objects = [];
    const said = [];
    for (const [n, [name]] of others.entries()) {
      const how = given[name.split(".").at(-1)];
      if (!how) continue;
      const made = await object(chip, how[0], how.slice(1), name, files);
      if (!made.ok) return made;
      if (made.said) said.push(made.said);
      objects.push([`/work/besides-${n}.o`, made.left]);
    }
    return { ok: true, objects, said };
  };
  const inWork = (others) => others.map(([name, body]) => [`/work/${name}`, body]);
  const names = (objects) => objects.map(([path]) => path.slice("/work/".length));

  const plain = async (code, { chip }, others) => {
    const { packs } = await index();
    // What each step needs comes while the first one runs.
    const [c] = await Promise.all([pack(packs.c), pack((await packsOf(chip)).packs.c), tool("cc1"), tool("as"), tool("ld")]);
    const made = await object(chip, "cc1", [...C, ...HEADERS], "main.c", [...headers(c), ...inWork(others), ["/work/main.c", code]]);
    if (!made.ok) return made;
    const more = await besides(chip, others, { c: ["cc1", ...C, ...HEADERS] }, [...headers(c), ...inWork(others)]);
    if (!more.ok) return more;
    const objects = [["/work/main.o", made.left], ...more.objects];
    const done = await link(chip, names(objects), objects, []);
    return { ...done, warned: [made.said, ...more.said].filter(Boolean).join("\n") };
  };

  /// A library that is not ours to give: it comes from where the Arduino IDE
  /// gets it, and is compiled here.
  const elsewhere = ({ id, name, from }) => once(id, async () => {
    let bytes;
    try {
      const response = await fetched(from.url);
      bytes = new Uint8Array(await came(response.arrayBuffer(), from.url));
    } catch (error) {
      if (error instanceof Unreachable) error.library = name;
      throw error;
    }
    const sum = [...new Uint8Array(await crypto.subtle.digest("SHA-256", bytes))].map((n) => n.toString(16).padStart(2, "0")).join("");
    if (sum !== from.sha256) throw Object.assign(new Unreachable(`${from.url} is not what it was`), { library: name });
    const all = [...await unzip(bytes)].map(([path, body]) => [path.slice(path.indexOf("/") + 1), body]);
    const inside = all.some(([path]) => path.startsWith("src/")) ? "src/" : "";
    const own = all.filter(([path]) => path.startsWith(inside) && !/(^|\/)(examples|extras)\//.test(path))
      .map(([path, body]) => [`/libraries/${id}/${path.slice(inside.length)}`, body]);
    return new Map(own.filter(([path]) => /\.(h|hpp|c|cpp|S)$/.test(path)));
  });

  const sketch = async (first, define, { chip, folder, pins }, others) => {
    // The other tabs of a sketch go on where the first one ends.
    const code = [first, ...others.filter(([name]) => name.endsWith(".ino")).map(([, body]) => body)].join("\n");
    const board = ["-D", define, `-I${folder}`];
    const { packs, libraries } = await index();
    const own = await packsOf(chip);
    const asked = [code, ...others.map(([, body]) => body)].flatMap(includes);
    const used = new Map();
    const use = (library) => {
      if (used.has(library.id)) return;
      used.set(library.id, library);
      for (const id of library.needs) use(libraries.find((one) => one.id === id));
    };
    for (const header of asked) {
      const library = libraries.find(({ headers: its }) => its.includes(header));
      if (library) use(library);
    }
    const mine = [...used.values()];
    const archives = mine.filter(({ archive }) => archive);
    const [c, core, whole, held, ...theirs] = await Promise.all([pack(packs.c), pack(packs.arduino), pack(own.packs.arduino),
      Promise.all(archives.map(({ id }) => pack(own.libraries[id]))),
      ...mine.map((library) => (library.from ? elsewhere(library) : pack(library.pack))),
      pack(own.packs.c), tool("cc1plus"), tool("as"), tool("ld")]);
    const files = [...new Set([c, core, whole, ...theirs.slice(0, mine.length)])].flatMap(headers);
    files.push(...inWork(others));
    if (pins) files.push([`${folder}/pins_arduino.h`, pins]);
    const where = [...mine.map(({ id }) => `-I/libraries/${id}`), ...HEADERS];
    const made = await object(chip, "cc1plus", [...CPP, ...board, "-Wall", ...where], "sketch.ino.cpp",
      [...files, ["/work/sketch.ino.cpp", source(code)]]);
    if (!made.ok) return made;
    const more = await besides(chip, others, {
      cpp: ["cc1plus", ...CPP, ...board, "-Wall", ...where],
      c: ["cc1", ...ARDUINO, ...board, "-std=gnu11", "-Wall", ...where],
    }, files);
    if (!more.ok) return more;
    const objects = [["/work/sketch.o", made.left], ...more.objects];
    // What is compiled here is so once, however often the sketch changes.
    for (const { id } of mine.filter(({ from }) => from)) {
      const compiled = await once(`${id}-${define}.o`, async () => {
        const sources = files.filter(([path]) => path.startsWith(`/libraries/${id}/`) && /\.cpp$/.test(path));
        const done = [];
        for (const [path] of sources) done.push([path, await object(chip, "cc1plus", [...CPP, ...board, "-w", ...where], path, files)]);
        return done;
      });
      for (const [n, [, one]] of compiled.entries()) {
        if (!one.ok) return one;
        objects.push([`/work/${id}-${n}.o`, one.left]);
      }
    }
    const done = await link(chip, ["--gc-sections", ...names(objects)],
      [...objects, ...[whole, ...held].flatMap(linked)], [...archives.map(({ id }) => `-l${id}`), "-lcore"]);
    return { ...done, warned: [made.said, ...more.said].filter(Boolean).join("\n") };
  };

  return {
    /// Compiles plain C for the chip of that variant of the core, or an Arduino
    /// sketch for the board the core calls so. Answers the program with all
    /// that is known of it, an ELF, and what was said, or what is wrong.
    /// `others` are the files it has besides, each its name and its text.
    async compile(code, isSketch, define = "ARDUINO_AVR_UNO", variant = "standard", others = []) {
      Object.assign(coming, { got: 0, all: 0 });
      const on = VARIANTS[variant];
      if (!on || !(await packsOf(on.chip))) return { elf: null, said: `there is no variant ${variant} here` };
      const { ok, left, said, warned } = await (isSketch ? sketch(code, define, on, others) : plain(code, on, others));
      // How much of the chip it takes is told only of what does not fit.
      return ok ? { elf: left, said: warned } : { elf: null, said };
    },
  };
};
