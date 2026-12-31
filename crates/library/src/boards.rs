//! The boards that come with the program.

use std::sync::LazyLock;

use crate::Board;

macro_rules! boards {
    ($($id:literal),* $(,)?) => {
        /// The boards of our library, by the name each has in a project. The
        /// first is the one a project that names none is on.
        pub const OUR_BOARDS: &[&str] = &[$($id),*];

        const FILES: &[&str] = &[
            $(include_str!(concat!("../../../library/boards/", $id, "/board.json"))),*
        ];
    };
}

// A board is added by its folder and by its line here.
boards!["uno", "nano"];

static BOARDS: LazyLock<Vec<Board>> = LazyLock::new(|| {
    let read = |(id, text): (&&str, &&str)| {
        Board::read(text).unwrap_or_else(|wrong| panic!("the board `{id}` of ours: {wrong}"))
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
