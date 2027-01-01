//! The code of a part that is a WebAssembly module, run by an interpreter.
//!
//! A module imports nothing: there is no call by which it could reach a file,
//! the network, a clock or another part. It has its own memory, up to
//! [`MEMORY`], and so many instructions for each millisecond of the bench,
//! [`EACH`]: one that goes further stops the run, at the same instruction on
//! every computer. What it says to the bench and hears from it is in
//! `docs/part-packages.md`.

mod block;
mod face;
mod globals;
mod legs;
mod shift;
mod slot;
#[cfg(test)]
mod tests;

use std::{
    collections::HashMap,
    fmt,
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
};

use protobench_contracts::{Engine, EngineError, Span, State, Time, Unfit, Value};
use protobench_library::{Code, Ear, INTERFACE, Package};
use wasmi::{
    CompilationMode, Config, EnforcedLimits, Instance, Memory, Module, Store, StoreLimits,
    StoreLimitsBuilder, TrapCode, TypedFunc, WasmParams, WasmResults,
};

use self::{face::Shown, slot::Slot};
use crate::{
    Asked, Disk, Hours, Knob, Moves, Panel, Picture, Pixels, Screen, Steps, Tone,
    works::{Setting, Works},
};

/// The most memory a module has, in bytes.
pub const MEMORY: usize = 1 << 20;
/// The largest a module is, in bytes.
pub const MODULE: usize = 256 << 10;
/// Instructions a part has for each millisecond of the bench.
pub const EACH: u64 = 1_000_000;
/// Instructions it has to start with, as power comes.
pub const STARTS: u64 = 10_000_000;

/// The state of its memory is kept by pieces of so many bytes: those that are
/// as it started are not kept, and a bit for each byte says which others are.
const PIECE: usize = 64;
/// How long its state is, a whole number of times: what is remembered of a run
/// is how each state differs from another byte by byte, and a part with a few
/// bytes more must not move all that comes after it.
const EVEN: usize = 128;

/// The longest a module says why it goes no further.
const WHY: usize = 400;

static MACHINE: LazyLock<wasmi::Engine> = LazyLock::new(|| {
    let mut config = Config::default();
    config
        .consume_fuel(true)
        // Translating a function as it is first called would cost what it is
        // called with, and not again after going back in time.
        .compilation_mode(CompilationMode::Eager)
        .enforced_limits(EnforcedLimits::strict())
        .ignore_custom_sections(true)
        .allow_start_fn(false)
        .set_max_recursion_depth(256)
        .set_max_stack_height(64 << 10);
    config
        .wasm_multi_memory(false)
        .wasm_custom_page_sizes(false)
        .wasm_tail_call(false)
        .wasm_extended_const(false)
        .wasm_wide_arithmetic(false);
    wasmi::Engine::new(&config)
});

/// The modules already read, by where their bytes are: those of a package stay
/// where they are for as long as the program runs.
static MODULES: LazyLock<Mutex<HashMap<(usize, usize), Module>>> = LazyLock::new(Mutex::default);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn module(code: &'static Code) -> Result<Module, String> {
    let at = (code.wasm.as_ptr() as usize, code.wasm.len());
    if let Some(module) = lock(&MODULES).get(&at) {
        return Ok(module.clone());
    }
    let module = read(&code.wasm)?;
    lock(&MODULES).insert(at, module.clone());
    Ok(module)
}

fn read(wasm: &[u8]) -> Result<Module, String> {
    if wasm.len() > MODULE {
        return Err(format!(
            "its code is {} KB, and at most {} fit",
            wasm.len().div_ceil(1024),
            MODULE >> 10
        ));
    }
    let module =
        Module::new(&MACHINE, wasm).map_err(|wrong| format!("its code is not read: {wrong}"))?;
    if let Some(import) = module.imports().next() {
        return Err(format!(
            "its code asks for `{}` of `{}`: a part has nothing but what it is told",
            import.name(),
            import.module()
        ));
    }
    if !globals::is_one_at_most(wasm) {
        return Err(
            "its code keeps more than its stack out of its memory: what is kept in \
                    globals would not go back in time with it"
                .into(),
        );
    }
    Ok(module)
}

