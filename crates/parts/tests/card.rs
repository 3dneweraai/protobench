//! A memory card: its files, and what it answers to a program byte by byte.

use protobench_contracts::{EngineError, Span, Time};
use protobench_parts::{Card, Disk, DiskError, Slave};

/// A master that has the card selected, and sends a byte every 16 µs.
struct Talk {
    card: Card,
    at: Time,
    next: u8,
}

impl Talk {
    fn new(disk: &Disk) -> Self {
        let mut card = Card::new(disk.clone());
        let next = card.selected(Time::ZERO);
        Self {
            card,
            at: Time::ZERO,
            next,
        }
    }

    /// One that is ready to read and write.
    fn ready(disk: &Disk) -> Self {
        let mut talk = Self::new(disk);
        assert_eq!(talk.ask(0, 0), 1);
        assert_eq!(talk.ask(8, 0x1aa), 1);
        assert_eq!(talk.read::<4>(), [0, 0, 1, 0xaa]);
        for _ in 0..500 {
            assert_eq!(talk.ask(55, 0) & !1, 0);
            if talk.ask(41, 0x4000_0000) == 0 {
                return talk;
            }
        }
        panic!("it is never ready");
    }

    fn try_swap(&mut self, byte: u8) -> Result<u8, EngineError> {
        self.at = self.at + Span::from_us(16);
        let next = self.card.swap(self.at, byte)?;
        Ok(std::mem::replace(&mut self.next, next))
    }

    fn swap(&mut self, byte: u8) -> u8 {
        self.try_swap(byte).unwrap()
    }

    fn read<const N: usize>(&mut self) -> [u8; N] {
        [(); N].map(|()| self.swap(0xff))
    }

    /// The first byte that is not this one, and how long it took.
    fn after(&mut self, byte: u8) -> (u8, Span) {
        let from = self.at;
        for _ in 0..2_000 {
            let come = self.swap(0xff);
            if come != byte {
                return (come, self.at - from);
            }
        }
        panic!("nothing but {byte:#04x}");
    }

    fn tell(&mut self, number: u8, told: u32, sum: u8) -> Result<u8, EngineError> {
        self.try_swap(0x40 | number)?;
        for byte in told.to_be_bytes() {
            self.try_swap(byte)?;
        }
        self.try_swap(sum)?;
        Ok((0..8)
            .map(|_| self.swap(0xff))
            .find(|byte| byte & 0x80 == 0)
            .unwrap_or(0xff))
    }

    /// A command, with the sums that the usual library knows by heart.
    fn ask(&mut self, number: u8, told: u32) -> u8 {
        let sum = match number {
            0 => 0x95,
            8 => 0x87,
            _ => 0xff,
        };
        self.tell(number, told, sum).unwrap()
    }

    /// The block that comes, and its sum.
    fn block(&mut self) -> ([u8; 512], u16) {
        assert_eq!(self.after(0xff).0, 0xfe);
        (self.read(), u16::from_be_bytes(self.read()))
    }

    fn send(&mut self, token: u8, bytes: &[u8; 512], sum: u16) -> u8 {
        self.swap(token);
        for byte in bytes {
            self.swap(*byte);
        }
        for byte in sum.to_be_bytes() {
            self.swap(byte);
        }
        self.swap(0xff)
    }
}

fn empty() -> Disk {
    Disk::new([]).unwrap()
}

#[test]
fn it_wakes_as_a_library_wakes_it_and_takes_its_time() {
    let mut talk = Talk::new(&empty());
    // Until it hears CMD0, with the right sum, it is not there.
    assert_eq!(talk.ask(8, 0x1aa), 0xff);
    assert_eq!(talk.tell(0, 0, 0xff).unwrap(), 0xff);
    assert_eq!(talk.ask(0, 0), 1);
    // It is not asked to read before it is ready.
    assert_eq!(talk.ask(17, 0), 0x05);
    assert_eq!(talk.ask(55, 0), 1);
    let from = talk.at;
    assert_eq!(talk.ask(41, 0x4000_0000), 1);
    while talk.ask(55, 0) == 1 {
        talk.ask(41, 0x4000_0000);
    }
    let took = talk.at - from;
    assert!((20.0..21.0).contains(&(took.as_secs_f64() * 1e3)));
    assert!(talk.card.is_ready());
    // Awake, and told where by the byte.
    assert_eq!(talk.ask(58, 0), 0);
    assert_eq!(talk.read(), [0x80, 0xff, 0x80, 0x00]);
}

