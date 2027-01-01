//! The serial ports of this computer: which have a board on them, and
//! talking to the one that was chosen.

use std::{
    io::{ErrorKind, Read, Write},
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};

use protobench_flash::{BAUD, Image, Lost, Progress, Sent, Transport, send};
use serialport::{SerialPort, SerialPortType};

use crate::{
    board::{Ear, Found, Hint, News, Port, Ports, Post, Trouble, What, converse, unplugged},
    selftest::errand::{self, At, Brought, Errand, Next, Word},
};

/// How long a write may take. What is written is a page at most, which goes
/// out in 12 ms.
const WRITING: Duration = Duration::from_secs(1);

/// The ports there really are.
#[derive(Debug)]
pub(crate) struct Real;

impl Ports for Real {
    // Some systems take their time to list them, and all to send: each goes
    // on a thread of its own.
    fn look(&self, found: Post<Found>) {
        std::thread::spawn(move || {
            let ports = usb_ports();
            let hint = hint(&ports);
            found.say(Found {
                ports,
                hint,
                asks: false,
            });
        });
    }

    fn ask(&self, _: Post<String>) {}

    fn send(&self, port: &str, image: Image, news: Post<News>) {
        let port = port.to_owned();
        std::thread::spawn(move || {
            let sent = send_to(&port, &image, |progress| news.say(News::At(progress)));
            news.say(News::Done(sent));
        });
    }

    fn visit(&self, port: &str, errand: Errand, word: Post<Word>) {
        let port = port.to_owned();
        std::thread::spawn(move || {
            let brought = visit_to(&port, &errand, &|at| word.say(Word::At(at)));
            word.say(Word::Over(brought));
        });
    }

    fn listen(&self, port: &str, baud: u32, typed: Receiver<Vec<u8>>, ear: Ear) {
        let port = port.to_owned();
        std::thread::spawn(move || {
            let mut cable = match Cable::open(&port, baud) {
                Ok(cable) => cable,
                Err(trouble) => return ear.close(Err(trouble)),
            };
            let over = pollster::block_on(converse(&mut cable, &typed, &ear));
            // Whoever waits for the end may open it at once.
            drop(cable);
            ear.close(over);
        });
    }
}

fn send_to(port: &str, image: &Image, tell: impl FnMut(Progress)) -> Result<Sent, Trouble> {
    let mut cable = Cable::open(port, BAUD)?;
    pollster::block_on(send(&mut cable, image, tell)).map_err(Trouble::Failed)
}

fn visit_to(port: &str, errand: &Errand, tell: &impl Fn(At)) -> Result<Brought, Trouble> {
    let next = {
        let mut cable = Cable::open(port, BAUD)?;
        pollster::block_on(errand::run(&mut cable, errand, tell))?
    };
    match next {
        Next::Over(brought) => Ok(brought),
        Next::Hear { baud, time } => {
            let mut cable = Cable::open(port, baud)?;
            let said = pollster::block_on(errand::hear(&mut cable, time, tell));
            said.map(Brought::Said).map_err(unplugged)
        }
    }
}

/// Every port that is of something on USB, as a board always is.
pub(crate) fn usb_ports() -> Vec<Port> {
    // What lists them takes for granted that this is there, and in some
    // containers it is not.
    if cfg!(target_os = "linux") && !std::path::Path::new("/sys/class/tty").is_dir() {
        return Vec::new();
    }
    let all = serialport::available_ports().unwrap_or_default();
    all.into_iter()
        // On macOS each is there twice, and the one that starts so waits for
        // a line no board moves.
        .filter(|port| !port.port_name.starts_with("/dev/tty."))
        .filter_map(|port| match port.port_type {
            SerialPortType::UsbPort(usb) => Some(Port {
                what: What::of(usb.vid, usb.pid, usb.product.as_deref()),
                name: port.port_name,
            }),
            _ => None,
        })
        .collect()
}

/// What to say to who sees no board, on this system.
fn hint(ports: &[Port]) -> Hint {
    if cfg!(windows) {
        Hint::Driver("https://www.wch-ic.com/downloads/CH341SER_EXE.html")
    } else if cfg!(target_os = "macos") {
        Hint::Driver("https://www.wch-ic.com/downloads/CH341SER_MAC_ZIP.html")
    } else if ports.is_empty() && has_bridge(std::path::Path::new("/sys/bus/usb/devices")) {
        Hint::Braille
    } else {
        Hint::None
    }
}

