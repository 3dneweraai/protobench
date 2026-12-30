//! Taking out of a text what is the person's own. When in doubt it goes: a
//! report that says a little less is still a report.

/// What stands for what was taken out.
pub(crate) const GONE: &str = "…";

/// A word of the person's shorter than this is not looked for: it would be
/// found everywhere.
const SHORTEST: usize = 3;
/// From this many letters on, a word is taken out from inside another too.
const LONG: usize = 8;
/// How many numbers in a row are the bytes of something, and not a place or
/// a size.
const BYTES: usize = 5;
/// A run of letters and digits this long is a key of something.
const KEY: usize = 32;

/// What the messages of Rust itself have between quotes.
const KNOWN: [&str; 9] = [
    "`Result::unwrap()`",
    "`Result::unwrap_err()`",
    "`Option::unwrap()`",
    "`Err`",
    "`Ok`",
    "`None`",
    "`left == right`",
    "`left != right`",
    "`async fn`",
];

/// The folder that the ones of people are in, on any system.
const HOMES: [&str; 3] = ["home", "users", "usuarios"];

/// What the tokens of GitHub start with.
const TOKENS: [&str; 6] = ["ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_"];

/// What takes out of a text the words that are known to be the person's, and
/// whatever looks like it could be.
#[derive(Debug, Clone, Default)]
pub(crate) struct Scrub {
    /// In small letters, the longest first.
    words: Vec<Vec<char>>,
}

impl Scrub {
    pub(crate) fn new(words: &[String]) -> Self {
        let mut words: Vec<Vec<char>> = words
            .iter()
            .map(|word| word.trim().chars().map(small).collect())
            .filter(|word: &Vec<char>| word.len() >= SHORTEST)
            .collect();
        words.sort_by_key(|word| std::cmp::Reverse(word.len()));
        words.dedup();
        Self { words }
    }

    /// A text that was put together while running, so that anything can be in
    /// it: whatever it quotes goes too.
    pub(crate) fn made(&self, text: &str) -> String {
        self.written(&without_lists(&without_quotes(text)))
    }

    /// A text that is written in the code.
    pub(crate) fn written(&self, text: &str) -> String {
        let text = self.without_words(text);
        let lines = text.lines().map(without_paths);
        lines.collect::<Vec<_>>().join("\n")
    }

    /// What the person wrote for whoever reads the report. It goes as they
    /// wrote it, but for what nobody means to tell: the keys of an account,
    /// and where things of theirs are.
    pub(crate) fn told(&self, text: &str) -> String {
        let words = self.words.iter();
        let places = words.filter(|word| word.iter().any(|letter| "/\\".contains(*letter)));
        let places = Self {
            words: places.cloned().collect(),
        };
        // A page does not know where a person's folder is, but knows one.
        let text = without_homes(&places.without_words(text));
        let words = text.split_inclusive(char::is_whitespace).map(|word| {
            let bare = word.trim_end();
            if has_a_key(bare) {
                format!("{GONE}{}", &word[bare.len()..])
            } else {
                word.to_owned()
            }
        });
        words.collect()
    }

    /// What a system says of itself, such as the name of a graphics adapter,
    /// in one line of at most this many letters.
    pub(crate) fn line(&self, text: &str, most: usize) -> String {
        short(
            &self.without_words(text).replace(char::is_control, " "),
            most,
        )
    }

    fn without_words(&self, text: &str) -> String {
        let letters: Vec<char> = text.chars().collect();
        let low: Vec<char> = letters.iter().copied().map(small).collect();
        let mut out = String::new();
        let mut at = 0;
        while let Some(letter) = letters.get(at) {
            if let Some(word) = self.words.iter().find(|word| is_there(&low, at, word)) {
                out.push_str(GONE);
                at += word.len();
            } else {
                out.push(*letter);
                at += 1;
            }
        }
        out
    }
}

