//! A page that a program serves, read for what there is to see and to press in
//! it: words, links, and forms. It is no browser: how the page looks and what
//! its scripts do are left out, and that there were scripts is told.

use std::fmt::Write as _;

/// A page.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Page {
    pub(super) title: String,
    /// What is on each line of it.
    pub(super) lines: Vec<Vec<Piece>>,
    pub(super) forms: Vec<Form>,
    /// Whether it has scripts, which are not run.
    pub(super) has_scripts: bool,
}

/// Something on a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Piece {
    Words {
        text: String,
        /// Whether it is a heading, or strong.
        is_strong: bool,
    },
    /// A link, or a button that goes somewhere.
    Link { text: String, to: String },
    /// A field of a form, by the number of the form.
    Field {
        form: usize,
        name: String,
        value: String,
    },
    /// One that is on or off.
    Tick {
        form: usize,
        name: String,
        value: String,
        is_on: bool,
    },
    /// What sends a form, and what it says of itself in it.
    Send {
        form: usize,
        text: String,
        name: String,
        value: String,
    },
}

/// Where a form goes.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Form {
    pub(super) to: String,
    pub(super) is_post: bool,
    /// What it says with nobody writing it.
    pub(super) hidden: Vec<(String, String)>,
}

/// The most pieces that are read of a page: past that it is not for a person.
const MOST: usize = 2_000;

/// What begins a line of its own, and ends the one before.
const BLOCKS: [&str; 24] = [
    "address", "article", "aside", "body", "br", "center", "div", "dd", "dt", "fieldset", "footer",
    "form", "header", "hr", "li", "main", "nav", "ol", "p", "pre", "section", "table", "tr", "ul",
];
const HEADINGS: [&str; 6] = ["h1", "h2", "h3", "h4", "h5", "h6"];
const STRONG: [&str; 3] = ["b", "strong", "th"];

/// A tag: its name, in small letters, and what it has.
struct Tag<'a> {
    name: String,
    is_end: bool,
    rest: &'a str,
}

impl Tag<'_> {
    /// What is said of it by a name: nothing when it is not there, and a text
    /// with nothing in it when it has no value.
    fn has(&self, wanted: &str) -> Option<String> {
        let mut rest = self.rest;
        loop {
            rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
            if rest.is_empty() {
                return None;
            }
            let end = rest.find(|c: char| c.is_whitespace() || c == '=' || c == '/');
            // One that begins with a sign is no name, and is gone past.
            let end = end
                .unwrap_or(rest.len())
                .max(usize::from(rest.starts_with('=')));
            let (name, after) = rest.split_at(end);
            let after = after.trim_start();
            let (value, after) = match after.strip_prefix('=') {
                None => ("", after),
                Some(after) => value(after.trim_start()),
            };
            if name.eq_ignore_ascii_case(wanted) {
                return Some(plain(value));
            }
            rest = after;
        }
    }
}

/// A value, between quotes or not, and what comes after it.
fn value(text: &str) -> (&str, &str) {
    for quote in ['"', '\''] {
        if let Some(inside) = text.strip_prefix(quote) {
            return inside.split_once(quote).unwrap_or((inside, ""));
        }
    }
    text.split_at(text.find(char::is_whitespace).unwrap_or(text.len()))
}

/// The tag at the start of a text that begins with `<`, and what comes after
/// it. `None` for a `<` that is only a sign.
fn tag(text: &str) -> Option<(Tag<'_>, &str)> {
    let inside = text.strip_prefix('<')?;
    let (is_end, inside) = match inside.strip_prefix('/') {
        Some(inside) => (true, inside),
        None => (false, inside),
    };
    if !inside.starts_with(|c: char| c.is_ascii_alphabetic() || c == '!' || c == '?') {
        return None;
    }
    // A `>` between quotes is not the end of it.
    let mut quote = None;
    let end = inside.char_indices().find(|(_, c)| {
        match quote {
            Some(open) if open == *c => quote = None,
            Some(_) => {}
            None if matches!(c, '"' | '\'') => quote = Some(*c),
            None => return *c == '>',
        }
        false
    });
    let end = end.map_or(inside.len(), |(at, _)| at);
    let after = inside.get(end + 1..).unwrap_or("");
    let inside = &inside[..end];
    let named = inside.find(|c: char| c.is_whitespace() || c == '/');
    let (name, rest) = inside.split_at(named.unwrap_or(inside.len()));
    let name = name.to_ascii_lowercase();
    Some((Tag { name, is_end, rest }, after))
}