/// Whether the code of a part is one the bench can run, tried once.
///
/// # Errors
///
/// Returns what is wrong with it, for whoever wrote it.
pub fn check(id: &str, code: &'static Code) -> Result<(), String> {
    Guest::new(id, code, &[], 0).map(drop)
}

/// What a module exports for the bench to call. One it does not export is
/// what never happens to it.
struct Calls {
    set: Option<TypedFunc<(), ()>>,
    fed: Option<TypedFunc<(i64, i32), ()>>,
    heard: Option<TypedFunc<(i64, i64), ()>>,
    stepped: Option<TypedFunc<(i64, f64), ()>>,
    moved: Option<TypedFunc<(i64, i32), ()>>,
    held: Option<TypedFunc<(i64, i32, i32), ()>>,
    burst: Option<TypedFunc<(i64, i32, i32), ()>>,
    called: Option<TypedFunc<(i64, i32), ()>>,
    take: Option<TypedFunc<(i64, i32), i32>>,
    give: Option<TypedFunc<i64, i32>>,
    released: Option<TypedFunc<i64, ()>>,
    selected: Option<TypedFunc<i64, i32>>,
    swap: Option<TypedFunc<(i64, i32), i32>>,
    deselected: Option<TypedFunc<i64, ()>>,
    pressed: Option<TypedFunc<(i64, i32, i32), ()>>,
    wake: Option<TypedFunc<i64, ()>>,
    pass: Option<TypedFunc<(i64, f64), ()>>,
}

type Limited = Store<StoreLimits>;

fn call_of<P: WasmParams, R: WasmResults>(
    store: &Limited,
    instance: Instance,
    name: &str,
    is_wanted: bool,
) -> Result<Option<TypedFunc<P, R>>, String> {
    if instance.get_export(store, name).is_none() {
        return if is_wanted {
            Err(format!(
                "by what `code` says, it has to export `{name}`, and it does not"
            ))
        } else {
            Ok(None)
        };
    }
    let call = instance.get_typed_func(store, name);
    call.map(Some)
        .map_err(|_| format!("`{name}` does not take and answer what it should"))
}

/// What a leg does: pulled to so many volts above another leg, by so many
/// ohms, or let go.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Pull {
    to: Option<usize>,
    plus: f64,
    ohms: f64,
}

/// A voltage that is nothing to a part while it is from here to there.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Leave {
    is: f64,
    from: f64,
    to: f64,
}

impl Leave {
    fn is_left(&self) -> bool {
        !(self.from..=self.to).contains(&self.is)
    }
}

/// A module on the bench: its memory, and what it last said.
struct Guest {
    id: String,
    code: &'static Code,
    store: Limited,
    memory: Memory,
    calls: Calls,
    /// Where its block is.
    block: usize,
    /// Its memory as it started.
    base: Vec<u8>,
    /// How it is set: so many numbers, and then its choices.
    settings: Vec<f64>,
    numbers: usize,
    /// The millisecond it is spending the instructions of.
    spends: u64,
    /// When a hand last did something to it. What comes of that is not before.
    reached: Time,
    /// The voltages of its legs as it is to see them, and which are high.
    volts: Vec<f64>,
    levels: u64,
    /// The voltages it hears leave where they are nothing to it.
    leaves: Vec<Leave>,
    pulls: Vec<Pull>,
    /// Whether any of its legs was ever pulled.
    is_driving: bool,
    wakes: Option<Time>,
    moves: Moves,
    /// Branches that now resist something else.
    resists: Vec<(usize, f64)>,
    shown: Option<Shown>,
    shows: u32,
    slot: Option<Slot>,
}

impl fmt::Debug for Guest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Guest")
            .field("id", &self.id)
            .field("wakes", &self.wakes)
            .field("pulls", &self.pulls)
            .finish_non_exhaustive()
    }
}

/// A number out of a block. One past the end of it is a zero, which does not
/// happen: the block is checked once.
fn number<const N: usize>(memory: &[u8], at: usize) -> [u8; N] {
    let bytes = memory.get(at..).and_then(|rest| rest.first_chunk());
    bytes.copied().unwrap_or([0; N])
}

