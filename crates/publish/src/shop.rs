//! The page where the parts of a project are bought. It is ours, and the
//! links to the stores are only there: no program that runs on a computer has
//! one in it, for the stores do not want it.

use std::fmt::Write as _;

use protobench_project::Buy;

/// Where that page is. Another is given when this is built, by
/// `PROTOBENCH_SHOP`.
pub const SHOP: &str = match option_env!("PROTOBENCH_SHOP") {
    Some(shop) => shop,
    None => "https://protobench.3dneweraai.com/shop/",
};

/// The most of one thing the page takes.
const MOST: usize = 999;

/// Writes text as it goes in an address: letters, digits and `-._~` as they
/// are, and each byte of anything else by its number.
fn escaped(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// The page with this list in it: what, of what value and how many, and
/// nothing else of the project. It goes after the `#`, which a browser sends
/// to no server.
pub fn shop(list: &[Buy]) -> String {
    let lines = list.iter().map(|buy| {
        let kind = escaped(&buy.good.key());
        let count = buy.count.min(MOST);
        match buy.good.value() {
            Some(value) => format!("{kind}:{}={count}", escaped(&value)),
            None => format!("{kind}={count}"),
        }
    });
    format!("{SHOP}#{}", lines.collect::<Vec<_>>().join("&"))
}

/// The page where a board is ordered, with its size in it, in millimeters,
/// and nothing else of the project.
pub fn board_shop((wide, high): (f64, f64)) -> String {
    format!("{SHOP}board.html#size={wide:.1}x{high:.1}")
}

#[cfg(test)]
mod tests {
    use protobench_project::{Board, Good, Jumper, Kind};

    use super::*;

    #[test]
    fn the_page_is_told_what_and_how_many_and_nothing_else() {
        let line = |good, count| Buy {
            good,
            count,
            parts: vec![3],
            colors: vec![(1, 2)],
        };
        let list = [
            line(Good::Board(Board::default()), 1),
            line(Good::Part(Kind::ours("resistor").with("ohms", 220.0)), 5),
            line(
                Good::Part(Kind::ours("capacitor").with("farads", 100e-6)),
                1,
            ),
            line(Good::Part(Kind::ours("led").with_chosen("color", "red")), 2),
            line(Good::Part(Kind::ours("lcd")), 1),
            line(Good::Jumpers(Jumper::MaleMale), 5_000),
        ];
        assert_eq!(
            shop(&list).strip_prefix(SHOP),
            Some(
                "#uno=1&resistor:220%20%CE%A9=5&capacitor:100%20%C2%B5F=1&led:red=2&lcd=1\
                 &jumper:male-male=999"
            )
        );
        assert!(SHOP.starts_with("https://"));
    }

    #[test]
    fn the_page_of_the_factories_is_told_only_a_size() {
        let page = board_shop((68.58, 53.34));
        assert_eq!(page.strip_prefix(SHOP), Some("board.html#size=68.6x53.3"));
    }
}