/// A text with the signs that HTML writes by name put as they are.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let named = rest[1..].split_once(';').filter(|(name, _)| name.len() < 9);
        let sign = named.and_then(|(name, after)| Some((sign(name)?, after)));
        if let Some((sign, after)) = sign {
            out.push(sign);
            rest = after;
        } else {
            out.push('&');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

fn sign(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let hex = number.strip_prefix(['x', 'X']);
        let number = hex.map_or_else(|| number.parse(), |hex| u32::from_str_radix(hex, 16));
        return char::from_u32(number.ok()?).filter(|sign| !sign.is_control());
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "deg" => '°',
        "micro" => 'µ',
        "ohm" | "Omega" => 'Ω',
        "percnt" => '%',
        "middot" => '·',
        "bull" => '•',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        "larr" => '←',
        "uarr" => '↑',
        "rarr" => '→',
        "darr" => '↓',
        "copy" => '©',
        _ => return None,
    })
}

/// Words with one space between each.
fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Where a script that only goes to another page goes.
fn goes(script: &str) -> Option<String> {
    let (_, after) = script.split_once("location")?;
    let from = after.find(['"', '\''])?;
    Some(value(&after[from..]).0.to_owned()).filter(|to| !to.is_empty())
}

/// What is being read.
#[derive(Default)]
struct Reader {
    page: Page,
    line: Vec<Piece>,
    text: String,
    strong: usize,
    /// Where the link that is open goes.
    link: Option<String>,
    /// The button that is open: what it sends, or where it goes.
    button: Option<Piece>,
    form: Option<usize>,
    pieces: usize,
}

impl Reader {
    /// What was read of the text so far is a piece.
    fn flush(&mut self) {
        let text = words(&plain(&std::mem::take(&mut self.text)));
        if text.is_empty() {
            return;
        }
        let is_strong = self.strong > 0;
        let piece = match &self.link {
            Some(to) => Piece::Link {
                text,
                to: to.clone(),
            },
            None => Piece::Words { text, is_strong },
        };
        self.put(piece);
    }

    fn put(&mut self, piece: Piece) {
        self.pieces += 1;
        self.line.push(piece);
    }

    fn end_line(&mut self) {
        if self.button.is_none() {
            self.flush();
            if !self.line.is_empty() {
                self.page.lines.push(std::mem::take(&mut self.line));
            }
        }
    }

    /// The form that a field is in. One in none is of a page that reads it with
    /// a script.
    fn form(&mut self) -> usize {
        *self.form.get_or_insert_with(|| {
            self.page.forms.push(Form::default());
            self.page.forms.len() - 1
        })
    }

    fn close_button(&mut self) {
        let Some(mut button) = self.button.take() else {
            return;
        };
        let text = words(&plain(&std::mem::take(&mut self.text)));
        if let Piece::Link { text: told, .. } | Piece::Send { text: told, .. } = &mut button
            && !text.is_empty()
        {
            *told = text;
        }
        self.put(button);
    }

    fn input(&mut self, tag: &Tag<'_>) {
        let has = |name: &str| tag.has(name).unwrap_or_default();
        let (name, value) = (has("name"), has("value"));
        let form = self.form();
        match &has("type").to_ascii_lowercase()[..] {
            "hidden" => self.page.forms[form].hidden.push((name, value)),
            "submit" | "image" | "button" => {
                let text = if value.is_empty() { "OK" } else { &value }.to_owned();
                let to = tag.has("onclick").and_then(|script| goes(&script));
                self.put(match to {
                    Some(to) => Piece::Link { text, to },
                    None => Piece::Send {
                        form,
                        text,
                        name,
                        value,
                    },
                });
            }
            "checkbox" | "radio" => {
                let is_on = tag.has("checked").is_some();
                let value = tag.has("value").unwrap_or_else(|| "on".to_owned());
                self.put(Piece::Tick {
                    form,
                    name,
                    value,
                    is_on,
                });
            }
            "reset" | "file" => {}
            _ => self.put(Piece::Field { form, name, value }),
        }
    }

    fn open(&mut self, tag: &Tag<'_>) {
        let name = &tag.name[..];
        match name {
            "a" => {
                self.flush();
                self.link = tag.has("href");
            }
            "button" => {
                self.flush();
                let script = tag.has("onclick").and_then(|script| goes(&script));
                let to = script.or_else(|| self.link.clone());
                let text = String::new();
                self.button = Some(match to {
                    Some(to) => Piece::Link { text, to },
                    None => Piece::Send {
                        form: self.form(),
                        text,
                        name: tag.has("name").unwrap_or_default(),
                        value: tag.has("value").unwrap_or_default(),
                    },
                });
            }
            "form" => {
                self.end_line();
                let method = tag.has("method").unwrap_or_default();
                self.page.forms.push(Form {
                    to: tag.has("action").unwrap_or_default(),
                    is_post: method.eq_ignore_ascii_case("post"),
                    hidden: Vec::new(),
                });
                self.form = Some(self.page.forms.len() - 1);
            }
            "input" => {
                self.flush();
                self.input(tag);
            }
            "textarea" => {
                self.flush();
                let (form, name) = (self.form(), tag.has("name").unwrap_or_default());
                let value = String::new();
                self.put(Piece::Field { form, name, value });
            }
            // Two cells side by side are two words.
            "td" | "th" | "option" | "label" => self.text.push(' '),
            _ => {}
        }
        if BLOCKS.contains(&name) || HEADINGS.contains(&name) {
            self.end_line();
        }
        if HEADINGS.contains(&name) || STRONG.contains(&name) {
            self.flush();
            self.strong += 1;
        }
    }

