//! A program sent to a board that is not there: [`Fake`].

use std::time::Duration;

use pollster::block_on;

use crate::{
    Board, Chip, Failure, Image, LARGEST, Lost, Problem, Progress, Sent, Transport,
    fake::{Fake, Trouble},
    identify, send,
};

/// A program of `bytes` bytes, none like its neighbours.
fn image(bytes: usize) -> Image {
    let words: Vec<u16> = (0..bytes / 2)
        .map(|n| u16::try_from(n * 7919 % 0xfff1).unwrap())
        .collect();
    Image::from_words(&words).unwrap()
}

/// Sends a program, and answers what came of it and what was told on the way.
fn sent(board: &mut Fake, image: &Image) -> (Result<Sent, Failure>, Vec<Progress>) {
    let mut told = Vec::new();
    let result = block_on(send(board, image, |progress| told.push(progress)));
    (result, told)
}

fn failure(trouble: Trouble) -> (Failure, Fake) {
    let mut board = Fake::new().with(trouble);
    let (result, _) = sent(&mut board, &image(1_000));
    (result.unwrap_err(), board)
}

/// The board is as it was before anything was sent.
fn is_untouched(board: &Fake) -> bool {
    board.flash().iter().all(|byte| *byte == 0xa5)
}

const UNO: Board = Board {
    chip: Chip::UNO,
    bootloader: (4, 4),
};

#[test]
fn a_program_gets_there_whole_and_runs() {
    let mut board = Fake::new();
    let image = image(924);
    let (result, told) = sent(&mut board, &image);
    assert_eq!(
        result,
        Ok(Sent {
            board: UNO,
            bytes: 924
        })
    );
    assert_eq!(&board.flash()[..924], image.bytes());
    // The rest of the last page is erased, and nothing after it is touched.
    assert!(board.flash()[924..1_024].iter().all(|byte| *byte == 0xff));
    assert!(board.flash()[1_024..].iter().all(|byte| *byte == 0xa5));
    assert_eq!(board.resets(), 1);
    block_on(board.pause(Duration::from_millis(20)));
    assert!(board.is_running());
    // Told from the first to the last, in order.
    assert_eq!(told[0], Progress::Calling(1));
    assert_eq!(told[1], Progress::Writing(0, 924));
    assert_eq!(told[2], Progress::Writing(128, 924));
    assert_eq!(told[9], Progress::Writing(924, 924));
    assert_eq!(told[10], Progress::Checking(0, 924));
    assert_eq!(told[18..], [Progress::Checking(924, 924)]);
}

#[test]
fn the_largest_program_leaves_the_bootloader_where_it_is() {
    let mut board = Fake::new();
    let image = image(LARGEST);
    assert_eq!(sent(&mut board, &image).0.unwrap().bytes, LARGEST);
    assert_eq!(&board.flash()[..LARGEST], image.bytes());
    assert!(board.flash()[LARGEST..].iter().all(|byte| *byte == 0xa5));
}

#[test]
fn a_board_says_what_it_is_and_keeps_its_program() {
    let mut board = Fake::new();
    assert_eq!(block_on(identify(&mut board)), Ok(UNO));
    assert!(is_untouched(&board));
    block_on(board.pause(Duration::from_millis(20)));
    assert!(board.is_running());
}

#[test]
fn two_programs_in_a_row_both_get_there() {
    let mut board = Fake::new();
    sent(&mut board, &image(5_000)).0.unwrap();
    let second = image(300);
    sent(&mut board, &second).0.unwrap();
    assert_eq!(&board.flash()[..300], second.bytes());
    assert_eq!(board.resets(), 2);
}

#[test]
fn a_reset_that_does_not_get_through_is_tried_again() {
    let mut board = Fake::new().with(Trouble::Deaf(2));
    let (result, told) = sent(&mut board, &image(200));
    assert_eq!(result.unwrap().bytes, 200);
    assert_eq!(told[..3], [1, 2, 3].map(Progress::Calling));
    // And not for ever.
    let (failure, board) = failure(Trouble::Deaf(3));
    assert_eq!(failure.problem, Problem::NoAnswer);
    assert!(is_untouched(&board));
}