#[test]
fn it_says_how_large_it_is() {
    let mut talk = Talk::ready(&empty());
    assert_eq!(talk.ask(9, 0), 0);
    assert_eq!(talk.after(0xff).0, 0xfe);
    let csd = talk.read::<16>();
    // As the library works it out.
    let size = u32::from(csd[6] & 3) << 10 | u32::from(csd[7]) << 2 | u32::from(csd[8] >> 6);
    let times = (csd[9] & 3) << 1 | csd[10] >> 7;
    assert_eq!((csd[0], csd[5] & 0x0f), (0, 9));
    assert_eq!((size + 1) << (times + 2), Disk::BLOCKS);
}

#[test]
fn what_is_written_is_read_and_it_is_busy_meanwhile() {
    let disk = empty();
    let mut talk = Talk::ready(&disk);
    let bytes: [u8; 512] = std::array::from_fn(|n| n.to_le_bytes()[0] ^ 0x5a);
    let at = 60_000 * 512;
    assert_eq!(talk.ask(24, at), 0);
    assert_eq!(talk.send(0xfe, &bytes, 0xffff), 0x05);
    let (free, took) = talk.after(0x00);
    assert_eq!(free, 0xff);
    assert!((1.45..1.55).contains(&(took.as_secs_f64() * 1e3)));
    assert_eq!(talk.ask(13, 0), 0);
    assert_eq!(talk.read::<1>(), [0]);

    let from = talk.at;
    assert_eq!(talk.ask(17, at), 0);
    let (read, sum) = talk.block();
    assert_eq!(read, bytes);
    assert!(talk.at - from > Card::FINDS);
    // Asked to mind the sums, it does: of a command, and of what is written.
    assert_eq!(talk.tell(59, 1, 0x83).unwrap(), 0);
    assert_eq!(talk.ask(17, at), 0x08);
    assert_eq!(talk.tell(24, 0, 0x6f).unwrap(), 0);
    assert_eq!(talk.send(0xfe, &bytes, !sum), 0x0b);
    assert_eq!(talk.tell(24, 0, 0x6f).unwrap(), 0);
    assert_eq!(talk.send(0xfe, &bytes, sum), 0x05);
}

#[test]
fn many_blocks_are_read_and_written_at_once() {
    let mut talk = Talk::ready(&empty());
    let first = 50_000 * 512;
    assert_eq!(talk.ask(25, first), 0);
    for n in 0..3 {
        assert_eq!(talk.send(0xfc, &[n; 512], 0), 0x05);
        talk.after(0x00);
    }
    talk.swap(0xfd);
    talk.swap(0xff);
    assert_eq!(talk.after(0x00).0, 0xff);
    assert_eq!(talk.ask(18, first), 0);
    for n in 0..3 {
        assert_eq!(talk.block().0, [n; 512]);
    }
    // It goes on until it is told to stop, in the middle of one.
    assert_eq!(talk.after(0xff).0, 0xfe);
    assert_eq!(talk.ask(12, 0), 0);
    assert_eq!(talk.read(), [0xff; 40]);
    // And erased they are zeros.
    assert_eq!(talk.ask(32, first), 0);
    assert_eq!(talk.ask(33, first + 512), 0);
    assert_eq!(talk.ask(38, 0), 0);
    talk.after(0x00);
    for (n, byte) in (0..3).zip([0, 0, 2]) {
        assert_eq!(talk.ask(17, first + n * 512), 0);
        assert_eq!(talk.block().0, [byte; 512]);
    }
}

#[test]
fn it_refuses_what_it_cannot_do_and_says_what_is_not_simulated() {
    let mut talk = Talk::ready(&empty());
    assert_eq!(talk.ask(17, 100), 0x20);
    assert_eq!(talk.ask(17, Disk::BLOCKS * 512), 0x40);
    assert_eq!(talk.ask(38, 0), 0x10);
    assert_eq!(talk.ask(60, 0), 0x04);
    let refused = talk.tell(6, 0, 0xff);
    assert!(matches!(refused, Err(EngineError::Unsupported(what)) if what.contains("CMD6")));
}

/// Taken out it says nothing, and one that is put in is another: it has to be
/// woken again.
#[test]
fn a_card_that_was_taken_out_has_to_be_begun_again() {
    let disk = empty();
    let mut talk = Talk::ready(&disk);
    disk.set_in(false);
    assert_eq!(talk.ask(17, 0), 0xff);
    disk.set_in(true);
    assert!(!talk.card.is_ready());
    assert_eq!(talk.ask(17, 0), 0xff);
    assert_eq!(talk.ask(0, 0), 1);
    // Out and in again between two bytes, too.
    let mut talk = Talk::ready(&disk);
    disk.set_in(false);
    disk.set_in(true);
    assert_eq!(talk.ask(17, 0), 0xff);
}