impl Guest {
    fn new(
        id: &str,
        code: &'static Code,
        settings: &[f64],
        numbers: usize,
    ) -> Result<Self, String> {
        let module = module(code)?;
        let limits = StoreLimitsBuilder::new()
            .memory_size(MEMORY)
            .table_elements(4096)
            .instances(1)
            .memories(1)
            .tables(4)
            .build();
        let mut store = Store::new(&MACHINE, limits);
        store.limiter(|limits| limits);
        store.set_fuel(STARTS).map_err(|wrong| wrong.to_string())?;
        let instance = Instance::new(&mut store, &module, &[])
            .map_err(|wrong| format!("its code does not start: {wrong}"))?;
        let Some(memory) = instance.get_memory(&store, "memory") else {
            return Err("its code exports no `memory`".into());
        };
        let begins = format!("protobench_{INTERFACE}");
        let begin = instance.get_typed_func::<(), i32>(&store, &begins);
        let begin = begin.map_err(|_| {
            format!("its code exports no `{begins}`, which says where its block is")
        })?;
        let block = begin
            .call(&mut store, ())
            .map_err(|wrong| format!("its code does not start: {}", said(&wrong)))?;
        let block = usize::try_from(block).unwrap_or(usize::MAX);
        let leaves = code
            .hears
            .iter()
            .filter(|ear| matches!(ear, Ear::Leaves(_)));
        let leaves = leaves.count();
        let size = block::SIZE + leaves * block::LEAVE;
        let fits = block.checked_add(size);
        if fits.is_none_or(|end| end > memory.data_size(&store)) || block % 8 != 0 {
            return Err(format!(
                "its block, at {block}, is not {size} bytes of its memory at a multiple of 8"
            ));
        }
        let slot = match call_of::<(), i32>(&store, instance, "slot", code.slot)? {
            Some(slot) if code.slot => {
                let at = slot
                    .call(&mut store, ())
                    .map_err(|wrong| format!("its code does not start: {}", said(&wrong)))?;
                let at = usize::try_from(at).unwrap_or(usize::MAX);
                let end = at.checked_add(slot::SIZE);
                if end.is_none_or(|end| end > memory.data_size(&store)) {
                    let size = slot::SIZE;
                    return Err(format!(
                        "its slot, at {at}, is not {size} bytes of its memory"
                    ));
                }
                let disk = Disk::new([]).map_err(|wrong| wrong.to_string())?;
                Some(Slot { disk, at })
            }
            _ => None,
        };
        let hears = |is: fn(&Ear) -> bool| code.hears.iter().any(is);
        let hears_i2c = hears(|ear| matches!(ear, Ear::I2c(_)));
        let calls = Calls {
            set: call_of(&store, instance, "set", false)?,
            fed: call_of(&store, instance, "fed", false)?,
            heard: call_of(
                &store,
                instance,
                "heard",
                hears(|ear| matches!(ear, Ear::Level { .. })),
            )?,
            stepped: call_of(
                &store,
                instance,
                "stepped",
                hears(|ear| matches!(ear, Ear::Step { .. })),
            )?,
            moved: call_of(
                &store,
                instance,
                "moved",
                hears(|ear| matches!(ear, Ear::Volts { .. })),
            )?,
            held: call_of(
                &store,
                instance,
                "held",
                hears(|ear| matches!(ear, Ear::Held { .. })),
            )?,
            burst: call_of(
                &store,
                instance,
                "burst",
                hears(|ear| matches!(ear, Ear::Pulses { .. })),
            )?,
            called: call_of(&store, instance, "called", false)?,
            take: call_of(&store, instance, "take", hears_i2c)?,
            give: call_of(&store, instance, "give", hears_i2c)?,
            released: call_of(&store, instance, "released", false)?,
            selected: call_of(&store, instance, "selected", false)?,
            swap: call_of(
                &store,
                instance,
                "swap",
                hears(|ear| matches!(ear, Ear::Spi { .. })),
            )?,
            deselected: call_of(&store, instance, "deselected", false)?,
            wake: call_of(
                &store,
                instance,
                "wake",
                hears(|ear| matches!(ear, Ear::Leaves(_))),
            )?,
            pressed: call_of(&store, instance, "pressed", code.keys)?,
            pass: call_of(&store, instance, "pass", code.passes)?,
        };
        let base = memory.data(&store).to_vec();
        let mut guest = Self {
            id: id.to_owned(),
            code,
            store,
            memory,
            calls,
            block,
            base,
            settings: settings.to_vec(),
            numbers,
            spends: 0,
            reached: Time::ZERO,
            volts: vec![0.0; block::LEGS],
            levels: 0,
            leaves: vec![Leave::default(); leaves],
            pulls: vec![Pull::default(); block::LEGS],
            is_driving: false,
            wakes: Some(Time::ZERO),
            moves: Moves::default(),
            resists: Vec::new(),
            shown: code.shows.map(Shown::new),
            shows: 0,
            slot,
        };
        guest
            .set(settings)
            .map_err(|wrong| format!("its code does not start: {wrong}"))?;
        Ok(guest)
    }