/// A letter as it is compared. A path is the same with either slash.
fn small(letter: char) -> char {
    match letter {
        '\\' => '/',
        letter => letter.to_lowercase().next().unwrap_or(letter),
    }
}

/// Without the paths under the folder of a person, whoever they are.
fn without_homes(text: &str) -> String {
    let letters: Vec<char> = text.chars().collect();
    let low: Vec<char> = letters.iter().copied().map(small).collect();
    let mut out = String::new();
    let mut at = 0;
    while let Some(letter) = letters.get(at) {
        if let Some(long) = home(&low, at) {
            out.push_str(GONE);
            at += long;
        } else {
            out.push(*letter);
            at += 1;
        }
    }
    out
}

/// How many letters the path has that starts there, when it is one under the
/// folder of a person.
fn home(text: &[char], at: usize) -> Option<usize> {
    let rest = text.get(at..)?;
    let run = |from: usize, is: fn(char) -> bool| {
        let run = rest.iter().skip(from);
        run.take_while(|letter| is(**letter)).count()
    };
    let slashes = |from| Some(run(from, |letter| letter == '/')).filter(|run| *run > 0);
    let before = at.checked_sub(1).and_then(|before| text.get(before));
    let is_drive = before.is_none_or(|letter| !letter.is_alphanumeric())
        && rest.first().is_some_and(char::is_ascii_alphabetic)
        && rest.get(1) == Some(&':');
    let mut long = if is_drive { 2 } else { 0 };
    long += slashes(long)?;
    let folder = run(long, char::is_alphanumeric);
    let name: String = rest.iter().skip(long).take(folder).collect();
    if !HOMES.contains(&name.as_str()) {
        return None;
    }
    long += folder;
    long += slashes(long)?;
    let whose = run(long, |c| !c.is_whitespace() && !"\"'`<>|".contains(c));
    (whose > 0).then_some(long + whose)
}

/// Whether that word is there: by itself, or anywhere when it is long.
fn is_there(text: &[char], at: usize, word: &[char]) -> bool {
    let Some(rest) = text.get(at..) else {
        return false;
    };
    let is_edge = |letter: Option<&char>| letter.is_none_or(|letter| !letter.is_alphanumeric());
    let before = at.checked_sub(1).and_then(|before| text.get(before));
    rest.starts_with(word)
        && (word.len() >= LONG || is_edge(before) && is_edge(rest.get(word.len())))
}

/// At most this many letters.
pub(crate) fn short(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let start: String = text.chars().take(most.saturating_sub(1)).collect();
    start + GONE
}

/// Without all there is from the first quotation mark to the last: what is
/// quoted can have quotation marks in it. One that does not close goes to
/// the end.
fn without_quotes(text: &str) -> String {
    let marks = ['"', '`'];
    let mut from = 0;
    let first = loop {
        let rest = text.get(from..).unwrap_or_default();
        let Some(mark) = rest.find(marks) else {
            return without_letters(text);
        };
        let quoted = &rest[mark..];
        match KNOWN.iter().find(|known| quoted.starts_with(**known)) {
            Some(known) => from += mark + known.len(),
            None => break from + mark,
        }
    };
    let last = text.rfind(marks).filter(|last| *last > first);
    let after = last.map_or("", |last| &text[last + 1..]);
    without_letters(&format!("{}{GONE}{after}", &text[..first]))
}

/// Without the single letters it quotes, as in `inside 'é' of`.
fn without_letters(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(mark) = rest.find('\'') {
        let (before, quoted) = rest.split_at(mark);
        out.push_str(before);
        let inside = &quoted[1..];
        // An apostrophe closes nothing: the next one is words away.
        let close = inside
            .char_indices()
            .skip(1)
            .take(10)
            .find(|(_, letter)| *letter == '\'')
            .map(|(at, _)| at);
        let is_letter = |inside: &str| inside.chars().count() == 1 || inside.starts_with('\\');
        if let Some(close) = close.filter(|close| is_letter(&inside[..*close])) {
            out.push_str(GONE);
            rest = &inside[close + 1..];
        } else {
            out.push('\'');
            rest = inside;
        }
    }
    out + rest
}