    fn close(&mut self, name: &str) {
        match name {
            "a" => {
                self.flush();
                self.link = None;
            }
            "button" => self.close_button(),
            "form" => {
                self.end_line();
                self.form = None;
            }
            _ => {}
        }
        if HEADINGS.contains(&name) || STRONG.contains(&name) {
            self.flush();
            self.strong = self.strong.saturating_sub(1);
        }
        if BLOCKS.contains(&name) || HEADINGS.contains(&name) {
            self.end_line();
        }
    }
}

/// Goes past what is inside a tag that is not for a person to read, and its
/// end.
fn past<'a>(text: &'a str, name: &str) -> (&'a str, &'a str) {
    let mut from = 0;
    while let Some(at) = text[from..].find("</") {
        let at = from + at;
        let is_it = text[at + 2..]
            .get(..name.len())
            .is_some_and(|named| named.eq_ignore_ascii_case(name));
        if is_it {
            let after = text[at..].split_once('>').map_or("", |(_, after)| after);
            return (&text[..at], after);
        }
        from = at + 2;
    }
    (text, "")
}

impl Page {
    /// Reads one. Whatever is given is read: what is no HTML is words.
    pub(super) fn read(text: &str) -> Self {
        let mut reader = Reader::default();
        let mut rest = text;
        while !rest.is_empty() && reader.pieces < MOST {
            let at = rest.find('<').unwrap_or(rest.len());
            reader.text.push_str(&rest[..at]);
            rest = &rest[at..];
            if let Some(after) = rest.strip_prefix("<!--") {
                rest = after.split_once("-->").map_or("", |(_, after)| after);
                continue;
            }
            let Some((tag, after)) = tag(rest) else {
                if let Some(after) = rest.strip_prefix('<') {
                    reader.text.push('<');
                    rest = after;
                }
                continue;
            };
            rest = after;
            if tag.is_end {
                reader.close(&tag.name);
                continue;
            }
            match &tag.name[..] {
                "script" | "style" | "svg" | "noscript" => {
                    reader.page.has_scripts |= tag.name == "script";
                    rest = past(rest, &tag.name).1;
                }
                "title" => {
                    let (title, after) = past(rest, "title");
                    reader.page.title = words(&plain(title));
                    rest = after;
                }
                _ => reader.open(&tag),
            }
        }
        reader.close_button();
        reader.end_line();
        reader.page
    }
}

/// Where a link of the page at `from` goes, as a path of the same program.
/// `None` when it is a page of somebody else. `host` is the address of the
/// program.
pub(super) fn path(from: &str, to: &str, host: &str) -> Option<String> {
    let to = to.split('#').next().unwrap_or_default().trim();
    let here = from.split('?').next().unwrap_or_default();
    if let Some(after) = to.strip_prefix("http://") {
        let (name, path) = after.split_at(after.find(['/', '?']).unwrap_or(after.len()));
        let path = if path.starts_with('/') {
            path.to_owned()
        } else {
            format!("/{path}")
        };
        return (name == host).then_some(path);
    }
    if to.starts_with("//") {
        return None;
    }
    let scheme = to.split(['/', '?']).next().unwrap_or_default();
    if scheme.contains(':') {
        return None;
    }
    let path = match to.chars().next() {
        None => from.to_owned(),
        Some('/') => to.to_owned(),
        Some('?') => format!("{here}{to}"),
        Some(_) => {
            let folder = here.rsplit_once('/').map_or("", |(folder, _)| folder);
            format!("{folder}/{}", to.trim_start_matches("./"))
        }
    };
    // What has a space or an accent goes as a browser sends it.
    Some(path.bytes().fold(String::new(), |mut path, byte| {
        if byte.is_ascii_graphic() {
            path.push(char::from(byte));
        } else {
            let _ = write!(path, "%{byte:02X}");
        }
        path
    }))
}