/// Whether one of the chips of a clone is plugged in, going by what Linux
/// keeps of each device under `devices`. With no port, something took it.
fn has_bridge(devices: &std::path::Path) -> bool {
    let Ok(devices) = std::fs::read_dir(devices) else {
        return false;
    };
    let number = |path: std::path::PathBuf| {
        let text = std::fs::read_to_string(path).ok()?;
        u16::from_str_radix(text.trim(), 16).ok()
    };
    devices.flatten().any(|device| {
        let ids = number(device.path().join("idVendor"));
        let ids = ids.zip(number(device.path().join("idProduct")));
        ids.is_some_and(|(vendor, product)| {
            matches!(What::of(vendor, product, None), What::Bridge(_))
        })
    })
}

/// Why a port did not open, to say what to do about it. `is_there` is whether
/// it is still among those listed: Windows says the same of a port that is
/// taken and of one that is gone.
fn refused(name: &str, error: &serialport::Error, is_there: bool) -> Trouble {
    use serialport::ErrorKind as Kind;
    match error.kind {
        Kind::Io(ErrorKind::PermissionDenied) => Trouble::NotAllowed(group_of(name)),
        Kind::NoDevice if is_there => Trouble::Busy,
        Kind::NoDevice | Kind::Io(ErrorKind::NotFound) => Trouble::Gone,
        _ => Trouble::Unopened(error.description.clone()),
    }
}

/// The group a person has to be in to use this port.
#[cfg(target_os = "linux")]
fn group_of(name: &str) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let group = std::fs::metadata(name).ok()?.gid();
    let groups = std::fs::read_to_string("/etc/group").ok()?;
    group_called(&groups, group)
}

#[cfg(not(target_os = "linux"))]
fn group_of(_: &str) -> Option<String> {
    None
}

/// What a group is called, by its number, in the text of `/etc/group`. That
/// of the superuser is nobody's to join.
#[cfg(target_os = "linux")]
fn group_called(groups: &str, number: u32) -> Option<String> {
    let mut groups = groups.lines().map(|line| line.split(':'));
    let name = groups.find_map(|mut group| {
        let name = group.next()?;
        (group.nth(1)?.parse() == Ok(number)).then_some(name)
    });
    name.filter(|_| number != 0).map(str::to_owned)
}

/// A port that is open.
pub(crate) struct Cable {
    port: Box<dyn SerialPort>,
    start: Instant,
}

impl Cable {
    pub(crate) fn open(name: &str, baud: u32) -> Result<Self, Trouble> {
        let port = serialport::new(name, baud).timeout(WRITING).open();
        let port = port.map_err(|error| {
            let is_there = usb_ports().iter().any(|port| port.name == name);
            refused(name, &error, is_there)
        })?;
        Ok(Self::on(port))
    }

    fn on(port: Box<dyn SerialPort>) -> Self {
        Self {
            port,
            start: Instant::now(),
        }
    }
}

// It waits where it is, on a thread of its own.
#[allow(clippy::unused_async_trait_impl)]
impl Transport for Cable {
    async fn write(&mut self, bytes: &[u8]) -> Result<(), Lost> {
        self.port.set_timeout(WRITING).map_err(|_| Lost)?;
        self.port.write_all(bytes).map_err(|_| Lost)
    }

    async fn read(&mut self, into: &mut [u8], wait: Duration) -> Result<usize, Lost> {
        // Windows counts in milliseconds, and takes none for something else.
        let wait = wait.max(Duration::from_millis(1));
        self.port.set_timeout(wait).map_err(|_| Lost)?;
        loop {
            match self.port.read(into) {
                // The end of a port: the board is gone.
                Ok(0) => return Err(Lost),
                Ok(count) => return Ok(count),
                Err(error) => match error.kind() {
                    ErrorKind::Interrupted => {}
                    ErrorKind::TimedOut | ErrorKind::WouldBlock => return Ok(0),
                    _ => return Err(Lost),
                },
            }
        }
    }

    async fn lines(&mut self, on: bool) -> Result<(), Lost> {
        // Some drivers have no such lines, and then the person can press the
        // button of the board. A port that is gone says so when it is read.
        let _ = self.port.write_data_terminal_ready(on);
        let _ = self.port.write_request_to_send(on);
        Ok(())
    }

    async fn rate(&mut self, baud: u32) -> Result<(), Lost> {
        // What was written goes at the speed it was written for.
        self.port.flush().map_err(|_| Lost)?;
        self.port.set_baud_rate(baud).map_err(|_| Lost)?;
        let _ = self.port.clear(serialport::ClearBuffer::Input);
        Ok(())
    }

    fn clock(&self) -> Duration {
        self.start.elapsed()
    }

