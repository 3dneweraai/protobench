//! The other side of `tools/simavr-bridge/bridge.c`, which has the protocol.

use std::{
    io::{self, Read, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

use protobench_contracts::Hertz;
use protobench_engine_avr::Port;

use crate::Model;

/// The ports the bridge tells of: those of an `ATmega2560`, A to H and J to L.
pub(crate) const PORTS: usize = 11;

/// Where simavr stopped.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct State {
    pub(crate) cycle: u64,
    pub(crate) ports: [Port; PORTS],
    /// It crashed or finished, and will not go on.
    pub(crate) stopped: bool,
    /// The byte a serial port was given to send, by the last instruction, and
    /// which port.
    pub(crate) sent: Option<(usize, u8)>,
}

#[derive(Debug)]
pub(crate) struct Bridge {
    child: Child,
    input: ChildStdin,
    output: ChildStdout,
}

impl Bridge {
    pub(crate) fn start(
        path: &Path,
        model: Model,
        program: &[u8],
        clock: Hertz,
        millivolts: u16,
    ) -> io::Result<Self> {
        let invalid = |_| io::Error::from(io::ErrorKind::InvalidInput);
        let hertz = u32::try_from(clock.get()).map_err(invalid)?;
        let size = u32::try_from(program.len()).map_err(invalid)?;
        let mut child = Command::new(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let missing = || io::Error::from(io::ErrorKind::BrokenPipe);
        let input = child.stdin.take().ok_or_else(missing)?;
        let output = child.stdout.take().ok_or_else(missing)?;
        // From here on, dropping it ends the process.
        let mut bridge = Self {
            child,
            input,
            output,
        };
        let mut hello = b"PBS4".to_vec();
        let mut name = [0; 16];
        for (into, letter) in name.iter_mut().zip(model.name().bytes()) {
            *into = letter;
        }
        hello.extend(name);
        hello.extend(hertz.to_le_bytes());
        hello.extend(u32::from(millivolts).to_le_bytes());
        hello.extend(size.to_le_bytes());
        hello.extend(program);
        bridge.input.write_all(&hello)?;
        Ok(bridge)
    }

    /// Runs to the cycle `until`, with these levels on the pins, after
    /// giving a serial port the byte that `comes`, if any, and the analog
    /// input `volts.0` its millivolts.
    pub(crate) fn run(
        &mut self,
        until: u64,
        levels: [u8; PORTS],
        comes: Option<(u8, u8)>,
        volts: Option<(u8, u16)>,
    ) -> io::Result<State> {
        let mut request = [0; 24];
        request[..8].copy_from_slice(&until.to_le_bytes());
        request[8..19].copy_from_slice(&levels);
        if let Some((port, byte)) = comes {
            (request[19], request[20]) = (port + 1, byte);
        }
        if let Some((input, millivolts)) = volts {
            request[21] = input;
            request[22..].copy_from_slice(&millivolts.to_le_bytes());
        }
        self.input.write_all(&request)?;

        let mut cycle = [0; 8];
        let mut rest = [0; 24];
        self.output.read_exact(&mut cycle)?;
        self.output.read_exact(&mut rest)?;
        Ok(State {
            cycle: u64::from_le_bytes(cycle),
            ports: std::array::from_fn(|n| Port {
                ddr: rest[n],
                port: rest[PORTS + n],
            }),
            stopped: rest[22] & 1 != 0,
            sent: usize::from(rest[22] >> 1)
                .checked_sub(1)
                .map(|port| (port, rest[23])),
        })
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        // It holds nothing worth saving, and may be gone already.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