/// Names and values as a form sends them.
pub(super) fn sent(all: &[(String, String)]) -> String {
    let coded = |text: &str| {
        text.bytes().fold(String::new(), |mut out, byte| {
            match byte {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'*' => {
                    out.push(char::from(byte));
                }
                b' ' => out.push('+'),
                _ => {
                    let _ = write!(out, "%{byte:02X}");
                }
            }
            out
        })
    };
    let all = all.iter().filter(|(name, _)| !name.is_empty());
    let all: Vec<String> = all
        .map(|(name, value)| format!("{}={}", coded(name), coded(value)))
        .collect();
    all.join("&")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn says(text: &str) -> Piece {
        Piece::Words {
            text: text.into(),
            is_strong: false,
        }
    }

    fn strong(text: &str) -> Piece {
        Piece::Words {
            text: text.into(),
            is_strong: true,
        }
    }

    fn link(text: &str, to: &str) -> Piece {
        Piece::Link {
            text: text.into(),
            to: to.into(),
        }
    }

    #[test]
    fn a_page_with_a_light_to_turn_on_is_read() {
        let page = Page::read(
            "<!DOCTYPE html><html><head><title>My &amp; light</title>\
             <style>p > a { color: red }</style></head>\n<body><h1>Board</h1>\
             <p>The light is <b>off</b>, 21&deg;C</p><!-- <p>no</p> -->\
             <p><a href=\"/on\"><button class='b'>Turn on</button></a> <a href=/off>Off</a></p>\
             <button onclick=\"location.href='/blink'\">Blink</button>\
             <script>if (1 < 2) { x = '<p>no</p>'; }</script></body></html>",
        );
        assert_eq!(page.title, "My & light");
        assert_eq!(
            page.lines,
            [
                vec![strong("Board")],
                vec![says("The light is"), strong("off"), says(", 21°C")],
                vec![link("Turn on", "/on"), link("Off", "/off")],
                vec![link("Blink", "/blink")],
            ]
        );
        assert!(page.has_scripts && page.forms.is_empty());
    }

    #[test]
    fn a_form_is_read_and_sent_as_a_browser_does() {
        let page = Page::read(
            "<form action='/set' method=POST>Level: <input name=level value=\"10\">\
             <input type=hidden name=k value=v><input type=checkbox name=up checked> up\
             <input type=\"submit\" value=\"Save\"></form>",
        );
        assert_eq!(
            page.forms,
            [Form {
                to: "/set".into(),
                is_post: true,
                hidden: vec![("k".into(), "v".into())]
            }]
        );
        let [line] = &page.lines[..] else {
            panic!("{:?}", page.lines);
        };
        assert_eq!(line[0], says("Level:"));
        assert!(matches!(&line[1], Piece::Field { form: 0, name, value }
            if name == "level" && value == "10"));
        assert!(matches!(&line[2], Piece::Tick { is_on: true, value, .. } if value == "on"));
        assert!(matches!(&line[4], Piece::Send { text, .. } if text == "Save"));
        let all = [("level", "10"), ("a b", "é&"), ("", "no")];
        let all = all.map(|(name, value)| (name.to_owned(), value.to_owned()));
        assert_eq!(sent(&all), "level=10&a+b=%C3%A9%26");
    }

    #[test]
    fn a_link_goes_where_a_browser_would_take_it() {
        let host = "192.168.1.100";
        for (from, to, goes) in [
            ("/", "/on", Some("/on")),
            ("/a/b?x=1", "c", Some("/a/c")),
            ("/a/b?x=1", "?x=2", Some("/a/b?x=2")),
            ("/a?x=1", "", Some("/a?x=1")),
            ("/", "http://192.168.1.100/on#top", Some("/on")),
            ("/", "http://192.168.1.100", Some("/")),
            ("/", "/a b", Some("/a%20b")),
            ("/", "http://example.com/", None),
            ("/", "https://192.168.1.100/", None),
            ("/", "//example.com/", None),
            ("/", "mailto:who@example.com", None),
        ] {
            let went = path(from, to, host);
            assert_eq!(went.as_deref(), goes, "{to:?} from {from:?}");
        }
    }

    #[test]
    fn what_is_no_page_is_read_to_its_end() {
        assert_eq!(Page::read("1 < 2 & 3").lines, [[says("1 < 2 & 3")]]);
        let odd = [
            "<",
            "<a",
            "<a href",
            "<a href=",
            "<a href='",
            "<a = b>",
            "</",
            "</>",
            "<!--",
            "&#0;",
            "&#xZ;",
            "<script>",
            "<button>",
            "<form><button>é",
            "<title>é",
            "</b></b><b>é",
            "<input type=submit =>",
            "é<é>é</é>",
        ];
        for text in odd {
            for other in odd {
                Page::read(&format!("{text}{other}"));
            }
        }
        let long = "<p>a</p>".repeat(5_000);
        assert!(Page::read(&long).lines.len() <= MOST);
    }
}
