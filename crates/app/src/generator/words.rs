//! What is typed for a generator, and how what it has is written for that.

use protobench_instruments::Wave;

/// The letters before a unit, from the smallest.
const PREFIXES: [(&str, f64); 6] = [
    ("n", 1e-9),
    ("µ", 1e-6),
    ("m", 1e-3),
    ("", 1.0),
    ("k", 1e3),
    ("M", 1e6),
];

/// A number with the digits that say something, up to six.
fn plain(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let whole = (value.abs().log10().floor() + 1.0).clamp(0.0, 6.0) as usize;
    let text = format!("{value:.0$}", 6 - whole);
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// A value with its unit, such as `1.5 kHz`: [`value_of`] reads it back.
pub(super) fn written(value: f64, unit: &str) -> String {
    let fits = PREFIXES.iter().rev();
    let mut fits = fits.filter(|(_, scale)| value.abs() >= scale * 0.999_999_9);
    // Nobody writes 3 mV as other than volts, or 40 kbaud.
    let has_prefix = matches!(unit, "Hz" | "s" | "Ω");
    let (prefix, scale) = match fits.next() {
        Some(fit) if has_prefix && value != 0.0 => *fit,
        _ => ("", 1.0),
    };
    let number = plain(value / scale);
    if unit.is_empty() {
        number
    } else {
        format!("{number} {prefix}{unit}")
    }
}

/// Reads a value as people write it: `1k`, `1,5 kHz`, `20 us`, `3.3`.
pub(super) fn value_of(text: &str, unit: &str) -> Option<f64> {
    let text = text.trim().replace(',', ".");
    let lower = |text: &str| text.to_lowercase();
    let bare = if !unit.is_empty() && lower(&text).ends_with(&lower(unit)) {
        // Another letter may be of another length in the other case.
        let count = text.chars().count() - unit.chars().count();
        text.chars().take(count).collect()
    } else {
        text
    };
    let bare = bare.trim();
    let digits = bare.trim_end_matches(|c: char| c.is_alphabetic());
    let scale = match &bare[digits.len()..] {
        "" => 1.0,
        "n" => 1e-9,
        "u" | "µ" | "μ" => 1e-6,
        "m" => 1e-3,
        "k" | "K" => 1e3,
        "M" => 1e6,
        _ => return None,
    };
    let value: f64 = digits.trim().parse().ok()?;
    Some(value * scale).filter(|value| value.is_finite())
}

/// Bytes, a number each, or a text between quotes.
pub(super) fn bytes_of(text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    if let Some(said) = text.strip_prefix('"') {
        return Some(said.strip_suffix('"')?.as_bytes().to_vec());
    }
    let words = text.split([' ', ',', ';']).filter(|word| !word.is_empty());
    let bytes = words.map(|word| u8::try_from(crate::analyzer::number(word)?).ok());
    bytes.collect()
}

pub(super) fn bytes_written(bytes: &[u8]) -> String {
    let bytes = bytes.iter().map(|byte| format!("0x{byte:02X}"));
    bytes.collect::<Vec<_>>().join(" ")
}

/// What a table does, instant by instant.
type Steps = Vec<(f64, Option<f64>)>;

/// A table as it is typed: `0 5; 1 ms 0; 2 ms -`, each a time and the volts
/// from then on, with a dash where it lets go.
pub(super) fn steps_of(text: &str) -> Option<Steps> {
    let steps = text.split([';', '\n']).map(str::trim);
    let steps = steps.filter(|step| !step.is_empty()).map(|step| {
        let bare = step.trim_end_matches(['V', 'v']).trim_end();
        let (at, level) = bare.rsplit_once(' ')?;
        let level = match level {
            "-" | "–" => None,
            level => Some(value_of(level, "V")?),
        };
        Some((value_of(at, "s")?, level))
    });
    steps.collect()
}

pub(super) fn steps_written(steps: &[(f64, Option<f64>)]) -> String {
    let steps = steps.iter().map(|(at, level)| {
        let level = level.map_or("-".to_owned(), plain);
        format!("{} {level}", written(*at, "s"))
    });
    steps.collect::<Vec<_>>().join("; ")
}

/// How a line break is typed where there is only one line.
pub(super) fn one_line(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

pub(super) fn many_lines(text: &str) -> String {
    let mut told = String::new();
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            told.push(letter);
            continue;
        }
        match letters.next() {
            Some('n') => told.push('\n'),
            Some('r') => told.push('\r'),
            Some('\\') | None => told.push('\\'),
            Some(other) => told.extend(['\\', other]),
        }
    }
    told
}

