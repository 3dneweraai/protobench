//! The serial ports a browser lets the page use, through Web Serial. A page
//! sees no port until the person picks it in a list of the browser's, and the
//! browser remembers which were picked.

use std::{
    cell::RefCell,
    collections::VecDeque,
    future::poll_fn,
    pin::pin,
    rc::Rc,
    sync::mpsc::Receiver,
    task::{Poll, Waker},
    time::Duration,
};

use eframe::wasm_bindgen::{self, JsCast, JsValue, prelude::*};
use protobench_flash::{BAUD, Image, Lost, Progress, Sent, Transport, send};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    ReadableStream, ReadableStreamDefaultReader, WritableStream, WritableStreamDefaultWriter,
    js_sys::{Array, Function, JSON, Promise, Uint8Array},
};
use web_time::Instant;

use crate::{
    board::{Ear, Found, Hint, News, Port, Ports, Post, Trouble, What, converse, unplugged},
    selftest::errand::{self, At, Brought, Errand, Next, Word},
};

/// The makers of what has a serial port of an Arduino in it: Arduino, WCH
/// (CH340), FTDI, Silicon Labs (CP2102), Prolific, `SparkFun` and Adafruit.
/// The list of the browser has only what is of one of them.
const MAKERS: [u16; 8] = [
    0x2341, 0x2a03, 0x1a86, 0x0403, 0x10c4, 0x067b, 0x1b4f, 0x239a,
];
/// How long a write, or closing the port, may take.
const LONG: Duration = Duration::from_secs(2);

// web-sys has these only for who builds with a flag of its own, as they may
// still change: this is the little that is used.
#[wasm_bindgen]
extern "C" {
    type WithSerial;
    #[wasm_bindgen(method, getter)]
    fn serial(this: &WithSerial) -> Option<Serial>;

    #[derive(Clone)]
    type Serial;
    #[wasm_bindgen(method, js_name = getPorts)]
    fn get_ports(this: &Serial) -> Promise;
    #[wasm_bindgen(method, js_name = requestPort)]
    fn request_port(this: &Serial, options: &JsValue) -> Promise;

    #[derive(Debug, Clone)]
    type SerialPort;
    #[wasm_bindgen(method, getter)]
    fn connected(this: &SerialPort) -> Option<bool>;
    #[wasm_bindgen(method, getter)]
    fn readable(this: &SerialPort) -> Option<ReadableStream>;
    #[wasm_bindgen(method, getter)]
    fn writable(this: &SerialPort) -> Option<WritableStream>;
    #[wasm_bindgen(method, js_name = getInfo)]
    fn get_info(this: &SerialPort) -> Info;
    #[wasm_bindgen(method)]
    fn open(this: &SerialPort, options: &JsValue) -> Promise;
    #[wasm_bindgen(method)]
    fn close(this: &SerialPort) -> Promise;
    #[wasm_bindgen(method, js_name = setSignals)]
    fn set_signals(this: &SerialPort, signals: &JsValue) -> Promise;

    type Info;
    #[wasm_bindgen(method, getter, js_name = usbVendorId)]
    fn vendor(this: &Info) -> Option<u16>;
    #[wasm_bindgen(method, getter, js_name = usbProductId)]
    fn product(this: &Info) -> Option<u16>;

    /// What a reader answers.
    type Chunk;
    #[wasm_bindgen(method, getter)]
    fn done(this: &Chunk) -> bool;
    #[wasm_bindgen(method, getter)]
    fn value(this: &Chunk) -> Option<Uint8Array>;

    /// What went wrong, as a browser says it.
    type Fault;
    #[wasm_bindgen(method, getter)]
    fn name(this: &Fault) -> Option<String>;
}

/// An object of JavaScript, from how it is written.
fn object(text: &str) -> JsValue {
    JSON::parse(text).unwrap_or_default()
}

fn serial() -> Option<Serial> {
    let navigator = web_sys::window()?.navigator();
    navigator.unchecked_into::<WithSerial>().serial()
}

/// The ports the person let this page use, each known by its place among
/// all there ever were.
#[derive(Debug, Clone, Default)]
pub(crate) struct Page {
    ports: Rc<RefCell<Vec<SerialPort>>>,
}

