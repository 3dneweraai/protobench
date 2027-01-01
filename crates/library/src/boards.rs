//! The boards that come with the program.

use std::sync::LazyLock;

use crate::Board;

macro_rules! boards {
    ($($id:literal $($drawn:ident)?),* $(,)?) => {
        /// The boards of our library, by the name each has in a project. The
        /// first is the one a project that names none is on.
        pub const OUR_BOARDS: &[&str] = &[$($id),*];

        /// The `board.json` of each, and its `drawing.json`.
        const FILES: &[(&str, Option<&str>)] = &[$((
            include_str!(concat!("../../../library/boards/", $id, "/board.json")),
            boards!(@ $id $($drawn)?),
        )),*];
    };
    (@ $id:literal) => { None };
    (@ $id:literal drawn) => {
        Some(include_str!(concat!("../../../library/boards/", $id, "/drawing.json")))
    };
}

// A board is added by its folder and by its line here. One that stands on the
// breadboard is `drawn` from its folder.
boards!["uno", "nano" drawn, "mega" drawn, "esp32c3_supermini" drawn];

static BOARDS: LazyLock<Vec<Board>> = LazyLock::new(|| {
    let read = |(id, (text, drawing)): (&&str, &(&str, Option<&str>))| {
        let board = Board::read(text).and_then(|board| match drawing {
            Some(drawing) => board.drawn(drawing),
            None => Ok(board),
        });
        board.unwrap_or_else(|wrong| panic!("the board `{id}` of ours: {wrong}"))
    };
    OUR_BOARDS.iter().zip(FILES).map(read).collect()
});

/// What our boards say of themselves, in the order of [`OUR_BOARDS`].
///
/// # Panics
///
/// When a file that is built into the program is not a board, which its tests
/// do not let by.
pub fn our_boards() -> &'static [Board] {
    &BOARDS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_of_ours_is_a_board_with_the_name_of_its_folder() {
        assert_eq!(our_boards().len(), OUR_BOARDS.len());
        for (board, id) in our_boards().iter().zip(OUR_BOARDS) {
            assert_eq!(board.id, *id);
            // What each has printed on it is found by its name.
            let is_part = crate::ours().iter().any(|part| part.id == *id);
            assert!(!is_part, "{id} is a part too");
            // The Uno is drawn by the bench itself.
            assert_eq!(board.drawing.is_some(), *id != "uno", "{id}");
        }
    }

    #[test]
    fn every_folder_of_boards_is_in_the_list() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library/boards");
        let mut there: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|one| one.unwrap().file_name().into_string().unwrap())
            .collect();
        there.sort_unstable();
        let mut listed = OUR_BOARDS.to_vec();
        listed.sort_unstable();
        assert_eq!(there, listed);
    }
}
