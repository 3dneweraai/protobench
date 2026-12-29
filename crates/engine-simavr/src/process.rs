//! The other side of `tools/simavr-bridge/bridge.c`, which has the protocol.

use std::{
    io::{self, Read, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

use protobench_contracts::Hertz;
use protobench_engine_avr::Port;

/// Where simavr stopped.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct State {
    pub(crate) cycle: u64,
    pub(crate) ports: [Port; 3],
    /// It crashed or finished, and will not go on.
    pub(crate) stopped: bool,
    /// The byte the serial port was given to send, by the last instruction.
    pub(crate) sent: Option<u8>,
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
        let mut hello = b"PBS3".to_vec();
        hello.extend(hertz.to_le_bytes());
        hello.extend(u32::from(millivolts).to_le_bytes());
        hello.extend(size.to_le_bytes());
        hello.extend(program);
        bridge.input.write_all(&hello)?;
        Ok(bridge)
    }

    /// Runs to the cycle `until`, with these levels on the pins, after
    /// giving the serial port the byte that `comes`, if any, and the analog
    /// input `volts.0` its millivolts.
    pub(crate) fn run(
        &mut self,
        until: u64,
        levels: [u8; 3],
        comes: Option<u8>,
        volts: Option<(u8, u16)>,
    ) -> io::Result<State> {
        let mut request = [0; 16];
        request[..8].copy_from_slice(&until.to_le_bytes());
        request[8..11].copy_from_slice(&levels);
        request[11] = u8::from(comes.is_some());
        request[12] = comes.unwrap_or(0);
        if let Some((input, millivolts)) = volts {
            request[13] = input;
            request[14..].copy_from_slice(&millivolts.to_le_bytes());
        }
        self.input.write_all(&request)?;

        let mut cycle = [0; 8];
        let mut rest = [0; 8];
        self.output.read_exact(&mut cycle)?;
        self.output.read_exact(&mut rest)?;
        Ok(State {
            cycle: u64::from_le_bytes(cycle),
            ports: [0, 1, 2].map(|n| Port {
                ddr: rest[n],
                port: rest[3 + n],
            }),
            stopped: rest[6] & 1 != 0,
            sent: (rest[6] & 2 != 0).then_some(rest[7]),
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