impl Page {
    /// What a port is called here. A browser tells no name, only that it is
    /// the same one as before.
    fn name(&self, port: &SerialPort) -> String {
        let is_it = |known: &SerialPort| {
            let (known, port): (&JsValue, &JsValue) = (known.as_ref(), port.as_ref());
            known == port
        };
        let mut ports = self.ports.borrow_mut();
        let at = ports.iter().position(is_it).unwrap_or_else(|| {
            ports.push(port.clone());
            ports.len() - 1
        });
        format!("USB {}", at + 1)
    }

    fn port(&self, name: &str) -> Option<SerialPort> {
        let at: usize = name.strip_prefix("USB ")?.parse().ok()?;
        self.ports.borrow().get(at.checked_sub(1)?).cloned()
    }

    async fn found(&self) -> Found {
        let Some(serial) = serial() else {
            return Found {
                hint: Hint::NoWay,
                ..Found::default()
            };
        };
        let ports = JsFuture::from(serial.get_ports()).await;
        let ports = ports.map(|ports| Array::from(&ports)).unwrap_or_default();
        let ports = ports.iter().filter_map(|port| {
            let port: SerialPort = port.unchecked_into();
            let info = port.get_info();
            // One that is on no USB is no board, and one that was unplugged
            // is still among them.
            let (vendor, product) = info.vendor().zip(info.product())?;
            (port.connected() != Some(false)).then(|| Port {
                name: self.name(&port),
                what: What::of(vendor, product, None),
            })
        });
        Found {
            ports: ports.collect(),
            hint: Hint::None,
            asks: true,
        }
    }
}

impl Ports for Page {
    fn look(&self, found: Post<Found>) {
        let page = self.clone();
        spawn_local(async move { found.say(page.found().await) });
    }

