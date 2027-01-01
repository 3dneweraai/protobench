//! A program sent to a board that is not there: [`Fake`].

use std::time::Duration;

use pollster::block_on;

use crate::{
    BAUD, Board, Chip, Failure, Image, Lost, Problem, Progress, Sent, Transport, Way,
    fake::{Fake, Trouble},
    fake_mega::FakeMega,
    identify, send,
};

/// A program of `bytes` bytes, none like its neighbours.
fn image(bytes: usize) -> Image {
    let words: Vec<u16> = (0..bytes / 2)
        .map(|n| u16::try_from(n * 7919 % 0xfff1).unwrap())
        .collect();
    Image::from_words(Way::UNO, &words).unwrap()
}

/// The same program for a Nano.
fn for_nano(bytes: usize) -> Image {
    let words: Vec<u16> = image(bytes)
        .bytes()
        .chunks(2)
        .map(|two| u16::from_le_bytes([two[0], two[1]]))
        .collect();
    Image::from_words(Way::NANO, &words).unwrap()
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
    baud: BAUD,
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
    let of_nano = for_nano(Way::NANO.largest);
    for (mut board, image) in [
        (Fake::new(), image(Way::UNO.largest)),
        (Fake::new(), of_nano.clone()),
        (Fake::older(), of_nano),
    ] {
        let most = image.way().largest;
        assert_eq!(sent(&mut board, &image).0.unwrap().bytes, most);
        assert_eq!(&board.flash()[..most], image.bytes());
        assert!(board.flash()[most..].iter().all(|byte| *byte == 0xa5));
    }
}

#[test]
fn a_board_says_what_it_is_and_keeps_its_program() {
    let mut board = Fake::new();
    assert_eq!(block_on(identify(&mut board, Way::UNO)), Ok(UNO));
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
    let way = Way::UNO;
    assert_eq!(
        result.unwrap_err().problem,
        Problem::OtherChip { chip, way }
    );
    assert!(is_untouched(&board));
    block_on(board.pause(Duration::from_millis(20)));
    assert!(board.is_running());
}

#[test]
fn a_nano_is_met_with_either_of_its_bootloaders() {
    let image = for_nano(924);
    let older = Board {
        chip: Chip::UNO,
        bootloader: (1, 16),
        baud: 57_600,
    };
    for (mut board, is, calls) in [(Fake::new(), UNO, 1), (Fake::older(), older, 2)] {
        assert_eq!(block_on(identify(&mut board, Way::NANO)), Ok(is));
        assert!(is_untouched(&board));
        // The port is as it was, for whoever listens to the program.
        assert_eq!(board.baud(), BAUD);
        block_on(board.pause(Duration::from_millis(1_100)));
        assert!(board.is_running());

        let (result, told) = sent(&mut board, &image);
        assert_eq!(result.unwrap().board, is);
        assert_eq!(&board.flash()[..924], image.bytes());
        assert_eq!(board.baud(), BAUD);
        let called = told
            .iter()
            .filter(|one| matches!(one, Progress::Calling(_)));
        assert_eq!(called.count(), calls);
    }
    // An Uno has only the one, and the older one is not looked for.
    let mut board = Fake::older();
    assert!(block_on(identify(&mut board, Way::UNO)).is_err());
}

#[test]
fn a_nano_that_does_not_answer_is_given_up_as_soon_as_an_uno() {
    for (trouble, problem) in [
        (Trouble::Silent, Problem::NoAnswer),
        (Trouble::Chatty, Problem::Stranger),
    ] {
        let mut board = Fake::new().with(trouble);
        let (result, _) = sent(&mut board, &for_nano(200));
        assert_eq!(result.unwrap_err().problem, problem);
        assert!(
            board.clock() < Duration::from_secs(8),
            "{:?}",
            board.clock()
        );
        assert_eq!(board.baud(), BAUD);
    }
}

#[test]
fn a_page_that_reads_back_different_is_found_at_its_address() {
    // A byte of the program that has its lowest bit up.
    let bytes = image(1_000);
    let at = (300..1_000).find(|at| bytes.bytes()[*at] & 1 == 1).unwrap();
    let at = u16::try_from(at).unwrap();
    let (failure, _) = failure(Trouble::Worn(at));
    assert_eq!(failure.problem, Problem::Differs { at: at.into() });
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

/// A program for a Mega, past what 16 bits count when it is this large.
fn for_mega(bytes: usize) -> Image {
    let words: Vec<u16> = (0..bytes / 2)
        .map(|n| u16::try_from(n * 7919 % 0xfff1).unwrap())
        .collect();
    Image::from_words(Way::MEGA, &words).unwrap()
}

#[test]
fn a_program_for_a_mega_gets_there_whole_and_runs() {
    // A few bytes, more than 64 KB, more than 128 KB, and all there is room for.
    for bytes in [924, 0x1_0100, 0x2_0102, Way::MEGA.largest] {
        let mut board = FakeMega::new();
        let image = for_mega(bytes);
        let mut told = Vec::new();
        let sent = block_on(send(&mut board, &image, |at| told.push(at))).unwrap();
        let is = Board {
            chip: Chip::MEGA,
            bootloader: (2, 10),
            baud: BAUD,
        };
        assert_eq!((sent.board, sent.bytes), (is, bytes));
        assert!(board.flash()[..bytes] == *image.bytes(), "{bytes}");
        let page = bytes.next_multiple_of(256);
        assert!(board.flash()[bytes..page].iter().all(|byte| *byte == 0xff));
        assert!(board.flash()[page..].iter().all(|byte| *byte == 0xa5));
        assert!(board.is_running());
        assert_eq!(told.last(), Some(&Progress::Checking(bytes, bytes)));
    }
}

#[test]
fn an_uno_and_a_mega_are_told_from_one_another() {
    let mut mega = FakeMega::new();
    let board = block_on(identify(&mut mega, Way::MEGA)).unwrap();
    assert_eq!(board.chip, Chip::MEGA);
    assert!(mega.is_running() && mega.flash().iter().all(|byte| *byte == 0xa5));
    // Neither takes what is for the other, and neither is changed.
    let failure = block_on(send(&mut mega, &image(200), |_| {})).unwrap_err();
    assert_eq!(failure.problem, Problem::NoAnswer);
    assert!(mega.flash().iter().all(|byte| *byte == 0xa5));
    let mut uno = Fake::new();
    let failure = block_on(send(&mut uno, &for_mega(200), |_| {})).unwrap_err();
    assert!(!failure.is_halfway && is_untouched(&uno));
}

#[test]
fn a_byte_a_mega_loses_never_passes_for_a_program_that_got_there() {
    let image = for_mega(300);
    let mut board = FakeMega::new();
    block_on(send(&mut board, &image, |_| {})).unwrap();
    let whole = board.received();
    for lost in 0..whole {
        let mut board = FakeMega::new().losing(lost);
        let sent = block_on(send(&mut board, &image, |_| {}));
        if sent.is_ok() {
            assert_eq!(&board.flash()[..300], image.bytes(), "byte {lost}");
        } else {
            block_on(send(&mut board, &image, |_| {})).unwrap();
        }
        assert_eq!(&board.flash()[..300], image.bytes(), "byte {lost}, again");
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

    async fn rate(&mut self, baud: u32) -> Result<(), Lost> {
        self.board.rate(baud).await
    }

    fn clock(&self) -> Duration {
        self.board.clock()
    }

    async fn pause(&mut self, time: Duration) {
        self.board.pause(time).await;
    }
}
