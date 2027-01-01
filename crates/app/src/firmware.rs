//! Firmware from its source. On a computer plain C is compiled with its
//! avr-gcc and an Arduino sketch with its arduino-cli, or either with the one
//! in a container; a page in a browser compiles by itself. What is told of a
//! source and of what a compiler said is the same.

use std::{
    path::Path,
    sync::{Arc, Mutex, PoisonError},
};

use protobench_engine_avr::parse_hex;
use protobench_project::Board;

use crate::{
    debug::Map,
    libraries::{self, There, no_library},
    text::Language,
};

#[cfg(not(target_arch = "wasm32"))]
mod here;
mod kit;
#[cfg(target_arch = "wasm32")]
mod page;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use here::*;
pub(crate) use kit::Kit;
#[cfg(target_arch = "wasm32")]
pub(crate) use page::*;

/// What only a sketch for the Arduino IDE has.
const ARDUINO: [&str; 9] = [
    "Arduino.h",
    "void setup",
    "void loop",
    "pinMode",
    "digitalWrite",
    "digitalRead",
    "analogWrite",
    "analogRead",
    "Serial.",
];

const NOT_A_SKETCH: [&str; 2] = [
    "This was compiled as plain C, and it looks like an Arduino sketch. A \
    sketch has setup() and loop() and no main(), or includes <Arduino.h>: then it is compiled \
    as one, with pinMode(), digitalWrite(), Serial and the rest. Plain C has int main(void) \
    with its own loop, and the registers of the chip.\n",
    "Isto foi compilado como C puro, e parece um sketch do Arduino. Um sketch tem setup() e \
    loop() e não tem main(), ou inclui <Arduino.h>: aí é compilado como um, com pinMode(), \
    digitalWrite(), Serial e o resto. C puro tem int main(void) com o seu próprio laço, e os \
    registradores do chip.\n",
];

const NO_MAIN: [&str; 2] = [
    "In plain C there is no main(): the program starts at int main(void), and has \
    its own loop in it. A sketch has setup() and loop(), and no main().\n",
    "Em C puro falta main(): o programa começa em int main(void), e tem nela o seu próprio laço. \
    Um sketch tem setup() e loop(), e não tem main().\n",
];
const NO_SETUP: [&str; 2] = [
    "In the sketch there is no setup(): it runs once, at the start, and may be \
    empty, void setup() {}.\n",
    "Falta setup() no sketch: ela roda uma vez, no começo, e pode ser vazia, void setup() {}.\n",
];
const NO_LOOP: [&str; 2] = [
    "In the sketch there is no loop(): it runs over and over after setup(), and \
    may be empty, void loop() {}.\n",
    "Falta loop() no sketch: ela roda sem parar depois de setup(), e pode ser vazia, \
    void loop() {}.\n",
];

const NO_CORE: [&str; 2] = [
    "The arduino-cli of this computer has no core for this board: `{core}`.\n",
    "O arduino-cli deste computador não tem o núcleo desta placa: `{core}`.\n",
];

const ONLY_SKETCHES: [&str; 2] = [
    "For an {chip} only a sketch is compiled, and this was taken for plain C. A sketch has \
    setup() and loop() and no main(), or includes <Arduino.h>.",
    "Para um {chip} só se compila um sketch, e isto pareceu C puro. Um sketch tem setup() e \
    loop() e não tem main(), ou inclui <Arduino.h>.",
];

const NOT_COMPILED: [&str; 2] = [
    "Nothing is compiled here for an {chip}: Protobench on a computer does it. Or compile it in \
    the Arduino IDE, with Sketch > Export Compiled Binary, and put the .merged.bin it leaves on \
    the bench.",
    "Aqui não se compila para um {chip}: o Protobench num computador compila. Ou compile na IDE \
    do Arduino, em Sketch > Exportar Binário Compilado, e ponha na bancada o .merged.bin que ela \
    deixa.",
];

/// Why nothing is compiled for a board where there is only the compiler of an
/// AVR: in a page, and on a server for strangers.
pub(crate) fn avr_only(board: Board, language: Language) -> Result<(), String> {
    let chip = board.chip().called();
    match Kit::of(board) {
        Kit::Avr => Ok(()),
        Kit::Espressif => Err(language
            .pick(NOT_COMPILED[0], NOT_COMPILED[1])
            .replace("{chip}", chip)),
    }
}