    fn ask(&self, picked: Post<String>) {
        let Some(serial) = serial() else {
            return;
        };
        let makers = MAKERS.map(|maker| format!(r#"{{"usbVendorId":{maker}}}"#));
        let filters = format!(r#"{{"filters":[{}]}}"#, makers.join(","));
        // It has to be asked at once, for the click to still count.
        let asked = serial.request_port(&object(&filters));
        let page = self.clone();
        spawn_local(async move {
            // It fails when the person picks none.
            if let Ok(port) = JsFuture::from(asked).await {
                picked.say(page.name(&port.unchecked_into()));
            }
        });
    }

    fn send(&self, port: &str, image: Image, news: Post<News>) {
        let port = self.port(port);
        spawn_local(async move {
            let sent = match port {
                Some(port) => send_to(port, &image, |progress| news.say(News::At(progress))).await,
                None => Err(Trouble::Gone),
            };
            news.say(News::Done(sent));
        });
    }

    fn visit(&self, port: &str, errand: Errand, word: Post<Word>) {
        let port = self.port(port);
        spawn_local(async move {
            let brought = match port {
                Some(port) => visit_to(port, &errand, &|at| word.say(Word::At(at))).await,
                None => Err(Trouble::Gone),
            };
            word.say(Word::Over(brought));
        });
    }

    fn listen(&self, port: &str, baud: u32, typed: Receiver<Vec<u8>>, ear: Ear) {
        let port = self.port(port);
        spawn_local(async move {
            let over = match port {
                Some(port) => hear_from(port, baud, &typed, &ear).await,
                None => Err(Trouble::Gone),
            };
            ear.close(over);
        });
    }
}

async fn hear_from(
    port: SerialPort,
    baud: u32,
    typed: &Receiver<Vec<u8>>,
    ear: &Ear,
) -> Result<(), Trouble> {
    let mut cable = Cable::open(port, baud).await?;
    let over = converse(&mut cable, typed, ear).await;
    cable.close().await;
    over
}

async fn send_to(
    port: SerialPort,
    image: &Image,
    tell: impl FnMut(Progress),
) -> Result<Sent, Trouble> {
    let mut cable = Cable::open(port, BAUD).await?;
    let sent = send(&mut cable, image, tell).await;
    cable.close().await;
    sent.map_err(Trouble::Failed)
}

async fn visit_to(
    port: SerialPort,
    errand: &Errand,
    tell: &impl Fn(At),
) -> Result<Brought, Trouble> {
    let mut cable = Cable::open(port.clone(), BAUD).await?;
    let next = errand::run(&mut cable, errand, tell).await;
    cable.close().await;
    match next? {
        Next::Over(brought) => Ok(brought),
        Next::Hear { baud, time } => {
            let mut cable = Cable::open(port, baud).await?;
            let said = errand::hear(&mut cable, time, tell).await;
            cable.close().await;
            said.map(Brought::Said).map_err(unplugged)
        }
    }
}

/// Why a port did not open.
fn refused(error: JsValue) -> Trouble {
    match error.unchecked_into::<Fault>().name().as_deref() {
        // Open already, by another part of this page.
        Some("InvalidStateError") => Trouble::Busy,
        Some("NotFoundError") => Trouble::Gone,
        _ => {
            let agent = web_sys::window().and_then(|window| window.navigator().user_agent().ok());
            let agent = agent.unwrap_or_default();
            let is_linux = agent.contains("Linux") && !agent.contains("Android");
            Trouble::Refused { is_linux }
        }
    }
}

/// What came through a port and was not read yet.
#[derive(Debug, Default)]
struct Arrived {
    bytes: VecDeque<u8>,
    /// Nothing more comes: the board is gone, or the port was closed.
    is_over: bool,
    /// Who waits for something of this to change.
    waiting: Option<Waker>,
}

impl Arrived {
    fn wake(&mut self) {
        if let Some(waiting) = self.waiting.take() {
            waiting.wake();
        }
    }
}

/// A port that is open.
struct Cable {
    port: SerialPort,
    writer: WritableStreamDefaultWriter,
    /// What reads now. It changes when the browser stumbles on a byte.
    reader: Rc<RefCell<Option<ReadableStreamDefaultReader>>>,
    arrived: Rc<RefCell<Arrived>>,
    start: Instant,
}

impl Cable {
    async fn open(port: SerialPort, baud: u32) -> Result<Self, Trouble> {
        let options = object(&format!(r#"{{"baudRate":{baud},"bufferSize":16384}}"#));
        JsFuture::from(port.open(&options)).await.map_err(refused)?;
        let writer = port.writable().and_then(|stream| stream.get_writer().ok());
        let Some(writer) = writer else {
            let _ = JsFuture::from(port.close()).await;
            return Err(Trouble::Gone);
        };
        // Held from now on, and not only once it is read: a port that is closed
        // at once has to find what to let go of, or it stays open.
        let reader = reader_of(&port);
        let cable = Self {
            port,
            writer,
            reader: Rc::new(RefCell::new(reader.clone())),
            arrived: Rc::default(),
            start: Instant::now(),
        };
        spawn_local(listen(
            cable.port.clone(),
            reader,
            Rc::clone(&cable.reader),
            Rc::clone(&cable.arrived),
        ));
        Ok(cable)
    }

    /// Waits until something came or nothing more does, or for so long.
    async fn hear(&self, wait: Duration) {
        let news = poll_fn(|context| {
            let mut arrived = self.arrived.borrow_mut();
            if arrived.is_over || !arrived.bytes.is_empty() {
                return Poll::Ready(());
            }
            arrived.waiting = Some(context.waker().clone());
            Poll::Pending
        });
        within(wait, news).await;
    }

    /// Gives the port back. A browser keeps it from everyone else, this page
    /// too, until it is closed.
    async fn close(self) {
        self.shut().await;
    }

    /// Closes the port, which a browser does only once nothing holds it.
    async fn shut(&self) {
        let reader = self.reader.borrow_mut().take();
        if let Some(reader) = reader {
            let _ = within(LONG, JsFuture::from(reader.cancel())).await;
        }
        let over = poll_fn(|context| {
            let mut arrived = self.arrived.borrow_mut();
            if arrived.is_over {
                return Poll::Ready(());
            }
            arrived.waiting = Some(context.waker().clone());
            Poll::Pending
        });
        within(LONG, over).await;
        self.writer.release_lock();
        let _ = within(LONG, JsFuture::from(self.port.close())).await;
    }
}

/// What reads a port, when it is open and nothing else reads it.
fn reader_of(port: &SerialPort) -> Option<ReadableStreamDefaultReader> {
    let stream = port.readable().filter(|stream| !stream.locked())?;
    Some(stream.get_reader().unchecked_into())
}

/// Takes in all that comes through a port, until it is closed or gone.
async fn listen(
    port: SerialPort,
    mut first: Option<ReadableStreamDefaultReader>,
    reading: Rc<RefCell<Option<ReadableStreamDefaultReader>>>,
    arrived: Rc<RefCell<Arrived>>,
) {
    // A byte that came garbled ends the stream, and the port has another.
    while let Some(reader) = first.take().or_else(|| reader_of(&port)) {
        *reading.borrow_mut() = Some(reader.clone());
        let was_closed = loop {
            let Ok(chunk) = JsFuture::from(reader.read()).await else {
                break false;
            };
            let chunk: Chunk = chunk.unchecked_into();
            if let Some(bytes) = chunk.value() {
                let mut arrived = arrived.borrow_mut();
                arrived.bytes.extend(bytes.to_vec());
                arrived.wake();
            }
            if chunk.done() {
                break true;
            }
        };
        reader.release_lock();
        if was_closed {
            break;
        }
    }
    reading.borrow_mut().take();
    let mut arrived = arrived.borrow_mut();
    arrived.is_over = true;
    arrived.wake();
}

impl Transport for Cable {
    async fn write(&mut self, bytes: &[u8]) -> Result<(), Lost> {
        let written = self.writer.write_with_chunk(&Uint8Array::from(bytes));
        match within(LONG, JsFuture::from(written)).await {
            Some(Ok(_)) => Ok(()),
            _ => Err(Lost),
        }
    }

    async fn read(&mut self, into: &mut [u8], wait: Duration) -> Result<usize, Lost> {
        self.hear(wait).await;
        let mut arrived = self.arrived.borrow_mut();
        if arrived.bytes.is_empty() && arrived.is_over {
            return Err(Lost);
        }
        let count = into.len().min(arrived.bytes.len());
        for (cell, byte) in into.iter_mut().zip(arrived.bytes.drain(..count)) {
            *cell = byte;
        }
        Ok(count)
    }

    async fn lines(&mut self, on: bool) -> Result<(), Lost> {
        let lines = format!(r#"{{"dataTerminalReady":{on},"requestToSend":{on}}}"#);
        // Some drivers have no such lines, and then the person can press the
        // button of the board. A port that is gone says so when it is read.
        let _ = within(LONG, JsFuture::from(self.port.set_signals(&object(&lines)))).await;
        Ok(())
    }

    async fn rate(&mut self, baud: u32) -> Result<(), Lost> {
        // A browser changes it only by closing the port and opening it again,
        // which asks the person for nothing.
        self.shut().await;
        *self = Self {
            start: self.start,
            ..Self::open(self.port.clone(), baud)
                .await
                .map_err(|_| Lost)?
        };
        Ok(())
    }

    fn clock(&self) -> Duration {
        self.start.elapsed()
    }

    async fn pause(&mut self, time: Duration) {
        sleep(time).await;
    }
}

async fn sleep(time: Duration) {
    let time = i32::try_from(time.as_millis()).unwrap_or(i32::MAX);
    let mut set = |done: Function, _: Function| {
        if let Some(window) = web_sys::window() {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&done, time);
        }
    };
    let _ = JsFuture::from(Promise::new(&mut set)).await;
}

/// What comes of this, or nothing once so long has passed.
async fn within<T>(time: Duration, what: impl Future<Output = T>) -> Option<T> {
    let (mut what, mut late) = (pin!(what), pin!(sleep(time)));
    poll_fn(|context| {
        if let Poll::Ready(done) = what.as_mut().poll(context) {
            return Poll::Ready(Some(done));
        }
        late.as_mut().poll(context).map(|()| None)
    })
    .await
}