/// Without lists of numbers, which can be the bytes of a text.
fn without_lists(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let (before, list) = rest.split_at(open);
        out.push_str(before);
        let close = list.find(']').map_or(list.len(), |close| close + 1);
        let (list, after) = list.split_at(close);
        out.push_str(if list.matches(',').count() + 1 >= BYTES {
            GONE
        } else {
            list
        });
        rest = after;
    }
    out + rest
}

/// A line without the paths, the addresses, the accounts and the keys in it.
/// Of a path of the code, what is the same on any computer stays.
fn without_paths(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while !rest.is_empty() {
        let gap = rest.len() - rest.trim_start().len();
        let (space, after) = rest.split_at(gap);
        out.push_str(space);
        let word = &after[..after.find(char::is_whitespace).unwrap_or(after.len())];
        rest = &after[word.len()..];
        let has_slash = word.len() > 3 && word.contains(['/', '\\']);
        if !has_slash {
            out.push_str(if is_private(word) { GONE } else { word });
        } else if let Some(source) = in_the_code(word) {
            out.push_str(&source);
        } else {
            out.push_str(GONE);
            if is_from_a_root(word) {
                // It can have spaces in it: it ends where what is said of it
                // starts, or with the line.
                let end = after.find(": ").unwrap_or(after.len());
                rest = &after[end..];
            }
        }
    }
    out
}

/// Whether a path is a whole one, or an address.
fn is_from_a_root(word: &str) -> bool {
    let word = word.trim_start_matches(|c: char| "([{<'\"".contains(c));
    let mut letters = word.chars();
    let drive = letters.next().is_some_and(char::is_alphabetic) && letters.next() == Some(':');
    drive || word.starts_with(['/', '\\', '~', '…', '.']) || word.contains("://")
}

/// Whether a word is an account, the address of a mailbox or a key.
fn is_private(word: &str) -> bool {
    word.contains('@') || has_a_key(word)
}

/// Whether there is a key in a word.
fn has_a_key(word: &str) -> bool {
    let is_key = |piece: &str| {
        let has = |test: fn(&char) -> bool| piece.chars().any(|letter| test(&letter));
        TOKENS.iter().any(|token| piece.starts_with(token))
            || piece.len() >= KEY && has(char::is_ascii_digit) && has(char::is_ascii_alphabetic)
    };
    let not_a_key = |letter: char| !letter.is_ascii_alphanumeric() && letter != '_';
    word.split(not_a_key).any(is_key)
}

/// A place in the code that a message names, such as
/// `/home/ada/protobench/crates/app/src/app.rs:10:5`.
fn in_the_code(word: &str) -> Option<String> {
    let plain = word.trim_matches(|c: char| "()[]{}<>,;.".contains(c));
    let (file, line) = place(plain);
    let file = source(file).filter(|file| file.contains('/'))?;
    Some(line.map_or(file.clone(), |line| format!("{file}:{line}")))
}

/// A place as Rust writes it, `file:line:column`: the file, and the line.
pub(crate) fn place(text: &str) -> (&str, Option<u32>) {
    let mut file = text;
    let mut line = None;
    for _ in 0..2 {
        let Some((before, number)) = file.rsplit_once(':') else {
            break;
        };
        let Ok(number) = number.parse() else {
            break;
        };
        (file, line) = (before, Some(number));
    }
    (file, line)
}

