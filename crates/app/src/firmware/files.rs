//! A program of more than one file, as the tabs of the Arduino IDE, in the one
//! text a program is everywhere here: each other file comes after a line that
//! names it, `//// file: pitches.h`. Whoever does not know that line has a
//! comment there.

use std::fmt::Write as _;

use super::Written;

const MARK: &str = "//// file:";

/// The endings a file may have: what the Arduino IDE compiles of a sketch.
const ENDINGS: [&str; 5] = ["h", "hpp", "c", "cpp", "ino"];

/// What a program is compiled from: each file by its name, the one of the
/// program first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct File {
    pub(crate) name: String,
    pub(crate) text: String,
}

/// Whether a file of a program may be called so. It is a name and no path,
/// with nothing a shell would take for something else: a program may come
/// from anyone, and its files are written by these names.
pub(crate) fn is_name(name: &str) -> bool {
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "_-.".contains(letter);
    name.len() <= 64
        && name.starts_with(|first: char| first.is_ascii_alphanumeric() || first == '_')
        && name.chars().all(is_plain)
        && ending(name).is_some_and(|ending| ENDINGS.contains(&ending))
}

/// What comes after the last dot of a name that is more than that.
fn ending(name: &str) -> Option<&str> {
    let (stem, ending) = name.rsplit_once('.')?;
    (!stem.is_empty()).then_some(ending)
}

/// The line that says a file called so begins after it.
pub(crate) fn mark(name: &str) -> String {
    format!("{MARK} {name}")
}

/// The name a line gives to what comes after it.
fn named(line: &str) -> Option<&str> {
    let name = line.trim_end().strip_prefix(MARK)?.trim();
    is_name(name).then_some(name)
}

/// The program itself, which is what comes before any other file.
pub(crate) fn first(code: &str) -> &str {
    let mut at = 0;
    for line in code.split_inclusive('\n') {
        if named(line).is_some() {
            break;
        }
        at += line.len();
    }
    &code[..at]
}

/// Whether one of its files is another tab of a sketch, where its `setup` may
/// be.
pub(crate) fn has_tab(code: &str) -> bool {
    let mut all = code.lines().filter_map(named);
    all.any(|name| ending(name) == Some("ino"))
}

/// A line that includes, in `<>`, a file the program has: in quotes, which a
/// compiler looks for beside the program too. That is how a sketch asks for a
/// library, and one that came with it is here as its files. No letter moves.
fn beside(line: &str, names: &[&str]) -> Option<String> {
    let asked = line.trim_start().strip_prefix('#')?.trim_start();
    let asked = asked.strip_prefix("include")?.trim_start();
    let (name, _) = asked.strip_prefix('<')?.split_once('>')?;
    let is_here = names.contains(&name.trim());
    is_here.then(|| line.replacen('<', "\"", 1).replacen('>', "\"", 1))
}

/// The files of a program. What a compiler says of a line of any of them, and
/// what a debugger knows, is of that line of the whole text.
pub(crate) fn all(code: &str) -> Vec<File> {
    let whole = base(Written::of(code).file());
    let file = |name: &str| File {
        name: name.to_owned(),
        text: String::new(),
    };
    let mut all = vec![file(whole)];
    let names: Vec<&str> = code.lines().filter_map(named).collect();
    let mut now = 0;
    for (n, line) in code.split_inclusive('\n').enumerate() {
        let Some(name) = named(line) else {
            all[now].text += beside(line, &names).as_deref().unwrap_or(line);
            continue;
        };
        // One that is there twice goes on where it was.
        now = all
            .iter()
            .position(|file| file.name == name)
            .unwrap_or(all.len());
        if now == all.len() {
            all.push(file(name));
        }
        let _ = writeln!(all[now].text, "#line {} \"{whole}\"", n + 2);
    }
    all
}

/// What avr-gcc is told to compile of a program in C, but its first
/// file: a header is there for who includes it.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn sources(all: &[File]) -> impl Iterator<Item = &str> {
    let others = all.iter().skip(1).map(|file| file.name.as_str());
    others.filter(|name| ending(name) == Some("c"))
}