    /// Back to power-on.
    fn restart(&mut self) -> Result<(), String> {
        let mut fresh = Self::new(&self.id, self.code, &self.settings, self.numbers)?;
        // Whoever holds what it shows goes on seeing it, and its legs are as
        // they were.
        fresh.shown = self.shown.take();
        // The same card, as it was made.
        if let (Some(slot), Some(was)) = (&mut fresh.slot, self.slot.take()) {
            was.disk.undo();
            slot.disk = was.disk;
        }
        fresh.volts = std::mem::take(&mut self.volts);
        fresh.levels = self.levels;
        for (leave, was) in fresh.leaves.iter_mut().zip(&self.leaves) {
            leave.is = was.is;
        }
        *self = fresh;
        self.show().map_err(|wrong| wrong.to_string())
    }

    /// Lets it spend what each millisecond has.
    fn at(&mut self, at: Time) -> Result<(), EngineError> {
        let now = at.as_ps() / Span::from_ms(1).as_ps();
        if now != self.spends {
            self.spends = now;
            self.fill()?;
        }
        Ok(())
    }

    fn fill(&mut self) -> Result<(), EngineError> {
        let filled = self.store.set_fuel(EACH);
        filled.map_err(|wrong| EngineError::Failed(wrong.to_string()))
    }

    /// Writes what it is to see now.
    fn tell(&mut self) {
        let block = self.block;
        let memory = self.memory.data_mut(&mut self.store);
        let size = block::SIZE + self.leaves.len() * block::LEAVE;
        let Some(memory) = memory.get_mut(block..block + size) else {
            return;
        };
        let (volts, _) = memory[block::VOLTS..].as_chunks_mut::<8>();
        for (told, volts) in volts.iter_mut().zip(&self.volts) {
            *told = volts.to_le_bytes();
        }
        for (n, leave) in self.leaves.iter().enumerate() {
            let at = block::LEAVES + n * block::LEAVE;
            memory[at..at + 8].copy_from_slice(&leave.is.to_le_bytes());
        }
        memory[block::LEVELS..block::LEVELS + 8].copy_from_slice(&self.levels.to_le_bytes());
        if let Some(slot) = &self.slot {
            slot.tell(self.memory.data_mut(&mut self.store));
        }
    }

