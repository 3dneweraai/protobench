use super::{Bus, Cpu, Left, Pieces, Refused};

/// 64 KB of memory at 0x40000000 and a port at 0x60000000 that says the cycle
/// it was read at, and turns what is around when written.
struct Desk {
    memory: Vec<u8>,
    wrote: Vec<(u32, u64)>,
    is_turned: bool,
}

const BASE: u32 = 0x4000_0000;

impl Desk {
    fn new(code: &[u32]) -> Self {
        let mut memory: Vec<u8> = code.iter().flat_map(|word| word.to_le_bytes()).collect();
        memory.resize(0x1_0000, 0);
        Self {
            memory,
            wrote: Vec::new(),
            is_turned: false,
        }
    }
}

impl Bus for Desk {
    fn code(&self, at: u32) -> Option<u32> {
        self.near(at).map(u32::from_le_bytes)
    }

    fn near<const N: usize>(&self, at: u32) -> Option<[u8; N]> {
        let at = at.wrapping_sub(BASE) as usize;
        self.memory.get(at..)?.first_chunk().copied()
    }

    fn keep<const N: usize>(&mut self, at: u32, bytes: [u8; N]) -> bool {
        let at = at.wrapping_sub(BASE) as usize;
        let Some(place) = self.memory.get_mut(at..).and_then(<[u8]>::first_chunk_mut) else {
            return false;
        };
        *place = bytes;
        true
    }

    fn read(&mut self, at: u32, _: u32, cycle: u64) -> Result<u32, Refused> {
        match at {
            0x6000_0000 => Ok(u32::try_from(cycle).unwrap()),
            0x6000_0004 => Err(Refused::Unsupported("the port beside".into())),
            _ => Err(Refused::Absent),
        }
    }

    fn write(&mut self, at: u32, _: u32, value: u32, cycle: u64) -> Result<(), Refused> {
        if at != 0x6000_0000 {
            return Err(Refused::Absent);
        }
        self.wrote.push((value, cycle));
        self.is_turned = true;
        Ok(())
    }

    fn turned(&mut self) -> bool {
        std::mem::take(&mut self.is_turned)
    }

    fn rewritten(&mut self) -> bool {
        false
    }

    fn runs(&mut self, _: u32, _: u32) {}
}

/// Counts to 1000 in a register through a load, a multiplication and a
/// branch, telling the port every time, for ever.
const COUNTS: [u32; 10] = [
    0x6000_0537, // lui a0, 0x60000
    0x4000_85b7, // lui a1, 0x40008
    0x0005_a603, // lw a2, 0(a1)
    0x0016_0613, // addi a2, a2, 1
    0x02c6_06b3, // mul a3, a2, a2
    0x00c5_a023, // sw a2, 0(a1)
    0x0005_2703, // lw a4, 0(a0)
    0x00e5_a223, // sw a4, 4(a1)
    0x00d5_2023, // sw a3, 0(a0)
    0xfe5f_f06f, // j -28
];

/// Runs to `end`, never asking for more than `slice` cycles at a time.
fn run(slice: u64, end: u64) -> (Desk, Cpu) {
    let (mut desk, mut cpu, mut pieces) = (Desk::new(&COUNTS), Cpu::new(BASE), Pieces::new());
    let mut until = 0;
    while until < end {
        until = (until + slice).min(end);
        while pieces.run(&mut cpu, &mut desk, until) == Left::Turned {}
    }
    (desk, cpu)
}

#[test]
fn how_a_run_is_cut_changes_nothing() {
    let (whole, cpu) = run(u64::MAX, 20_000);
    assert!(whole.wrote.len() > 1_000);
    assert_eq!(whole.wrote[2].0, 9);
    for slice in [1, 2, 3, 7, 64, 1_009] {
        let (desk, other) = run(slice, 20_000);
        assert!(desk.wrote == whole.wrote, "cut in {slice}");
        assert!(desk.memory == whole.memory, "cut in {slice}");
        assert!(other.bytes() == cpu.bytes(), "cut in {slice}");
    }
}

#[test]
fn what_is_not_simulated_stops_before_it_is_done() {
    // lui a0, 0x60000; lw a1, 4(a0)
    let mut desk = Desk::new(&[0x6000_0537, 0x0045_2583]);
    let (mut cpu, mut pieces) = (Cpu::new(BASE), Pieces::new());
    let left = pieces.run(&mut cpu, &mut desk, 100);
    assert_eq!(left, Left::Unsupported("the port beside".into()));
    assert_eq!(cpu.pc, BASE + 4);
}