/// How many columns a drawing has.
pub(super) const COLUMNS: usize = 64;

/// A table seen as columns that are each as long: what it is at the beginning
/// of each.
pub(super) fn drawn(steps: &[(f64, Option<f64>)], long: f64) -> [Option<f64>; COLUMNS] {
    std::array::from_fn(|column| {
        // A hair past where the column begins: the step may be on it.
        let at = instant(column, long) + long * 1e-6;
        let before = steps.iter().rev().find(|(from, _)| *from <= at);
        before.and_then(|(_, level)| *level)
    })
}

/// When a column begins.
#[allow(clippy::cast_precision_loss)]
fn instant(column: usize, long: f64) -> f64 {
    long * column as f64 / COLUMNS as f64
}

/// The table those columns are.
pub(super) fn table(columns: &[Option<f64>; COLUMNS], long: f64) -> Wave {
    let mut steps: Steps = Vec::new();
    for (column, level) in columns.iter().enumerate() {
        if steps.last().is_none_or(|(_, last)| last != level) {
            steps.push((instant(column, long), *level));
        }
    }
    Wave::Table {
        steps,
        every: Some(long),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_read_back() {
        for (value, unit, text) in [
            (1_000.0, "Hz", "1 kHz"),
            (1_234.5, "Hz", "1.2345 kHz"),
            (2e6, "Hz", "2 MHz"),
            (0.5, "Hz", "500 mHz"),
            (20e-6, "s", "20 µs"),
            (0.0, "s", "0 s"),
            (3.3, "V", "3.3 V"),
            (0.05, "V", "0.05 V"),
            (9_600.0, "", "9600"),
            (115_200.0, "", "115200"),
            (50.0, "Ω", "50 Ω"),
        ] {
            assert_eq!(written(value, unit), text);
            let read = value_of(text, unit).unwrap();
            assert!((read - value).abs() <= value * 1e-9, "{text}: {read}");
        }
        assert_eq!(value_of("1,5k", "Hz"), Some(1_500.0));
        assert_eq!(value_of("4K", "Ω"), Some(4_000.0));
        assert_eq!(value_of("3 MS", "s"), Some(3e6));
        for wrong in ["", "Hz", "fast", "1 x", "1e999"] {
            assert_eq!(value_of(wrong, "Hz"), None, "{wrong}");
        }
    }

    #[test]
    fn bytes_are_numbers_or_a_text() {
        assert_eq!(bytes_of("0x48, 101 0x0a"), Some(vec![0x48, 101, 10]));
        assert_eq!(bytes_of("\"Hi\""), Some(b"Hi".to_vec()));
        assert_eq!(bytes_of(""), Some(vec![]));
        for wrong in ["256", "0xGG", "\"Hi"] {
            assert_eq!(bytes_of(wrong), None, "{wrong}");
        }
        assert_eq!(bytes_of(&bytes_written(&[0, 255])), Some(vec![0, 255]));
    }

    #[test]
    fn a_table_is_typed_and_drawn() {
        let steps = vec![(0.0, Some(5.0)), (0.001, Some(0.5)), (0.002, None)];
        assert_eq!(steps_written(&steps), "0 s 5; 1 ms 0.5; 2 ms -");
        assert_eq!(steps_of("0 s 5; 1 ms 0.5; 2 ms -"), Some(steps));
        assert_eq!(
            steps_of("0 5V\n1ms 3,3 V"),
            Some(vec![(0.0, Some(5.0)), (0.001, Some(3.3))])
        );
        assert_eq!(steps_of("5"), None);

        let mut columns = [Some(0.0); COLUMNS];
        columns[16..32].fill(Some(5.0));
        let wave = table(&columns, 0.064);
        let Wave::Table { steps, every } = &wave else {
            panic!("{wave:?}")
        };
        assert_eq!((steps.len(), *every), (3, Some(0.064)));
        assert!(wave.check().is_ok());
        assert_eq!(drawn(steps, 0.064), columns);
    }

    #[test]
    fn a_line_break_is_typed_as_a_program_has_it() {
        let text = "on\r\n\\ and \\x";
        assert_eq!(many_lines(&one_line(text)), text);
        assert_eq!(many_lines("a\\nb"), "a\nb");
        assert_eq!(many_lines("a\\"), "a\\");
    }
}