#[test]
fn a_port_where_nothing_answers_is_given_up_in_a_few_seconds() {
    let (failure, board) = failure(Trouble::Silent);
    let problem = Problem::NoAnswer;
    assert_eq!(
        failure,
        Failure {
            problem,
            is_halfway: false
        }
    );
    assert!(
        board.clock() < Duration::from_secs(8),
        "{:?}",
        board.clock()
    );
}

#[test]
fn a_board_that_only_talks_is_told_from_a_silent_one_and_given_up_as_soon() {
    let (failure, board) = failure(Trouble::Chatty);
    assert_eq!(failure.problem, Problem::Stranger);
    assert!(!failure.is_halfway);
    assert!(
        board.clock() < Duration::from_secs(8),
        "{:?}",
        board.clock()
    );
}

#[test]
fn the_chip_of_another_board_is_refused_and_keeps_its_program() {
    let chip = Chip([0x1e, 0x95, 0x16]);
    let mut board = Fake::new().of(chip);
    let (result, _) = sent(&mut board, &image(200));
    assert_eq!(result.unwrap_err().problem, Problem::OtherChip(chip));
    assert!(is_untouched(&board));
    block_on(board.pause(Duration::from_millis(20)));
    assert!(board.is_running());
}

#[test]
fn a_page_that_reads_back_different_is_found_at_its_address() {
    // A byte of the program that has its lowest bit up.
    let bytes = image(1_000);
    let at = (300..1_000).find(|at| bytes.bytes()[*at] & 1 == 1).unwrap();
    let at = u16::try_from(at).unwrap();
    let (failure, _) = failure(Trouble::Worn(at));
    assert_eq!(failure.problem, Problem::Differs { at });
    assert!(failure.is_halfway);
}

#[test]
fn a_board_that_stops_or_goes_away_halfway_is_left_with_a_part() {
    let (failure, board) = self::failure(Trouble::Stops(500));
    assert_eq!(failure.problem, Problem::Stopped);
    assert!(failure.is_halfway && !is_untouched(&board));
    let (failure, _) = self::failure(Trouble::Unplugged(500));
    assert_eq!(failure.problem, Problem::Unplugged);
    assert!(failure.is_halfway);
    // Before the first page, it has the program it had.
    let (failure, board) = self::failure(Trouble::Unplugged(1));
    assert_eq!(failure.problem, Problem::Unplugged);
    assert!(!failure.is_halfway && is_untouched(&board));
}

#[test]
fn a_byte_lost_anywhere_never_passes_for_a_program_that_got_there() {
    let image = image(300);
    let whole = {
        let board = Fake::new();
        let mut count = Counted { board, bytes: 0 };
        block_on(send(&mut count, &image, |_| {})).unwrap();
        count.bytes
    };
    for lost in 0..whole {
        let mut board = Fake::new().with(Trouble::Loses(lost));
        let (result, _) = sent(&mut board, &image);
        // The first word is said again, and the last is not needed.
        let is_needed = (2..whole - 2).contains(&lost);
        assert_eq!(result.is_err(), is_needed, "byte {lost} of {whole}");
        // And sending again puts it right.
        if result.is_err() {
            sent(&mut board, &image).0.unwrap();
        }
        assert_eq!(&board.flash()[..300], image.bytes(), "byte {lost}");
    }
}

/// Counts what is sent to a board.
struct Counted {
    board: Fake,
    bytes: usize,
}

impl Transport for Counted {
    async fn write(&mut self, bytes: &[u8]) -> Result<(), Lost> {
        self.bytes += bytes.len();
        self.board.write(bytes).await
    }

    async fn read(&mut self, into: &mut [u8], wait: Duration) -> Result<usize, Lost> {
        self.board.read(into, wait).await
    }

    async fn lines(&mut self, on: bool) -> Result<(), Lost> {
        self.board.lines(on).await
    }

    fn clock(&self) -> Duration {
        self.board.clock()
    }

    async fn pause(&mut self, time: Duration) {
        self.board.pause(time).await;
    }
}