/// How firmware is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Written {
    /// Plain C, with its own `main`.
    C,
    /// A sketch for the Arduino IDE, in C++: `setup` and `loop`.
    Sketch,
}

impl Written {
    /// Tells a sketch from plain C: a sketch includes `Arduino.h`, or has
    /// `setup` and `loop` and no `main`.
    pub(crate) fn of(code: &str) -> Self {
        let includes = bare(code, true).lines().any(|line| {
            let line = line.trim_start().strip_prefix('#');
            let named = line.and_then(|line| line.trim_start().strip_prefix("include"));
            named.is_some_and(|named| {
                let named = named.trim();
                named.starts_with("<Arduino.h>") || named.starts_with("\"Arduino.h\"")
            })
        });
        let code = bare(code, false);
        let is_sketch = has(&code, "setup") && has(&code, "loop") && !has(&code, "main");
        if includes || is_sketch {
            Self::Sketch
        } else {
            Self::C
        }
    }

    /// The ending of the file its source is kept in, beside the project.
    pub(crate) fn ending(self) -> &'static str {
        match self {
            Self::C => "c",
            Self::Sketch => "ino",
        }
    }

    /// The file the source is compiled from, in a folder of its own: a sketch
    /// is in a folder of its name.
    pub(super) fn file(self) -> &'static str {
        match self {
            Self::C => "main.c",
            Self::Sketch => "sketch/sketch.ino",
        }
    }
}

/// How many programs are remembered with the way back to their source.
const REMEMBERED: usize = 16;

/// A source, the program it made, and the way back from one to the other.
struct Way {
    board: Board,
    code: String,
    program: Vec<u16>,
    map: Arc<Map>,
}

/// The ways back of the last programs that were compiled, whoever asked. By
/// the source and not by the program: two sources that differ in the name of
/// a variable make the same program. And by the board, for each makes its own.
static WAYS: Mutex<Vec<Way>> = Mutex::new(Vec::new());

/// Remembers which line each instruction came from, read from what the
/// compiler left beside the program. With nothing there that can be read the
/// program runs all the same, and has no lines.
pub(super) fn remember(board: Board, code: &str, hex: &str, elf: &[u8]) {
    // The steps of a program are of an AVR.
    if Kit::of(board) != Kit::Avr {
        return;
    }
    let mine = Written::of(code).file();
    let mine = mine.rsplit_once('/').map_or(mine, |(_, name)| name);
    let (Some(map), Ok(program)) = (Map::read(elf, mine), parse_hex(hex)) else {
        return;
    };
    let mut ways = WAYS.lock().unwrap_or_else(PoisonError::into_inner);
    ways.retain(|way| way.board != board || way.code != code);
    ways.push(Way {
        board,
        code: code.to_owned(),
        program,
        map: Arc::new(map),
    });
    if ways.len() > REMEMBERED {
        ways.remove(0);
    }
}

/// The program a source last made here, and the way back from it, once it
/// was compiled.
pub(crate) fn way_back(board: Board, code: &str) -> Option<(Vec<u16>, Arc<Map>)> {
    let ways = WAYS.lock().unwrap_or_else(PoisonError::into_inner);
    let way = ways
        .iter()
        .find(|way| way.board == board && way.code == code);
    way.map(|way| (way.program.clone(), way.map.clone()))
}

/// Code with its comments taken out, and what is between quotes too unless
/// `quoted` keeps it: what is left is what the compiler takes for names.
fn bare(code: &str, quoted: bool) -> String {
    let mut left = String::with_capacity(code.len());
    let mut letters = code.chars().peekable();
    while let Some(letter) = letters.next() {
        match (letter, letters.peek()) {
            ('/', Some('/')) => {
                // To the end of the line, which stays.
                while letters.next_if(|next| *next != '\n').is_some() {}
            }
            ('/', Some('*')) => {
                letters.next();
                let mut last = ' ';
                for next in letters.by_ref() {
                    if (last, next) == ('*', '/') {
                        break;
                    }
                    last = next;
                }
                left.push(' ');
            }
            ('"' | '\'', _) => {
                left.push(letter);
                while let Some(next) = letters.next() {
                    if next == '\\' {
                        // What is escaped ends nothing.
                        let escaped = letters.next();
                        if quoted {
                            left.push(next);
                            left.extend(escaped);
                        }
                        continue;
                    }
                    if next == letter || next == '\n' {
                        left.push(next);
                        break;
                    }
                    if quoted {
                        left.push(next);
                    }
                }
            }
            _ => left.push(letter),
        }
    }
    left
}