    /// Reads what it said, after a call that ended.
    fn heed(&mut self) -> Result<(), EngineError> {
        let block = self.block;
        let memory = self.memory.data_mut(&mut self.store);
        let long = i32::from_le_bytes(number(memory, block + block::REFUSES + 4));
        if long != 0 {
            let at = i32::from_le_bytes(number(memory, block + block::REFUSES));
            let why = usize::try_from(at).ok().and_then(|at| memory.get(at..));
            let long = usize::try_from(long).unwrap_or(0).min(WHY);
            let why = why.map_or(&[][..], |why| &why[..long.min(why.len())]);
            let why = String::from_utf8_lossy(why).replace(char::is_control, " ");
            return Err(EngineError::Unsupported(why));
        }
        if let Some(slot) = &self.slot {
            slot.heed(memory)?;
        }
        let wakes = i64::from_le_bytes(number(memory, block + block::WAKES));
        self.wakes = u64::try_from(wakes).ok().map(Time::from_ps);
        for (n, leave) in self.leaves.iter_mut().enumerate() {
            let at = block + block::LEAVES + n * block::LEAVE;
            [leave.from, leave.to] =
                [8, 16].map(|past| f64::from_le_bytes(number(memory, at + past)));
        }
        let [angle, speed, pulled] = std::array::from_fn(|n| {
            let told = f64::from_le_bytes(number(memory, block + block::MOVES + n * 8));
            if told.is_finite() { told } else { 0.0 }
        });
        self.moves = Moves::new(angle, speed, pulled != 0.0);
        let mut driven = u64::from_le_bytes(number(memory, block + block::DRIVEN));
        if driven != 0 {
            memory[block + block::DRIVEN..][..8].fill(0);
        }
        while driven != 0 {
            let leg = driven.trailing_zeros() as usize;
            driven &= driven - 1;
            if let Some(pull) = self.pulls.get_mut(leg) {
                *pull = pull_of(memory, block, leg);
                // What is no number goes over none of these.
                let can_be = pull.ohms > 0.0 && pull.plus.is_finite();
                if pull.to.is_some() && !can_be {
                    let wrong = "it pulls a leg by what is no resistance or no voltage";
                    return Err(EngineError::Failed(wrong.into()));
                }
                self.is_driving |= pull.to.is_some();
            }
        }
        let mut resists = u64::from_le_bytes(number(memory, block + block::RESISTS));
        if resists != 0 {
            memory[block + block::RESISTS..][..8].fill(0);
        }
        while resists != 0 {
            let branch = resists.trailing_zeros() as usize;
            resists &= resists - 1;
            let ohms = f64::from_le_bytes(number(memory, block + block::OHMS + branch * 8));
            if ohms.is_nan() || ohms <= 0.0 {
                let wrong = "a branch of it resists by what is no resistance";
                return Err(EngineError::Failed(wrong.into()));
            }
            self.resists.push((branch, ohms));
        }
        if u32::from_le_bytes(number(memory, block + block::SHOWN + 4)) != self.shows {
            self.show()?;
        }
        Ok(())
    }

    /// Shows what it says it shows.
    fn show(&mut self) -> Result<(), EngineError> {
        let memory = self.memory.data(&self.store);
        self.shows = u32::from_le_bytes(number(memory, self.block + block::SHOWN + 4));
        let (Some(shown), Some(face)) = (&mut self.shown, self.code.shows) else {
            return Ok(());
        };
        let wrong = |_: Unfit| EngineError::Failed("it shows what is nothing to see".into());
        if self.shows == 0 {
            return shown.clear(face).map_err(wrong);
        }
        let at = i32::from_le_bytes(number(memory, self.block + block::SHOWN));
        let from = usize::try_from(at).ok().and_then(|at| memory.get(at..));
        let from = from.and_then(|from| from.get(..shown.size()));
        shown.show(from.ok_or(Unfit).map_err(wrong)?).map_err(wrong)
    }

    /// The picture that is in its memory now. One that said nothing of it yet is
    /// dark.
    fn picture(&self, [across, down]: [usize; 2]) -> Picture {
        let memory = self.memory.data(&self.store);
        let at = i32::from_le_bytes(number(memory, self.block + block::SHOWN));
        let from = usize::try_from(at).ok().and_then(|at| memory.get(at..));
        let told = from.filter(|_| self.shows != 0);
        let told = told.and_then(|from| Picture::read(across, down, from));
        told.unwrap_or_else(|| Picture::dark(across, down))
    }

    /// Calls it, if it is there to be called, and reads what it said.
    fn call<P: WasmParams, R: WasmResults>(
        &mut self,
        which: impl Fn(&Calls) -> Option<&TypedFunc<P, R>>,
        with: P,
    ) -> Result<Option<R>, EngineError> {
        let Some(call) = which(&self.calls).copied() else {
            return Ok(None);
        };
        self.tell();
        let answer = call
            .call(&mut self.store, with)
            .map_err(|wrong| said(&wrong))?;
        self.heed()?;
        Ok(Some(answer))
    }

