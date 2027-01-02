// An Arduino sketch as the C++ it is: what the Arduino IDE does to one before
// it compiles it. A sketch calls functions that are written further down, and
// includes nothing to have pinMode().

/// The code with its comments, what is between quotes and its preprocessor
/// lines in blanks: as long as it was, line for line. What is left is what the
/// compiler takes for names. Also the preprocessor lines, by where they are.
const bare = (code) => {
  const left = code.split("");
  const lines = [];
  const blank = (from, to) => { for (let n = from; n < to; n++) if (left[n] !== "\n") left[n] = " "; };
  let at = 0;
  let starts = true;
  while (at < code.length) {
    const rest = code.slice(at, at + 2);
    let end = at + 1;
    if (rest === "//") {
      end = code.indexOf("\n", at);
      if (end < 0) end = code.length;
    } else if (rest === "/*") {
      end = code.indexOf("*/", at + 2);
      end = end < 0 ? code.length : end + 2;
    } else if (code[at] === "#" && starts) {
      // To the end of the line, and on when that says so.
      do {
        end = code.indexOf("\n", end);
        if (end < 0) end = code.length;
      } while (/\\\r?$/.test(code.slice(at, end)) && ++end < code.length);
      lines.push({ at, text: code.slice(at, end).replace(/\/\/.*$|\/\*.*?\*\//gm, "").trimEnd() });
    } else if (code[at] === "R" && rest === 'R"' && !/\w/.test(code[at - 1] ?? "")) {
      const opened = /^R"([^()\\\s]{0,16})\(/.exec(code.slice(at, at + 20));
      if (opened) {
        const close = code.indexOf(`)${opened[1]}"`, at);
        end = close < 0 ? code.length : close + opened[1].length + 2;
      }
    } else if (code[at] === '"' || (code[at] === "'" && !/[0-9a-fA-F]/.test(code[at - 1] ?? ""))) {
      while (end < code.length && code[end] !== code[at] && code[end] !== "\n") end += code[end] === "\\" ? 2 : 1;
      end = Math.min(end + 1, code.length);
    } else {
      if (code[at] === "\n") starts = true;
      else if (!/\s/.test(code[at])) starts = false;
      at = end;
      continue;
    }
    blank(at, end);
    at = end;
  }
  return { left: left.join(""), lines };
};

/// The headers a source asks for, as `<...>` or `"..."`, whatever they are for.
export const includes = (code) => bare(code).lines
  .map(({ text }) => /^#\s*include\s*[<"]([^>"]+)[>"]/.exec(text)?.[1]).filter(Boolean);

/// What follows a bracket's own, from where it opens.
const closed = (code, at, open, close) => {
  let deep = 0;
  for (; at < code.length; at++) {
    if (code[at] === open) deep++;
    else if (code[at] === close && --deep === 0) return at + 1;
  }
  return code.length;
};

/// The functions a sketch defines, in the order they are in: what declares
/// each, its name and where it starts. Only those the IDE declares ahead: not
/// a method, a template, or one with an argument that may be left out, which
/// can be declared only once.
export const functions = (code) => {
  const { left } = bare(code);
  const found = [];
  let start = 0;
  for (let at = 0; at < left.length; at++) {
    if (left[at] === ";" || left[at] === "}") { start = at + 1; continue; }
    if (left[at] === "(") { at = closed(left, at, "(", ")") - 1; continue; }
    if (left[at] !== "{") continue;
    const head = left.slice(start, at);
    const from = start + head.length - head.trimStart().length;
    at = closed(left, at, "{", "}") - 1;
    start = at + 1;
    // What the compiler is told of a function, and not what it is.
    const said = head.replace(/__attribute__\s*\(\(.*?\)\)/gs, (all) => " ".repeat(all.length));
    const parts = /^\s*([\w\s*&:<>,]*?[\s*&>])([A-Za-z_]\w*)\s*\(([^]*)\)\s*(noexcept\s*)?$/.exec(said);
    if (!parts) continue;
    const [, before, name, given] = parts;
    if (!before.trim() || /\b(template|operator|typedef|namespace|using|extern|else|new|return)\b/.test(before)) continue;
    if (given.includes("=")) continue;
    // As it is written, on one line, and with no comment in it.
    found.push({ name, from, declares: `${head.trim().replace(/\s+/g, " ")};` });
  }
  return found;
};

/// The conditions a place of the source is under, for something said earlier
/// to be under the same.
const under = (lines, at) => {
  const open = [];
  for (const { at: where, text } of lines) {
    if (where >= at) break;
    if (/^#\s*if/.test(text)) open.push([text]);
    else if (/^#\s*(else|elif)/.test(text)) open.at(-1)?.push(text);
    else if (/^#\s*endif/.test(text)) open.pop();
  }
  return open;
};

/// The sketch as a C++ source. What the compiler says of a line is said of the
/// line of the sketch.
export const source = (code, file = "sketch.ino") => {
  const all = functions(code);
  const { left, lines } = bare(code);
  const has = lines.some(({ text }) => /^#\s*include\s*[<"]Arduino\.h[>"]/.test(text));
  const top = `${has ? "" : "#include <Arduino.h>\n"}#line 1 "${file}"\n`;
  if (!all.length) return top + code;
  // Before the first of them, or before what names one earlier: a button that
  // is given the function it calls.
  let at = all[0].from;
  for (const { name } of all) {
    const named = left.search(new RegExp(`\\b${name}\\b`));
    if (named >= 0 && named < at) {
      const last = Math.max(left.lastIndexOf(";", named), left.lastIndexOf("}", named));
      const from = last + 1;
      at = Math.min(at, from + left.slice(from).search(/\S/));
    }
  }
  // At the start of a line, which nothing else is on.
  at = code.lastIndexOf("\n", at) + 1;
  const declared = all.map(({ from, declares }) => {
    const over = under(lines, from).slice(under(lines, at).length);
    return [...over.flat(), declares, ...over.map(() => "#endif")].join("\n");
  });
  // By the last line that says which it is, where there are more files.
  const before = code.slice(0, at).split("\n");
  const told = before.findLastIndex((one) => /^#line \d+/.test(one));
  const line = before.length - (told < 0 ? 0 : told + 2 - Number(before[told].slice(6).split(" ")[0]));
  return `${top}${code.slice(0, at)}${declared.join("\n")}\n#line ${line} "${file}"\n${code.slice(at)}`;
};