/// Whether bare code has a function of this name: the whole name, with its
/// arguments after it, and not as a part of something else.
fn has(code: &str, name: &str) -> bool {
    let is_of_a_name = |letter: char| letter.is_alphanumeric() || letter == '_';
    code.match_indices(name).any(|(at, _)| {
        let before = code[..at].chars().next_back();
        let after = code[at + name.len()..].trim_start();
        !before.is_some_and(|letter| is_of_a_name(letter) || letter == '.')
            && after.starts_with('(')
    })
}

/// What to say before the errors of code that did not compile. `there` tells
/// the libraries there are, when one is missing.
pub(super) fn hint(
    kit: Kit,
    written: Written,
    code: &str,
    said: &str,
    language: Language,
    there: impl FnOnce() -> Vec<There>,
) -> String {
    let hint = match written {
        Written::C if ARDUINO.iter().any(|word| code.contains(word)) => NOT_A_SKETCH,
        Written::C if said.contains("undefined reference to `main'") => NO_MAIN,
        Written::Sketch if said.contains("undefined reference to `setup'") => NO_SETUP,
        Written::Sketch if said.contains("undefined reference to `loop'") => NO_LOOP,
        Written::Sketch if said.contains("not installed") => NO_CORE,
        Written::Sketch => {
            let missing = libraries::missing(said);
            return missing.map_or_else(String::new, |header| {
                no_library(header, &there(), kit, language)
            });
        }
        Written::C => ["", ""],
    };
    let hint = language.pick(hint[0], hint[1]);
    hint.replace("{core}", kit.get_core())
}

/// What to say of code that did not compile, from what the tools said: its
/// cause first, where it is known. `there` tells the libraries there are, when
/// one is missing.
pub(super) fn refused(
    board: Board,
    written: Written,
    code: &str,
    said: &str,
    folder: &Path,
    language: Language,
    there: impl FnOnce() -> Vec<There>,
) -> String {
    let too_large = too_large(board, said, language);
    let plain = plain(said, folder);
    match too_large {
        // There is nothing in the code to point at.
        Some(told) if plain.is_empty() || written == Written::C => told,
        told => format!(
            "{}{}{}\n{}",
            hint(Kit::of(board), written, code, &plain, language, there),
            told.unwrap_or_default(),
            language.pick("the firmware does not compile:", "o programa não compila:"),
            brief(&plain)
        ),
    }
}

/// What a program takes of the chip and what the chip has, when it does not
/// fit: arduino-cli and the linker of avr-gcc each tell it in their own way.
fn too_large(board: Board, said: &str, language: Language) -> Option<String> {
    let is_full = [
        "exceeds available space in board",
        "is not within region `data'",
        "will not fit in region `",
    ];
    if !is_full.iter().any(|full| said.contains(full)) {
        return None;
    }
    let taken = |sketch: &str, c: &str| {
        said.lines().find_map(|line| {
            let line = line.trim_start();
            let rest = line.strip_prefix(sketch).or_else(|| line.strip_prefix(c))?;
            let mut words = rest.split_whitespace();
            let number: usize = words.next()?.parse().ok()?;
            let unit = if words.next()? == "KB" { 1024 } else { 1 };
            Some(number * unit)
        })
    };
    let (most, held) = (board.flash(), board.package().program.ram);
    let [name, nome] = board.called();
    let flash = taken("Sketch uses ", "text:").filter(|bytes| *bytes > most);
    let ram = taken("Global variables use ", "data:").filter(|bytes| *bytes > held);
    let flash = flash.map(|bytes| match language {
        Language::English => format!(
            "The program does not fit: it takes {bytes} bytes of flash, and the {name} has {most}. What \
             takes the most is a large library, its fonts and pictures, float in print() and \
             String. A smaller font, or U8g2 in place of Adafruit_SSD1306 with Adafruit_GFX, \
             saves several thousand.\n"
        ),
        Language::Portuguese => format!(
            "O programa não cabe: ele ocupa {bytes} bytes de flash, e o {nome} tem {most}. O que mais \
             ocupa é uma biblioteca grande, suas fontes e imagens, float em print() e String. \
             Uma fonte menor, ou U8g2 no lugar de Adafruit_SSD1306 com Adafruit_GFX, poupa \
             alguns milhares.\n"
        ),
    });
    let ram = ram.map(|bytes| match language {
        Language::English => format!(
            "The program does not fit: its variables take {bytes} bytes of RAM, and the {name} \
             has {held}, for the stack too. What does not change can stay in flash: texts as \
             F(\"text\"), tables with PROGMEM.\n"
        ),
        Language::Portuguese => format!(
            "O programa não cabe: suas variáveis ocupam {bytes} bytes de RAM, e o {nome} \
             tem {held}, também para a pilha. O que não muda pode ficar na flash: textos como \
             F(\"texto\"), tabelas com PROGMEM.\n"
        ),
    });
    let told: String = flash.into_iter().chain(ram).collect();
    Some(told).filter(|told| !told.is_empty())
}