#[test]
fn a_file_is_found_as_it_was_put_and_folders_are_made_for_it() {
    let long: Vec<u8> = (0..70_000_u32).map(|n| n.to_le_bytes()[0]).collect();
    let disk = Disk::new([("hello.txt", &b"hello"[..]), ("LOGS/2026/day.csv", &long)]).unwrap();
    let told = |disk: &Disk| -> Vec<(String, u32)> {
        let entries = disk.entries().unwrap();
        entries
            .into_iter()
            .map(|one| (one.path, one.size))
            .collect()
    };
    assert_eq!(
        told(&disk),
        [
            ("HELLO.TXT".to_owned(), 5),
            ("LOGS".to_owned(), 0),
            ("LOGS/2026".to_owned(), 0),
            ("LOGS/2026/DAY.CSV".to_owned(), 70_000),
        ]
    );
    assert_eq!(disk.read("/logs/2026/DAY.CSV").unwrap(), long);
    // Written over with less, and with nothing.
    disk.put("logs/2026/day.csv", b"a").unwrap();
    disk.put("HELLO.TXT", b"").unwrap();
    assert_eq!(disk.read("logs/2026/day.csv").unwrap(), b"a");
    assert_eq!(disk.read("hello.txt").unwrap(), b"");
    disk.remove("hello.txt").unwrap();
    assert_eq!(disk.read("hello.txt"), Err(DiskError::Missing));
    assert_eq!(told(&disk).len(), 3);
}

#[test]
fn a_name_a_card_does_not_take_is_refused_and_so_is_too_much() {
    let disk = empty();
    for name in [
        "",
        "/",
        "too_long_a.txt",
        "a.html",
        "a b.txt",
        "é.txt",
        ".txt",
        "a.b.c",
    ] {
        assert_eq!(disk.put(name, b"x"), Err(DiskError::Name), "{name}");
    }
    assert_eq!(disk.read("nowhere/a.txt"), Err(DiskError::Missing));
    disk.put("folder/a.txt", b"x").unwrap();
    assert_eq!(disk.put("folder", b"x"), Err(DiskError::Missing));
    assert_eq!(disk.put("folder/a.txt/b", b"x"), Err(DiskError::Missing));
    // More than it holds changes nothing of it.
    let before = disk.entries().unwrap();
    let all = vec![1; 33_000_000];
    assert_eq!(disk.put("new/folder/a.txt", &all), Err(DiskError::Full));
    assert_eq!(disk.entries().unwrap(), before);
    // What was erased is room again.
    let most = vec![1; 31_000_000];
    for _ in 0..3 {
        disk.put("a.bin", &most).unwrap();
        disk.remove("a.bin").unwrap();
    }
}

/// Seventy files are more than a cluster of a folder has places for.
#[test]
fn a_folder_grows() {
    let disk = empty();
    for n in 0..70 {
        disk.put(&format!("many/{n}.txt"), &[n]).unwrap();
    }
    assert_eq!(disk.entries().unwrap().len(), 71);
    for n in 0..70 {
        assert_eq!(disk.read(&format!("many/{n}.txt")).unwrap(), [n]);
    }
}

#[test]
fn a_state_is_gone_back_to_and_a_reset_undoes_what_was_written() {
    let disk = Disk::new([("a.txt", &b"made"[..])]).unwrap();
    let mut talk = Talk::ready(&disk);
    disk.put("a.txt", b"then").unwrap();
    let mut kept = Vec::new();
    talk.card.snapshot(&mut kept).unwrap();
    // Only what was written is kept: the whole card is 32 MB.
    assert!(kept.len() < 4_000, "{}", kept.len());
    disk.put("a.txt", b"later").unwrap();
    disk.set_in(false);
    talk.card.rewind(&mut &kept[..]).unwrap();
    assert!(talk.card.is_ready());
    assert_eq!(disk.read("a.txt").unwrap(), b"then");
    talk.card.reset();
    assert!(!talk.card.is_ready());
    assert_eq!(disk.read("a.txt").unwrap(), b"made");
}

/// Laid out as a computer formats a card, byte for byte where a program looks:
/// `fsck.fat` finds nothing wrong with it.
#[test]
fn its_blocks_are_a_partition_of_fat16() {
    let disk = Disk::new([("a.txt", &b"made"[..])]).unwrap();
    let image = disk.image();
    assert_eq!(image.len(), 32 << 20);
    assert_eq!((image[450], &image[510..512]), (0x04, &[0x55, 0xaa][..]));
    let first = 2_048 * 512;
    assert_eq!(&image[first + 54..first + 62], b"FAT16   ");
    assert_eq!(
        &image[first + 512..first + 518],
        [0xf8, 0xff, 0xff, 0xff, 0xff, 0xff]
    );
    let root = first + 512 * (1 + 2 * 62);
    assert_eq!(&image[root..root + 12], b"A       TXT ");
    assert_eq!(&image[root + 32 * 512..][..4], b"made");
}