    /// A hand set it.
    fn set(&mut self, settings: &[f64]) -> Result<(), EngineError> {
        settings.clone_into(&mut self.settings);
        let block = self.block;
        let memory = self.memory.data_mut(&mut self.store);
        let (numbers, choices) = settings.split_at(self.numbers.min(settings.len()));
        for (n, at) in numbers.iter().take(block::SETTINGS).enumerate() {
            memory[block + block::SET + n * 8..][..8].copy_from_slice(&at.to_le_bytes());
        }
        for (n, at) in choices.iter().take(block::CHOICES).enumerate() {
            // The place of a choice: small, and whole.
            #[allow(clippy::cast_possible_truncation)]
            let nth = *at as i32;
            memory[block + block::CHOSEN + n * 4..][..4].copy_from_slice(&nth.to_le_bytes());
        }
        self.call(|calls| calls.set.as_ref(), ()).map(drop)
    }

    fn wake(&mut self, at: Time) -> Result<(), EngineError> {
        self.at(at)?;
        self.wakes = None;
        self.call(|calls| calls.wake.as_ref(), ps(at)).map(drop)
    }

    /// Where the pulses of a burst go, and how many fit.
    fn pulses(&self) -> (usize, usize) {
        let memory = self.memory.data(&self.store);
        let [at, most] = [0, 4].map(|n| {
            let told = i32::from_le_bytes(number(memory, self.block + block::PULSES + n));
            usize::try_from(told).unwrap_or(0)
        });
        // Outside its memory there is room for none.
        let at = at.min(memory.len());
        let room = (memory.len() - at) / 8;
        (at, most.min(room))
    }

    /// Writes the pulses of a burst, and tells of them.
    fn burst(&mut self, at: Time, pulses: &[u64], rests: bool) -> Result<(), EngineError> {
        self.at(at)?;
        let (to, room) = self.pulses();
        let memory = self.memory.data_mut(&mut self.store);
        let count = pulses.len().min(room);
        let (words, _) = memory[to..].as_chunks_mut::<8>();
        for (word, pulse) in words.iter_mut().zip(&pulses[..count]) {
            *word = pulse.to_le_bytes();
        }
        let count = i32::try_from(count).unwrap_or(i32::MAX);
        let with = (ps(at), count, i32::from(rests));
        self.call(|calls| calls.burst.as_ref(), with).map(drop)
    }
}

fn pull_of(memory: &[u8], block: usize, leg: usize) -> Pull {
    let at = block + block::DRIVES + leg * block::DRIVE;
    let to = i32::from_le_bytes(number(memory, at));
    Pull {
        to: usize::try_from(to).ok().and_then(|to| to.checked_sub(1)),
        plus: f64::from_le_bytes(number(memory, at + 8)),
        ohms: f64::from_le_bytes(number(memory, at + 16)),
    }
}

fn ps(at: Time) -> i64 {
    i64::try_from(at.as_ps()).unwrap_or(i64::MAX)
}

/// Why a call did not end.
fn said(wrong: &wasmi::Error) -> EngineError {
    match wrong.as_trap_code() {
        Some(TrapCode::OutOfFuel) => EngineError::Failed(format!(
            "its code takes more than the {EACH} instructions a part has for a millisecond of the \
             bench"
        )),
        _ => EngineError::Failed(format!("its code broke: {wrong}")),
    }
}