    async fn pause(&mut self, time: Duration) {
        std::thread::sleep(time);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_that_does_not_open_says_why() {
        let error = |kind| serialport::Error::new(kind, "as the system says it");
        let port = "/dev/protobench-has-no-such-port";
        for (kind, is_there, trouble) in [
            (serialport::ErrorKind::NoDevice, true, Trouble::Busy),
            (serialport::ErrorKind::NoDevice, false, Trouble::Gone),
            (
                serialport::ErrorKind::Io(ErrorKind::NotFound),
                false,
                Trouble::Gone,
            ),
            (
                serialport::ErrorKind::Io(ErrorKind::PermissionDenied),
                true,
                Trouble::NotAllowed(None),
            ),
            (
                serialport::ErrorKind::Unknown,
                true,
                Trouble::Unopened("as the system says it".to_owned()),
            ),
        ] {
            assert_eq!(refused(port, &error(kind), is_there), trouble);
        }
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn the_group_of_a_port_is_found_by_its_number() {
        let groups = "root:x:0:\ndialout:x:20:ada,bob\nbroken\nuucp:x:986:\n";
        assert_eq!(group_called(groups, 20).as_deref(), Some("dialout"));
        assert_eq!(group_called(groups, 986).as_deref(), Some("uucp"));
        assert_eq!(group_called(groups, 0), None);
        assert_eq!(group_called(groups, 5), None);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn a_clone_that_something_took_is_seen_with_no_port() {
        let folder = std::env::temp_dir().join(format!("protobench-usb-{}", std::process::id()));
        let device = |name: &str, vendor: &str, product: &str| {
            let device = folder.join(name);
            std::fs::create_dir_all(&device).unwrap();
            std::fs::write(device.join("idVendor"), vendor).unwrap();
            std::fs::write(device.join("idProduct"), product).unwrap();
        };
        device("1-1", "046d\n", "c52b\n");
        std::fs::create_dir_all(folder.join("1-1:1.0")).unwrap();
        assert!(!has_bridge(&folder));
        device("1-2", "1a86\n", "7523\n");
        assert!(has_bridge(&folder));
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(!has_bridge(&folder));
    }

    /// The pretend board at one end of a pair of ports the system makes, and
    /// what sends at the other: every byte goes through the system. Answers
    /// the board when the other end closes, or when it is unplugged.
    #[cfg(target_os = "linux")]
    fn plugged(
        mut board: protobench_flash::fake::Fake,
    ) -> (Cable, std::thread::JoinHandle<protobench_flash::fake::Fake>) {
        use pollster::block_on;
        let (mut far, near) = serialport::TTYPort::pair().unwrap();
        far.set_timeout(Duration::from_millis(5)).unwrap();
        // The pair has no lines to reset by: the bootloader is there already.
        block_on(async {
            board.pause(Duration::from_secs(1)).await;
            board.lines(true).await.unwrap();
            board.pause(Duration::from_millis(500)).await;
        });
        let there = std::thread::spawn(move || {
            let mut bytes = [0; 256];
            loop {
                match far.read(&mut bytes) {
                    Ok(count) => {
                        if block_on(board.write(&bytes[..count])).is_err() {
                            return board;
                        }
                        let wait = Duration::from_millis(20);
                        while let Ok(count @ 1..) = block_on(board.read(&mut bytes, wait)) {
                            far.write_all(&bytes[..count]).unwrap();
                        }
                    }
                    Err(error) if error.kind() == ErrorKind::TimedOut => {}
                    Err(_) => return board,
                }
            }
        });
        (Cable::on(Box::new(near)), there)
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn a_program_goes_through_a_port_of_the_system() {
        use protobench_flash::fake::Fake;
        let image = Image::from_words(protobench_flash::Way::UNO, &[0x1234; 300]).unwrap();
        let (mut cable, there) = plugged(Fake::new());
        let sent = pollster::block_on(send(&mut cable, &image, |_| {})).unwrap();
        assert_eq!(sent.bytes, 600);
        drop(cable);
        assert_eq!(&there.join().unwrap().flash()[..600], image.bytes());
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn a_port_that_goes_away_is_told_from_a_board_that_is_silent() {
        use protobench_flash::{
            Problem,
            fake::{Fake, Trouble},
        };
        let image = Image::from_words(protobench_flash::Way::UNO, &[0x1234; 300]).unwrap();
        for (trouble, problem) in [
            (Trouble::Unplugged(300), Problem::Unplugged),
            (Trouble::Stops(300), Problem::Stopped),
        ] {
            let (mut cable, _there) = plugged(Fake::new().with(trouble));
            let failure = pollster::block_on(send(&mut cable, &image, |_| {})).unwrap_err();
            assert_eq!(failure.problem, problem);
            assert!(failure.is_halfway);
        }
    }
}