/// The path of a file of code as it is on any computer: from the root of
/// this repository, of the library it is in or of Rust's own. The folders it
/// was in on the computer it was built on, or is running on, are left out. A
/// file that is not code is none.
pub(crate) fn source(path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    let path = path.trim_start_matches("./");
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "/._-".contains(c);
    let after = |mark: &str, folders: usize| {
        let (_, rest) = path.rsplit_once(mark)?;
        rest.splitn(folders + 1, '/').nth(folders)
    };
    let is_of_rust = path.contains("/rustc/") || path.contains("/rustlib/");
    let library = path.find("/library/").filter(|_| is_of_rust);
    let kept = after("/registry/src/", 1)
        .or_else(|| after("/git/checkouts/", 2))
        .or_else(|| library.map(|at| &path[at + 1..]))
        .or_else(|| path.rfind("/crates/").map(|at| &path[at + 1..]))
        .or_else(|| {
            let roots = ["crates/", "src/", "library/"];
            roots
                .iter()
                .any(|root| path.starts_with(root))
                .then_some(path)
        })
        .or_else(|| path.rsplit('/').next())?;
    let is_code = std::path::Path::new(kept)
        .extension()
        .is_some_and(|kind| kind == "rs");
    (is_code && kept.chars().all(is_plain) && !kept.contains("..")).then(|| kept.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scrub(words: &[&str]) -> Scrub {
        let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
        Scrub::new(&words)
    }

    #[test]
    fn what_a_person_writes_goes_as_it_is_but_for_keys_and_folders() {
        let words = ["/home/ada", "Porch light", "ada/lamp"].map(str::to_owned);
        let scrub = Scrub::new(&words);
        let wrote =
            "The \"Porch light\" is on/off:\n\n  `D9` = [1, 2, 3, 4, 5, 6]. I am ada@example.com";
        assert_eq!(scrub.told(wrote), wrote);
        let token = format!("gho_{}", "a1".repeat(18));
        let wrote = format!("in /home/ada/lamp.json\nit says {token}, at ada/lamp");
        assert_eq!(scrub.told(&wrote), "in …/lamp.json\nit says … at …");
    }

    #[test]
    fn a_folder_of_a_person_is_taken_out_with_nobody_known() {
        let none = scrub(&[]);
        for (wrote, goes) in [
            ("in /home/ada/porch.ino it fails", "in … it fails"),
            (r"see C:\Users\Ada\porch.ino", "see …"),
            (r"see c:\\users\\ada\\porch.ino", "see …"),
            ("see C:/Users/Ada/porch.ino", "see …"),
            ("see \"/Users/ada/porch.ino\" there", "see \"…\" there"),
            ("file:///home/ada%20maria/x", "file:…"),
            ("\n/home/ada", "\n…"),
            // What only looks like it stays.
            ("go /home and on/off, 5:/2", "go /home and on/off, 5:/2"),
            ("/home/", "/home/"),
            ("/homes/ada", "/homes/ada"),
        ] {
            assert_eq!(none.told(wrote), goes, "{wrote}");
        }
        // One that is known is, whichever slash it is written with.
        let known = scrub(&[r"D:\Ada\lamp"]);
        assert_eq!(known.told("in d:/ada/lamp/x.ino"), "in …/x.ino");
    }

    #[test]
    fn what_a_message_quotes_goes_and_what_rust_says_stays() {
        let none = scrub(&[]);
        for (message, said) in [
            (
                "index out of bounds: the len is 3 but the index is 7",
                "index out of bounds: the len is 3 but the index is 7",
            ),
            (
                "called `Result::unwrap()` on an `Err` value: Refused { why: \"my porch\", code: 3 }",
                "called `Result::unwrap()` on an `Err` value: Refused { why: …, code: 3 }",
            ),
            (
                "end byte index 4 is not a char boundary; it is inside 'é' (bytes 3..5) of `my é`",
                "end byte index 4 is not a char boundary; it is inside … (bytes 3..5) of …",
            ),
            // What is quoted has quotation marks of its own, and lines.
            (
                "no part \"a \"quiet\" one\nof mine\" here",
                "no part … here",
            ),
            ("it is in `a ` b` still", "it is in … still"),
            ("no part called \"porch", "no part called …"),
            (
                "assertion `left == right` failed: it didn't\n  left: 3\n right: 4",
                "assertion `left == right` failed: it didn't\n  left: 3\n right: 4",
            ),
            (
                "FromUtf8Error { bytes: [109, 121, 32, 112, 255], error: 4 }",
                "FromUtf8Error { bytes: …, error: 4 }",
            ),
            ("a size of [160, 160]", "a size of [160, 160]"),
            ("bytes [109, 121, 32, 112, 255", "bytes …"),
        ] {
            assert_eq!(none.made(message), said);
        }
    }

    #[test]
    fn a_path_an_address_an_account_and_a_key_go() {
        let none = scrub(&[]);
        for (message, said) in [
            (
                "/home/ada maria/porch.json: no such file",
                "…: no such file",
            ),
            (
                "could not open C:\\Users\\Ada Maria\\porch.json",
                "could not open …",
            ),
            ("(~/porch.json): not there", "…: not there"),
            ("asked https://github.com/ada/porch and", "asked …"),
            ("ada/porch is not there", "… is not there"),
            ("I/O is off", "I/O is off"),
            ("by @ada and ada@example.com", "by … and …"),
            ("signed gho_16C7e42F292c", "signed …"),
            ("key=0123456789abcdef0123456789abcdef", "…"),
            (
                "at /home/ada/protobench/crates/app/src/app.rs:10:5 again",
                "at crates/app/src/app.rs:10 again",
            ),
        ] {
            assert_eq!(none.written(message), said, "{message}");
        }
    }

    #[test]
    fn the_words_of_the_person_go_however_they_are_written() {
        let hers = scrub(&["Ada", "Porch light", "ab", " ", "secretword"]);
        assert_eq!(
            hers.written("ADA made porch LIGHT for ada_b, not for Adam; ab xsecretwordx"),
            "… made … for …_b, not for Adam; ab x…x"
        );
        // A letter that is another number of bytes when it is small.
        assert_eq!(scrub(&["İzmir"]).written("in İZMIR now"), "in … now");
    }

    #[test]
    fn a_file_of_code_is_told_from_the_root_of_what_it_is_in() {
        for (path, told) in [
            ("crates/app/src/app.rs", Some("crates/app/src/app.rs")),
            ("./src/main.rs", Some("src/main.rs")),
            (
                "C:\\Users\\Ada\\protobench\\crates\\app\\src\\app.rs",
                Some("crates/app/src/app.rs"),
            ),
            (
                "/home/ada/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/egui-0.38.0/src/ui.rs",
                Some("egui-0.38.0/src/ui.rs"),
            ),
            (
                "/home/ada/.cargo/git/checkouts/egui-0a1b/77f9/src/ui.rs",
                Some("src/ui.rs"),
            ),
            (
                "/rustc/0123456789abcdef/library/core/src/panicking.rs",
                Some("library/core/src/panicking.rs"),
            ),
            ("/home/ada/work/odd.rs", Some("odd.rs")),
            ("/home/ada/work/porch.json", None),
            ("/home/ada/crates/my porch.rs", None),
            ("", None),
        ] {
            assert_eq!(source(path).as_deref(), told, "{path}");
        }
        assert_eq!(place("a.rs:10:5"), ("a.rs", Some(10)));
        assert_eq!(place("C:\\a.rs:10"), ("C:\\a.rs", Some(10)));
        assert_eq!(place("a.rs"), ("a.rs", None));
    }

    #[test]
    fn no_text_is_too_odd() {
        let some = scrub(&["ada"]);
        for odd in [
            "'", "''", "'''", "\"", "`", "[", "]", "/", "\\", "é'é'é", "…/…", ": /a: ",
        ] {
            for again in 1..4 {
                let _ = some.made(&odd.repeat(again));
            }
        }
        assert_eq!(short("abcdef", 4), "abc…");
        assert_eq!(short("abcd", 4), "abcd");
        assert_eq!(some.line("a\nb\tc", 9), "a b c");
        assert_eq!(
            some.line("P400/PCIe/SSE2 of Ada", 40),
            "P400/PCIe/SSE2 of …"
        );
    }
}
