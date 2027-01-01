//! What the Wi-Fi of the ESP32 has elsewhere than the other chips, and in front
//! of a frame that came. Espressif documents none of it: it is taken from
//! esp32sim (<https://github.com/mikroverk/esp32sim>), file `esp32/src/wifi.rs`,
//! Copyright (c) 2026 Joakim Eriksson, Alice and Mattia Fiumara, under the MIT
//! license, whose text is in `licenses/esp32sim.txt`.

use crate::blocks::wifi::{Clock, FrontShape, Shape};

const fn clock(n: u32, told: u32, from: u32) -> Clock {
    Clock {
        tells: 1 << n,
        sets: 1 << (6 + n),
        told,
        from,
    }
}

pub(super) static WIFI: Shape = Shape {
    queues: 5,
    first: 0xd20,
    result: (0x1270, 60),
    events: (0xc48, 0xc4c),
    let_through: Some(0xc40),
    errors: (0xcc0, 0xcbc),
    done: (0xcc8, 0xcc4),
    power: None,
    ready: 0xd24,
    now: Some(0xc00),
    clock: 0x2010,
    clocks: &[
        clock(0, 0x2014, 0x2024),
        clock(1, 0x2054, 0x2060),
        clock(2, 0x2090, 0x209c),
    ],
    received: 1 << 24 | 1 << 5 | 1 << 2,
    is_told: true,
    memory: 0x3ff0_0000,
    header,
};

pub(super) static FRONT: FrontShape = FrontShape {
    measure: 0x7c,
    measured: 0x7c,
    over: 31,
};

/// It is for the station, and the signal is -40 dBm, told from -96 on; the
/// noise and the channel; when it came; how long it is.
fn header(channel: u32, now: u32, len: u32) -> Vec<u32> {
    vec![1 << 28 | 0x38, 0, channel << 16 | 0xa6, now, 0, 0, len]
}