/// Its memory, by the bytes that are not as it started: of each piece with
/// some, which ones and what they are. What it shows, what its legs do and when
/// it wakes are in there too.
impl State for Guest {
    fn save(&self, to: &mut Vec<u8>) {
        let from = to.len();
        self.spends.to_state(to);
        self.store.get_fuel().unwrap_or(0).to_state(to);
        self.settings.to_state(to);
        let memory = self.memory.data(&self.store);
        memory.len().to_state(to);
        let count = to.len();
        0_u32.to_state(to);
        let mut kept = 0_u32;
        // A page of memory is a whole number of pieces.
        for (n, piece) in memory.as_chunks::<PIECE>().0.iter().enumerate() {
            // What it grew started as zeros.
            let was = self.base[(n * PIECE).min(self.base.len())..]
                .first_chunk()
                .unwrap_or(&[0; PIECE]);
            if was == piece {
                continue;
            }
            n.to_state(to);
            let which = to.len();
            0_u64.to_state(to);
            let mut changed = 0_u64;
            for (bit, (byte, was)) in piece.iter().zip(was).enumerate() {
                if byte != was {
                    changed |= 1 << bit;
                    to.push(*byte);
                }
            }
            to[which..which + 8].copy_from_slice(&changed.to_le_bytes());
            kept += 1;
        }
        to[count..count + 4].copy_from_slice(&kept.to_le_bytes());
        if let Some(slot) = &self.slot {
            slot.disk.save(to);
        }
        to.resize(from + (to.len() - from).next_multiple_of(EVEN), 0);
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        let all = from.len();
        let spends = u64::from_state(from)?;
        let fuel = u64::from_state(from)?;
        self.settings = Vec::from_state(from)?;
        let long = usize::from_state(from)?;
        if self.memory.data_size(&self.store) != long {
            // A memory grows and never shrinks.
            self.restart().map_err(|_| Unfit)?;
            let more = long
                .checked_sub(self.memory.data_size(&self.store))
                .ok_or(Unfit)?;
            let pages = u64::try_from(more >> 16).map_err(|_| Unfit)?;
            self.memory
                .grow(&mut self.store, pages)
                .map_err(|_| Unfit)?;
        }
        let memory = self.memory.data_mut(&mut self.store);
        let (known, grown) = memory.split_at_mut_checked(self.base.len()).ok_or(Unfit)?;
        known.copy_from_slice(&self.base);
        grown.fill(0);
        for _ in 0..u32::from_state(from)? {
            let at = usize::from_state(from)?.checked_mul(PIECE).ok_or(Unfit)?;
            let piece = memory.get_mut(at..).ok_or(Unfit)?;
            let piece = piece.first_chunk_mut::<PIECE>().ok_or(Unfit)?;
            let changed = u64::from_state(from)?;
            for (bit, byte) in piece.iter_mut().enumerate() {
                if changed >> bit & 1 == 1 {
                    let (is, rest) = from.split_first().ok_or(Unfit)?;
                    *byte = *is;
                    *from = rest;
                }
            }
        }
        if let Some(slot) = &mut self.slot {
            slot.disk.restore(from)?;
        }
        let read = all - from.len();
        *from = from
            .get(read.next_multiple_of(EVEN) - read..)
            .ok_or(Unfit)?;
        let block = self.block;
        self.is_driving = false;
        for (leg, pull) in self.pulls.iter_mut().enumerate() {
            *pull = pull_of(memory, block, leg);
            self.is_driving |= pull.to.is_some();
        }
        self.resists.clear();
        self.shows = 0;
        self.show().map_err(|_| Unfit)?;
        self.heed().map_err(|_| Unfit)?;
        self.spends = spends;
        self.store.set_fuel(fuel).map_err(|_| Unfit)
    }
}

/// The code of a part, on the bench.
#[derive(Debug)]
pub(crate) struct Coded {
    guest: Arc<Mutex<Guest>>,
    /// What it shows, which the module keeps up to date.
    shown: Option<Shown>,
    disk: Option<Disk>,
    code: &'static Code,
    legs: usize,
}

impl Coded {
    /// The code of a part, set so.
    pub(crate) fn new(
        package: &Package,
        code: &'static Code,
        settings: &[Setting],
    ) -> Result<Self, String> {
        let (legs, numbers) = (package.legs.len(), package.settings.len());
        let id = code.told_as.as_deref().unwrap_or(&package.id);
        Self::with(id, code, legs, settings, numbers)
    }