/// The files one after the other, with nothing between them.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn whole(all: &[File]) -> String {
    all.iter().map(|file| file.text.as_str()).collect()
}

/// The name of a file without its folder.
pub(super) fn base(file: &str) -> &str {
    file.rsplit_once('/').map_or(file, |(_, name)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TUNE: &str = "#include \"pitches.h\"\nvoid setup() { tone(8, NOTE_A4); }\nvoid loop() {}\n//// \
                        file: pitches.h\n#define NOTE_A4 440\n//// file: more.cpp\nint more;\n";

    #[test]
    fn a_program_has_the_files_it_names() {
        let named: Vec<(String, String)> = all(TUNE)
            .into_iter()
            .map(|file| (file.name, file.text))
            .collect();
        let file = |name: &str, text: &str| (name.to_owned(), text.to_owned());
        // Each goes by the lines of the whole text.
        assert_eq!(
            named,
            [
                file("sketch.ino", first(TUNE)),
                file("pitches.h", "#line 5 \"sketch.ino\"\n#define NOTE_A4 440\n"),
                file("more.cpp", "#line 7 \"sketch.ino\"\nint more;\n"),
            ]
        );
        assert!(first(TUNE).ends_with("void loop() {}\n"));
        // One with no other file is what it was, to the last byte.
        for alone in ["", "int main(void) { for (;;) {} }", "//// file: no\n"] {
            let files = all(alone);
            assert_eq!((files.len(), files[0].text.as_str()), (1, alone));
        }
    }

    #[test]
    fn a_library_that_came_with_a_program_is_found_as_it_asks_for_it() {
        let sketch = "#include <Servo.h>\n # include <Dial.h> // <mine>\nvoid setup() {}\n\
                      void loop() {}\n//// file: Dial.h\nint dial();\n//// file: Dial.cpp\n\
                      #include <Arduino.h>\n#include <Dial.h>\nint dial() { return 1 < 2 > 0; }\n";
        let all = all(sketch);
        assert!(
            all[0].text.starts_with(
                "#include <Servo.h>\n # include \"Dial.h\" // <mine>\nvoid setup() {}\n"
            )
        );
        assert!(all[2].text.ends_with(
            "#include <Arduino.h>\n#include \"Dial.h\"\nint dial() { return 1 < 2 > 0; }\n"
        ));
    }

    #[test]
    fn what_another_file_has_does_not_tell_a_sketch_from_c() {
        let c = "#include \"lamp.h\"\nint main(void) { lamp(); }\n//// file: lamp.h\n\
                 void lamp(void);\n//// file: lamp.c\nvoid setup(void) {}\nvoid loop(void) {}\n\
                 void lamp(void) { setup(); loop(); }\n";
        assert_eq!(Written::of(c), Written::C);
        assert_eq!(sources(&all(c)).collect::<Vec<_>>(), ["lamp.c"]);
        let sketch = "void setup() {}\nvoid loop() {}\n//// file: a.h\nint main(void);\n";
        assert_eq!(Written::of(sketch), Written::Sketch);
        // But a sketch may have any of it in another tab.
        let tab = "void loop() {}\n//// file: start.ino\nvoid setup() {}\n";
        assert_eq!(Written::of(tab), Written::Sketch);
    }

    #[test]
    fn a_file_is_called_by_a_name_and_nothing_else() {
        for name in ["pitches.h", "Motor_2.cpp", "a-b.c.h", "_x.hpp", "two.ino"] {
            assert!(is_name(name), "{name}");
        }
        let long = format!("{}.h", "a".repeat(64));
        for name in [
            "../pitches.h",
            "/etc/a.h",
            "a b.h",
            "$(id).h",
            "a;id.h",
            "-o.c",
            ".h",
            "h",
            "notes.txt",
            "a.h'",
            &long,
        ] {
            assert!(!is_name(name), "{name}");
            assert_eq!(all(&format!("int a;\n//// file: {name}\n")).len(), 1);
        }
    }
}