/// What a compiler said, with the file as who wrote it knows it: not the
/// folder it was compiled in, not where the compiler is, and not what the
/// tools add of themselves.
pub(super) fn plain(said: &str, folder: &Path) -> String {
    /// What only tells that it failed, or how large it is.
    const NOISE: [&str; 9] = [
        "Error during build: exit status",
        "Error during build: data section exceeds",
        "Error during build: text section exceeds",
        "Sketch uses ",
        "Global variables use ",
        "Not enough memory; see ",
        "Sketch too big; see ",
        "collect2: error: ld returned ",
        // The largest libraries come compiled, which is nothing to warn of.
        "Using precompiled library in ",
    ];
    let sketch = Path::new(Written::Sketch.file()).parent();
    let sketch = sketch.unwrap_or_else(|| Path::new(""));
    let here = folder.join(sketch).display().to_string() + std::path::MAIN_SEPARATOR_STR;
    let there = format!("/work/{}/", sketch.display());
    let said = said.replace(&here, "").replace(&there, "");
    let mut lines: Vec<String> = Vec::new();
    // How much is used, and of what, comes in tables, by how they start.
    let mut table = "";
    for line in said.lines() {
        let starts = |all: &[&'static str]| all.iter().copied().find(|text| line.starts_with(text));
        if let Some(header) = starts(&["Memory region ", "Used platform", "Used library"]) {
            table = header;
            continue;
        }
        table = match table {
            "Memory region " if line.trim_end().ends_with('%') => continue,
            "Used platform" | "Used library"
                if !line.is_empty() && !line.starts_with("Error during build") =>
            {
                continue;
            }
            _ => "",
        };
        if starts(&NOISE).is_some() || line.ends_with(" has been declared precompiled:") {
            continue;
        }
        lines.extend(named(line));
    }
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

/// A line of a compiler with the files in it by their names alone. None for
/// one that only tells of files the person did not write.
fn named(line: &str) -> Option<String> {
    const FROM: &str = "In file included from ";
    let trimmed = line.trim_start();
    // By which files another was reached: only the ones of the person count.
    let from = line.strip_prefix(FROM).or_else(|| {
        let is_more = trimmed.starts_with("from ") && trimmed.len() < line.len();
        is_more.then(|| &trimmed["from ".len()..])
    });
    if let Some(from) = from {
        return bare_file(from).is_none().then(|| format!("{FROM}{from}"));
    }
    let Some((file, rest)) = bare_file(line) else {
        return Some(line.to_owned());
    };
    match file.strip_suffix(".exe").unwrap_or(file) {
        // The linker names itself first.
        "ld" | "avr-ld" => named(rest.trim_start()),
        _ if file
            .rsplit_once('.')
            .is_some_and(|(_, ending)| ending == "o")
            && rest.to_ascii_lowercase().contains("in function `") =>
        {
            None
        }
        // arduino-cli compiles a sketch from a copy of it.
        "sketch.ino.cpp" => Some(format!("sketch.ino:{rest}")),
        _ => Some(format!("{file}:{rest}")),
    }
}

/// The name of the file a line starts with the whole path of, and what comes
/// after its colon.
fn bare_file(line: &str) -> Option<(&str, &str)> {
    let has_drive =
        matches!(line.as_bytes(), [drive, b':', b'/' | b'\\', ..] if drive.is_ascii_alphabetic());
    if !has_drive && !line.starts_with('/') {
        return None;
    }
    let start = if has_drive { 2 } else { 0 };
    let (path, rest) = line[start..].split_once(':')?;
    Some((path.rsplit(['/', '\\']).next()?, rest))
}

/// The start of what a compiler said: the first errors are the ones to fix.
pub(super) fn brief(said: &str) -> String {
    const MOST: usize = 3_000;
    match said.char_indices().nth(MOST) {
        Some((end, _)) => format!("{}\n…", &said[..end]),
        None => said.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGLISH: Language = Language::English;

    #[test]
    fn a_sketch_is_told_from_plain_c() {
        let sketch =
            "void setup() { pinMode(13, OUTPUT); }\nvoid loop() { digitalWrite(13, HIGH); }";
        assert_eq!(Written::of(sketch), Written::Sketch);
        let plain = "#include <avr/io.h>\nint main(void) { DDRB = 1 << PB5; for (;;) {} }";
        assert_eq!(Written::of(plain), Written::C);
        // C with functions of those names, and its own main, is C still.
        let both = "void setup(void) {}\nvoid loop(void) {}\nint main(void) { setup(); for (;;) \
                    loop(); }";
        assert_eq!(Written::of(both), Written::C);
        // A main that is only spoken of is none, and nor is one in a name.
        let spoken = "// no main() here\nconst char *said = \"main()\";\nvoid setup () {}\n/* int \
                      main(void) */\nvoid loop\n() { domain(); lcd.main(); }\n";
        assert_eq!(Written::of(spoken), Written::Sketch);
        // A setup that is only spoken of is none either.
        let unset = "// void setup() {} void loop() {}\nint x;\n";
        assert_eq!(Written::of(unset), Written::C);
        let half = "void setup() { pinMode(13, OUTPUT); }\n";
        assert_eq!(Written::of(half), Written::C);
        // Whoever includes Arduino.h writes for the Arduino core.
        for include in [
            "#include <Arduino.h>",
            "  #  include \"Arduino.h\" // the core",
        ] {
            let code = format!("{include}\nint main(void) {{ init(); for (;;) {{}} }}\n");
            assert_eq!(Written::of(&code), Written::Sketch, "{include}");
        }
        let quoted = "// #include <Arduino.h>\nconst char *s = \"\\\"#include <Arduino.h>\";\nint \
                      main(void) {}\n";
        assert_eq!(Written::of(quoted), Written::C);
        assert_eq!(Written::of(""), Written::C);
        assert_eq!(
            (Written::C.ending(), Written::Sketch.ending()),
            ("c", "ino")
        );
    }

    #[test]
    fn what_a_compiler_said_names_the_file_and_not_its_folder() {
        let folder = std::env::temp_dir().join("protobench-1-2");
        let here = folder.join("sketch").join("sketch.ino");
        let said = format!(
            "{}:3:3: error: expected ';'\n/work/sketch/sketch.ino: In function 'void \
             setup()':\nError during build: exit status 1",
            here.display()
        );
        assert_eq!(
            plain(&said, &folder),
            "sketch.ino:3:3: error: expected ';'\nsketch.ino: In function 'void setup()':"
        );
        assert_eq!(plain("main.c:1:5: error", &folder), "main.c:1:5: error");
        // Nor where the compiler and its own files are.
        let core = "/opt/arduino/data/packages/arduino/hardware/avr/1.8.8/cores/arduino";
        let said = format!(
            "/work/sketch/sketch.ino:2:31: warning: invalid conversion\n void setup() {{ \
             Serial.begin(\"a\"); }}\nIn file included from {core}/Arduino.h:233:0,\n                 \
             from /work/build/sketch/sketch.ino.cpp:1:\n{core}/HardwareSerial.h:121:10: note:   \
             initializing argument 1\nIn file included from /work/sketch/sketch.ino:1:0:\n\
             /tmp/ccUl.ltrans0.ltrans.o: In function `setup':\n/work/sketch/sketch.ino:2: \
             undefined reference to `helper()'\ncollect2: error: ld returned 1 exit status\nUsed \
             library Version Path\nServo        1.3.0   /opt/arduino/user/libraries/Servo\n\nUsed \
             platform Version Path\narduino:avr   1.8.8   /opt/arduino/hardware/avr/1.8.8\n"
        );
        assert_eq!(
            plain(&said, &folder),
            "sketch.ino:2:31: warning: invalid conversion\n void setup() { Serial.begin(\"a\"); }\n\
             HardwareSerial.h:121:10: note:   initializing argument 1\nIn file included from \
             sketch.ino:1:0:\nsketch.ino:2: undefined reference to `helper()'"
        );
        let ld = "/usr/lib/gcc/avr/14.2.0/../../../avr/bin/ld: ";
        let said = format!(
            "{ld}/tmp/cc9i.o: in function `main':\nmain.c:(.text.startup+0x0): undefined reference \
             to `h'\nC:\\avr\\bin\\ld.exe: C:/avr/lib/crt.o:(.init9+0x0): undefined reference to \
             `main'\nMemory region         Used Size  Region Size  %age Used\n            text:         \
             174 B        32 KB      0.53%\n"
        );
        assert_eq!(
            plain(&said, &folder),
            "main.c:(.text.startup+0x0): undefined reference to `h'\ncrt.o:(.init9+0x0): undefined \
             reference to `main'"
        );
        let said = "Library U8g2 has been declared precompiled:\nUsing precompiled library in \
                    /opt/arduino/user/libraries/U8g2/src/atmega328p";
        assert_eq!(plain(said, &folder), "");
    }

    #[test]
    fn a_program_that_does_not_fit_is_told_in_numbers() {
        let sketch = "Not enough memory; see https://support.arduino.cc/ for tips.\nError during \
                      build: data section exceeds available space in board\nSketch uses 1582 bytes \
                      (4%) of program storage space. Maximum is 32256 bytes.\nGlobal variables use \
                      3188 bytes (155%) of dynamic memory, leaving -1140 bytes.\n";
        let told = refused(
            Board::default(),
            Written::Sketch,
            "",
            sketch,
            Path::new("/work"),
            ENGLISH,
            Vec::new,
        );
        assert!(
            told.contains("take 3188 bytes of RAM, and the Arduino Uno has 2048"),
            "{told}"
        );
        assert!(
            !told.contains("flash, and") && !told.contains("http"),
            "{told}"
        );
        let c = "/usr/bin/ld: main.elf section `.text' will not fit in region `text'\nMemory region  \
                 Used Size  Region Size  %age Used\n   text:          40 KB        32 KB    \
                 125.00%\n   data:         0 B         2 KB      0.00%\n";
        let told = refused(
            Board::default(),
            Written::C,
            "",
            c,
            Path::new("/work"),
            ENGLISH,
            Vec::new,
        );
        assert!(
            told.contains("takes 40960 bytes of flash, and the Arduino Uno has 32256"),
            "{told}"
        );
        assert!(!told.contains("RAM") && !told.contains('%'), "{told}");
        let uno = Board::default();
        assert_eq!(
            too_large(uno, "main.c:1:5: error: expected ';'", ENGLISH),
            None
        );
        // What an Uno has room for may be too much for another.
        let nano = Board::named("nano").unwrap();
        let said = "text section exceeds available space in board\nSketch uses 31000 bytes";
        assert_eq!(too_large(uno, said, ENGLISH), None);
        let told = too_large(nano, said, ENGLISH).unwrap();
        assert!(told.contains("the Arduino Nano has 30720"), "{told}");
        let told = refused(
            Board::default(),
            Written::C,
            "",
            c,
            Path::new("/work"),
            Language::Portuguese,
            Vec::new,
        );
        assert!(told.contains("ocupa 40960 bytes de flash"), "{told}");
    }

    #[test]
    fn code_that_does_not_compile_is_told_what_it_was_taken_for() {
        let sketch = "void setup() { pinMode(13, OUTPUT); }\n";
        let hint = |written, code, said| {
            hint(Kit::Avr, written, code, said, ENGLISH, || {
                libraries::in_the_container(Kit::Avr)
            })
        };
        assert!(hint(Written::C, sketch, "").contains("compiled as plain C"));
        assert_eq!(hint(Written::C, "int main(void) { return x; }", ""), "");
        let missing = "sketch.ino:1:10: fatal error: PubSubClient.h: No such file or directory";
        let told = hint(Written::Sketch, sketch, missing);
        assert!(
            told.contains("no library with PubSubClient.h") && told.contains("LiquidCrystal_I2C.h"),
            "{told}"
        );
        let no_core =
            "Error during build: Platform 'arduino:avr' not found: platform not installed";
        assert!(hint(Written::Sketch, sketch, no_core).contains("core install arduino:avr"));
        assert_eq!(hint(Written::Sketch, sketch, "expected ';'"), "");
    }
}