    /// The code of the part `id`, which has so many legs, and so many numbers
    /// among its settings.
    fn with(
        id: &str,
        code: &'static Code,
        legs: usize,
        settings: &[Setting],
        numbers: usize,
    ) -> Result<Self, String> {
        let settings: Vec<f64> = settings.iter().map(|(_, at)| *at).collect();
        let guest = Guest::new(id, code, &settings, numbers)?;
        Ok(Self {
            shown: guest.shown.clone(),
            disk: guest.slot.as_ref().map(|slot| slot.disk.clone()),
            guest: Arc::new(Mutex::new(guest)),
            code,
            legs,
        })
    }
}

impl State for Coded {
    fn save(&self, to: &mut Vec<u8>) {
        lock(&self.guest).save(to);
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        lock(&self.guest).restore(from)
    }
}

impl Works for Coded {
    fn engine(&self) -> Option<Box<dyn Engine>> {
        // One that only moves as time goes by needs none, and burns as any
        // other circuit does.
        if self.code.passes && self.code.hears.is_empty() && self.code.fed.is_none() {
            return None;
        }
        let guest = Arc::clone(&self.guest);
        Some(Box::new(legs::Legs::new(guest, self.code, self.legs)))
    }

    fn set(&mut self, settings: &[Setting]) -> Result<(), EngineError> {
        let settings: Vec<f64> = settings.iter().map(|(_, at)| *at).collect();
        lock(&self.guest).set(&settings)
    }

    fn reach(&mut self, at: Time) {
        lock(&self.guest).reached = at;
    }

    fn press(&mut self, at: Time, key: usize, is_down: bool) -> Result<(), EngineError> {
        self.reach(at);
        let mut guest = lock(&self.guest);
        guest.at(at)?;
        let key = i32::try_from(key).unwrap_or(-1);
        let with = (ps(at), key, i32::from(is_down));
        guest.call(|calls| calls.pressed.as_ref(), with).map(drop)
    }

    fn is_restless(&self) -> bool {
        self.code.passes
    }

    fn pass(
        &mut self,
        span: Span,
        volts: f64,
        now: &mut Vec<(usize, f64)>,
    ) -> Result<(), EngineError> {
        let mut guest = lock(&self.guest);
        guest.fill()?;
        let with = (ps(Time::ZERO + span), volts);
        guest.call(|calls| calls.pass.as_ref(), with)?;
        now.append(&mut guest.resists);
        Ok(())
    }

    fn moves(&self) -> Moves {
        lock(&self.guest).moves
    }

    fn screen(&self) -> Option<&Screen> {
        match &self.shown {
            Some(Shown::Characters(screen)) => Some(screen),
            _ => None,
        }
    }

    fn panel(&self) -> Option<&Panel> {
        match &self.shown {
            Some(Shown::Dots(panel)) => Some(panel),
            _ => None,
        }
    }

    fn picture(&self) -> Option<Picture> {
        match self.shown {
            Some(Shown::Picture(size)) => Some(lock(&self.guest).picture(size)),
            _ => None,
        }
    }

    fn disk(&self) -> Option<&Disk> {
        self.disk.as_ref()
    }

    fn pixels(&self) -> Option<&Pixels> {
        match &self.shown {
            Some(Shown::Lights(pixels)) => Some(pixels),
            _ => None,
        }
    }

    fn tone(&self) -> Option<&Tone> {
        match &self.shown {
            Some(Shown::Tone(tone)) => Some(tone),
            _ => None,
        }
    }

    fn asked(&self) -> Option<&Asked> {
        match &self.shown {
            Some(Shown::Asked(asked)) => Some(asked),
            Some(Shown::Hours(hours)) => Some(hours.asked()),
            _ => None,
        }
    }

    fn knob(&self) -> Option<Knob> {
        // This one is not shared: it is asked of the module.
        match lock(&self.guest).shown {
            Some(Shown::Knob(knob)) => Some(knob),
            _ => None,
        }
    }

    fn steps(&self) -> Option<Steps> {
        // Nor is this one.
        match lock(&self.guest).shown {
            Some(Shown::Steps(steps)) => Some(steps),
            _ => None,
        }
    }

    fn clock(&self) -> Option<&Hours> {
        match &self.shown {
            Some(Shown::Hours(hours)) => Some(hours),
            _ => None,
        }
    }
}
