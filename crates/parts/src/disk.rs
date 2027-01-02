//! What is on a memory card: its blocks, and the files in them.
//!
//! A card holds blocks of 512 bytes and nothing else. The files are a table
//! and some folders written in those blocks, FAT16, as a computer formats a
//! small card: what is put here is found by a library that reads the blocks,
//! and what that library writes is found here.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use protobench_contracts::{State, Unfit, Value};

/// The bytes of a block.
pub(crate) const BLOCK: usize = 512;
pub(crate) type Block = [u8; BLOCK];

/// A card, to be put in and taken out. Cloned, it is the same card.
#[derive(Clone)]
pub struct Disk(Arc<Shared>);

struct Shared {
    /// How often it was put in and taken out: it is in while this is even.
    turns: AtomicU64,
    blocks: Mutex<Blocks>,
}

/// Those that are not all zeros: the ones it was made with, and over them the
/// ones written since. Only these are of its state.
#[derive(Clone, Default)]
struct Blocks {
    made: BTreeMap<u32, Box<Block>>,
    written: BTreeMap<u32, Box<Block>>,
}

impl fmt::Debug for Disk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Disk")
            .field("is_in", &self.is_in())
            .field("written", &self.lock().written.len())
            .finish_non_exhaustive()
    }
}

/// Only what was written: what it was made with is where it was.
impl State for Disk {
    fn save(&self, to: &mut Vec<u8>) {
        self.0.turns.load(Relaxed).to_state(to);
        let blocks = self.lock();
        blocks.written.len().to_state(to);
        for (n, block) in &blocks.written {
            n.to_state(to);
            to.extend_from_slice(&block[..]);
        }
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        self.0.turns.store(u64::from_state(from)?, Relaxed);
        let mut blocks = self.lock();
        blocks.written.clear();
        for _ in 0..usize::from_state(from)? {
            let n = u32::from_state(from)?;
            let (block, rest) = from.split_first_chunk().ok_or(Unfit)?;
            blocks.written.insert(n, Box::new(*block));
            *from = rest;
        }
        Ok(())
    }
}

/// A file or a folder on a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Where it is, from the first folder on: `LOGS/DAY1.TXT`.
    pub path: String,
    /// How many bytes it has. A folder has none.
    pub size: u32,
    /// Whether it is a folder.
    pub is_folder: bool,
}

/// Why a file cannot be put on a card, or found there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskError {
    /// Not a name of up to eight letters, a dot and up to three more, which
    /// is all the `SD` library of Arduino knows of.
    Name,
    /// There is no more room.
    Full,
    /// There is nothing by that name, or there is a folder where a file was
    /// asked for, or a file where a folder was.
    Missing,
    /// What is on the card is not the file system it was made with.
    Unformatted,
}

impl fmt::Display for DiskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Name => "a name has up to eight letters, a dot and up to three more",
            Self::Full => "there is no more room on the card",
            Self::Missing => "there is no such file on the card",
            Self::Unformatted => "the card is not formatted as it was",
        })
    }
}

impl std::error::Error for DiskError {}

impl Disk {
    /// How many blocks it has: 32 MB, the smallest there is with FAT16 as a
    /// computer formats it.
    pub const BLOCKS: u32 = 65_536;

    /// A card with these files, that nobody wrote on since.
    ///
    /// # Errors
    ///
    /// When a file has a name a card does not take, or they are too much.
    pub fn new<'a>(
        files: impl IntoIterator<Item = (&'a str, &'a [u8])>,
    ) -> Result<Self, DiskError> {
        Ok(Self(Arc::new(Shared {
            turns: AtomicU64::new(0),
            blocks: Mutex::new(Blocks::of(files)?),
        })))
    }

    /// Makes it again, with these files and nothing else. It is the same card
    /// for whoever holds it.
    ///
    /// # Errors
    ///
    /// When a file has a name a card does not take, or they are too much: it is
    /// left as it was.
    pub fn make<'a>(
        &self,
        files: impl IntoIterator<Item = (&'a str, &'a [u8])>,
    ) -> Result<(), DiskError> {
        let blocks = Blocks::of(files)?;
        *self.lock() = blocks;
        Ok(())
    }

    /// Whether it is in its slot.
    pub fn is_in(&self) -> bool {
        self.turns().is_multiple_of(2)
    }

    /// Puts it in its slot, or takes it out. The slot sees it at once.
    pub fn set_in(&self, is_in: bool) {
        if is_in != self.is_in() {
            self.0.turns.fetch_add(1, Relaxed);
        }
    }

    pub(crate) fn turns(&self) -> u64 {
        self.0.turns.load(Relaxed)
    }

    fn lock(&self) -> MutexGuard<'_, Blocks> {
        self.0.blocks.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// All that is on it, each folder before what is in it.
    ///
    /// # Errors
    ///
    /// When it was formatted some other way.
    pub fn entries(&self) -> Result<Vec<Entry>, DiskError> {
        let mut blocks = self.lock();
        let files = Files(&mut blocks);
        files.is_ours()?;
        let mut all = Vec::new();
        files.list(Folder::Root, "", &mut all);
        Ok(all)
    }

    /// The bytes of a file.
    ///
    /// # Errors
    ///
    /// When there is none.
    pub fn read(&self, path: &str) -> Result<Vec<u8>, DiskError> {
        Files(&mut self.lock()).read(path)
    }

    /// Puts a file on it, with the folders it is in. One that is there is
    /// written over.
    ///
    /// # Errors
    ///
    /// When it has a name a card does not take, or is too much.
    pub fn put(&self, path: &str, bytes: &[u8]) -> Result<(), DiskError> {
        let mut blocks = self.lock();
        // All of it, or nothing.
        let before = blocks.written.clone();
        let done = Files(&mut blocks).put(path, bytes);
        if done.is_err() {
            blocks.written = before;
        }
        done
    }

    /// Takes a file off it.
    ///
    /// # Errors
    ///
    /// When there is none.
    pub fn remove(&self, path: &str) -> Result<(), DiskError> {
        Files(&mut self.lock()).remove(path)
    }

    /// As it was made: what was written since is gone.
    pub(crate) fn undo(&self) {
        self.0.turns.store(0, Relaxed);
        self.lock().written.clear();
    }

    pub(crate) fn block(&self, n: u32) -> Block {
        self.lock().read(n)
    }

    pub(crate) fn write(&self, n: u32, block: &Block) {
        self.lock().write(n, block);
    }

    /// Makes zeros of these.
    pub(crate) fn erase(&self, range: RangeInclusive<u32>) {
        let mut blocks = self.lock();
        let Blocks { made, written } = &mut *blocks;
        written.retain(|n, _| !range.contains(n));
        for (n, _) in made.range(range) {
            written.insert(*n, Box::new([0; BLOCK]));
        }
    }

    /// Every byte of it, as a program that copies a whole card finds them.
    pub fn image(&self) -> Vec<u8> {
        let blocks = self.lock();
        (0..Self::BLOCKS).flat_map(|n| blocks.read(n)).collect()
    }
}

impl Blocks {
    /// Those of a card that was just formatted and given these files.
    fn of<'a>(files: impl IntoIterator<Item = (&'a str, &'a [u8])>) -> Result<Self, DiskError> {
        let mut blocks = Self::default();
        format(&mut blocks);
        for (path, bytes) in files {
            Files(&mut blocks).put(path, bytes)?;
        }
        blocks.made = std::mem::take(&mut blocks.written);
        Ok(blocks)
    }

    fn read(&self, n: u32) -> Block {
        let block = self.written.get(&n).or_else(|| self.made.get(&n));
        block.map_or([0; BLOCK], |block| **block)
    }

    fn write(&mut self, n: u32, block: &Block) {
        self.written.insert(n, Box::new(*block));
    }

    fn change(&mut self, n: u32, at: usize, bytes: &[u8]) {
        let mut block = self.read(n);
        block[at..at + bytes.len()].copy_from_slice(bytes);
        self.write(n, &block);
    }
}

/// Where the first and only partition begins, and how many blocks it has.
const FIRST: u32 = 2_048;
const TOTAL: u32 = Disk::BLOCKS - FIRST;
/// The blocks of a cluster, which is the least a file takes.
const CLUSTER: u32 = 4;
/// The blocks of the table that says which cluster comes after which. There
/// are two, one after the other, the same.
const TABLE: u32 = 62;
const TABLES: u32 = FIRST + 1;
/// The first folder, of a size of its own, and then the clusters.
const ROOT: u32 = TABLES + 2 * TABLE;
const ROOT_ENTRIES: u16 = 512;
const DATA: u32 = ROOT + 32;
#[allow(clippy::cast_possible_truncation)]
const CLUSTERS: u16 = ((FIRST + TOTAL - DATA) / CLUSTER) as u16;

/// The end of a file, in the table.
const END: u16 = 0xffff;
/// In a folder, how long an entry is, and what is a folder and what is no
/// file at all.
const ENTRY: usize = 32;
const IS_FOLDER: u8 = 0x10;
const IS_LABEL: u8 = 0x08;
/// The first of January of 2000, at one: what the library writes when nobody
/// tells it the time.
const DAY: [u8; 4] = [0x00, 0x08, 0x21, 0x28];

/// Writes the empty file system on it.
fn format(blocks: &mut Blocks) {
    let mut first = [0; BLOCK];
    // One partition of FAT16, told by its blocks and not by its cylinders.
    first[446..462].copy_from_slice(&[
        0, 0xfe, 0xff, 0xff, 0x04, 0xfe, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0,
    ]);
    first[454..458].copy_from_slice(&FIRST.to_le_bytes());
    first[458..462].copy_from_slice(&TOTAL.to_le_bytes());
    first[510..].copy_from_slice(&[0x55, 0xaa]);
    blocks.write(0, &first);
    blocks.write(FIRST, &boot());
    for table in [TABLES, TABLES + TABLE] {
        blocks.change(table, 0, &[0xf8, 0xff, 0xff, 0xff]);
    }
}

/// The first block of the partition: how it is laid out.
fn boot() -> Block {
    let mut boot = [0; BLOCK];
    let mut at = 0;
    let mut put = |bytes: &[u8]| {
        boot[at..at + bytes.len()].copy_from_slice(bytes);
        at += bytes.len();
    };
    let short = |number: u32| [number.to_le_bytes()[0], number.to_le_bytes()[1]];
    put(&[0xeb, 0x3c, 0x90]);
    put(b"MSDOS5.0");
    put(&short(512));
    // Blocks in a cluster, blocks before the tables, and how many tables.
    put(&[CLUSTER.to_le_bytes()[0], 1, 0, 2]);
    put(&ROOT_ENTRIES.to_le_bytes());
    put(&short(TOTAL));
    put(&[0xf8]);
    put(&short(TABLE));
    // Sectors in a track, heads, and the blocks before the partition.
    put(&[63, 0, 255, 0]);
    put(&FIRST.to_le_bytes());
    put(&[0; 4]);
    put(&[0x80, 0, 0x29]);
    put(&[0x07, 0x20, 0x26, 0x20]);
    put(b"NO NAME    FAT16   ");
    boot[510..].copy_from_slice(&[0x55, 0xaa]);
    boot
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Folder {
    Root,
    /// From this cluster on.
    At(u16),
}

/// Where an entry of a folder is: its block, and where in it.
type Place = (u32, usize);

/// What an entry says.
#[derive(Debug, Clone, Copy)]
struct Told {
    name: [u8; 11],
    is_folder: bool,
    first: u16,
    size: u32,
}

impl Told {
    fn read(entry: &[u8; ENTRY]) -> Self {
        Self {
            name: entry.first_chunk().copied().unwrap_or_default(),
            is_folder: entry[11] & IS_FOLDER != 0,
            first: u16::from_le_bytes([entry[26], entry[27]]),
            size: u32::from_le_bytes([entry[28], entry[29], entry[30], entry[31]]),
        }
    }

    fn entry(&self) -> [u8; ENTRY] {
        let mut entry = [0; ENTRY];
        entry[..11].copy_from_slice(&self.name);
        entry[11] = if self.is_folder { IS_FOLDER } else { 0x20 };
        entry[14..18].copy_from_slice(&DAY);
        entry[18..20].copy_from_slice(&DAY[2..]);
        entry[22..26].copy_from_slice(&DAY);
        entry[26..28].copy_from_slice(&self.first.to_le_bytes());
        entry[28..].copy_from_slice(&self.size.to_le_bytes());
        entry
    }
}

/// The files on some blocks.
struct Files<'a>(&'a mut Blocks);

impl Files<'_> {
    fn is_ours(&self) -> Result<(), DiskError> {
        let is_ours = self.0.read(FIRST)[11..36] == boot()[11..36];
        is_ours.then_some(()).ok_or(DiskError::Unformatted)
    }

    /// What the table says of a cluster: the one after it.
    fn after(&self, cluster: u16) -> u16 {
        let (block, at) = Self::in_table(cluster);
        let block = self.0.read(TABLES + block);
        u16::from_le_bytes([block[at], block[at + 1]])
    }

    fn set_after(&mut self, cluster: u16, after: u16) {
        let (block, at) = Self::in_table(cluster);
        for table in [TABLES, TABLES + TABLE] {
            self.0.change(table + block, at, &after.to_le_bytes());
        }
    }

    fn in_table(cluster: u16) -> (u32, usize) {
        let at = usize::from(cluster) * 2;
        (u32::from(cluster / 256), at % BLOCK)
    }

    /// The clusters from one on, each after the other.
    fn chain(&self, first: u16) -> Vec<u16> {
        let mut chain = Vec::new();
        let mut cluster = first;
        // One that bites its tail ends too.
        while (2..CLUSTERS + 2).contains(&cluster) && chain.len() < usize::from(CLUSTERS) {
            chain.push(cluster);
            cluster = self.after(cluster);
        }
        chain
    }

    fn blocks_of(chain: &[u16]) -> impl Iterator<Item = u32> {
        chain.iter().flat_map(|cluster| {
            let first = DATA + u32::from(cluster - 2) * CLUSTER;
            first..first + CLUSTER
        })
    }

    fn free(&mut self, first: u16) {
        for cluster in self.chain(first) {
            self.set_after(cluster, 0);
        }
    }

    /// Finds so many free clusters and ties them one to the other. Answers
    /// the first, 0 when it was asked for none.
    fn take(&mut self, count: usize) -> Result<u16, DiskError> {
        let free = (2..CLUSTERS + 2).filter(|cluster| self.after(*cluster) == 0);
        let taken: Vec<u16> = free.take(count).collect();
        if taken.len() < count {
            return Err(DiskError::Full);
        }
        let after = taken.iter().skip(1).copied().chain([END]);
        for (cluster, after) in taken.iter().zip(after.collect::<Vec<_>>()) {
            self.set_after(*cluster, after);
        }
        Ok(taken.first().copied().unwrap_or(0))
    }

    fn folder_blocks(&self, folder: Folder) -> Vec<u32> {
        match folder {
            Folder::Root => (ROOT..DATA).collect(),
            Folder::At(first) => Self::blocks_of(&self.chain(first)).collect(),
        }
    }

    /// The entries of a folder that are files or folders, with where each is.
    fn told(&self, folder: Folder) -> Vec<(Place, Told)> {
        let mut told = Vec::new();
        for block in self.folder_blocks(folder) {
            for (n, entry) in self.0.read(block).as_chunks().0.iter().enumerate() {
                match entry[0] {
                    0 => return told,
                    0xe5 | b'.' => {}
                    // Its label, and the pieces of a long name.
                    _ if entry[11] & IS_LABEL != 0 => {}
                    _ => told.push(((block, n * ENTRY), Told::read(entry))),
                }
            }
        }
        told
    }

    fn find(&self, folder: Folder, name: [u8; 11]) -> Option<(Place, Told)> {
        let told = self.told(folder);
        told.into_iter().find(|(_, told)| told.name == name)
    }

    fn list(&self, folder: Folder, path: &str, all: &mut Vec<Entry>) {
        for (_, told) in self.told(folder) {
            let path = format!("{path}{}", written(told.name));
            let inside = format!("{path}/");
            all.push(Entry {
                path,
                size: told.size,
                is_folder: told.is_folder,
            });
            // Eight folders deep is more than a path of the library, and a
            // folder that is inside itself ends.
            if told.is_folder && inside.matches('/').count() < 8 {
                self.list(Folder::At(told.first), &inside, all);
            }
        }
    }

    /// The folder a path goes through, and the name at its end.
    fn walk(&mut self, path: &str, makes: bool) -> Result<(Folder, [u8; 11]), DiskError> {
        self.is_ours()?;
        let mut parts = path.split('/').filter(|part| !part.is_empty());
        let mut name = short(parts.next().ok_or(DiskError::Name)?)?;
        let mut folder = Folder::Root;
        for part in parts {
            let next = short(part)?;
            folder = match self.find(folder, name) {
                Some((_, told)) if told.is_folder => Folder::At(told.first),
                None if makes => self.make_folder(folder, name)?,
                _ => return Err(DiskError::Missing),
            };
            name = next;
        }
        Ok((folder, name))
    }

    fn file(&mut self, path: &str) -> Result<(Place, Told), DiskError> {
        let (folder, name) = self.walk(path, false)?;
        let found = self.find(folder, name);
        found
            .filter(|(_, told)| !told.is_folder)
            .ok_or(DiskError::Missing)
    }

    fn read(&mut self, path: &str) -> Result<Vec<u8>, DiskError> {
        let (_, told) = self.file(path)?;
        let chain = self.chain(told.first);
        let mut bytes: Vec<u8> = Self::blocks_of(&chain)
            .flat_map(|block| self.0.read(block))
            .collect();
        bytes.truncate(usize::try_from(told.size).unwrap_or(usize::MAX));
        Ok(bytes)
    }

    fn remove(&mut self, path: &str) -> Result<(), DiskError> {
        let ((block, at), told) = self.file(path)?;
        self.free(told.first);
        self.0.change(block, at, &[0xe5]);
        Ok(())
    }

    fn put(&mut self, path: &str, bytes: &[u8]) -> Result<(), DiskError> {
        let (folder, name) = self.walk(path, true)?;
        let there = self.find(folder, name);
        if there.is_some_and(|(_, told)| told.is_folder) {
            return Err(DiskError::Missing);
        }
        if let Some((_, told)) = there {
            self.free(told.first);
        }
        let size = u32::try_from(bytes.len()).map_err(|_| DiskError::Full)?;
        let first = self.take(bytes.len().div_ceil(BLOCK * CLUSTER as usize))?;
        let told = Told {
            name,
            is_folder: false,
            first,
            size,
        };
        let chain = self.chain(first);
        let mut left = bytes;
        // What is left of its last cluster is zeros, whatever was there.
        for block in Self::blocks_of(&chain) {
            let (now, rest) = left.split_at(left.len().min(BLOCK));
            let mut whole = [0; BLOCK];
            whole[..now.len()].copy_from_slice(now);
            self.0.write(block, &whole);
            left = rest;
        }
        self.enter(folder, there.map(|(place, _)| place), &told)
    }

    /// Writes an entry in a folder: where it was, or in the first place that
    /// is free.
    fn enter(
        &mut self,
        folder: Folder,
        there: Option<Place>,
        told: &Told,
    ) -> Result<(), DiskError> {
        let place = there.or_else(|| {
            let blocks = self.folder_blocks(folder);
            blocks.into_iter().find_map(|block| {
                let entries = self.0.read(block);
                let mut firsts = entries.iter().step_by(ENTRY);
                let n = firsts.position(|first| matches!(first, 0 | 0xe5))?;
                Some((block, n * ENTRY))
            })
        });
        let (block, at) = match (place, folder) {
            (Some(place), _) => place,
            (None, Folder::Root) => return Err(DiskError::Full),
            // It is full, and grows.
            (None, Folder::At(first)) => {
                let more = self.take(1)?;
                self.wipe(more);
                let last = self.chain(first).last().copied().unwrap_or(first);
                self.set_after(last, more);
                (DATA + u32::from(more - 2) * CLUSTER, 0)
            }
        };
        self.0.change(block, at, &told.entry());
        Ok(())
    }

    fn wipe(&mut self, cluster: u16) {
        for block in Self::blocks_of(&[cluster]) {
            self.0.write(block, &[0; BLOCK]);
        }
    }

    fn make_folder(&mut self, within: Folder, name: [u8; 11]) -> Result<Folder, DiskError> {
        let first = self.take(1)?;
        self.wipe(first);
        let told = |name, first| Told {
            name,
            is_folder: true,
            first,
            size: 0,
        };
        let above = match within {
            Folder::Root => 0,
            Folder::At(first) => first,
        };
        let block = DATA + u32::from(first - 2) * CLUSTER;
        self.0
            .change(block, 0, &told(*b".          ", first).entry());
        self.0
            .change(block, ENTRY, &told(*b"..         ", above).entry());
        self.enter(within, None, &told(name, first))?;
        Ok(Folder::At(first))
    }
}

/// A name as a folder has it: eight letters and three, in capitals and with
/// spaces for the ones that are not there.
fn short(name: &str) -> Result<[u8; 11], DiskError> {
    let (stem, ending) = name.split_once('.').unwrap_or((name, ""));
    let is_letter = |byte: u8| byte.is_ascii_alphanumeric() || b"!#$%&'()-@^_`{}~".contains(&byte);
    let fits = (1..=8).contains(&stem.len())
        && ending.len() <= 3
        && stem.bytes().chain(ending.bytes()).all(is_letter);
    if !fits {
        return Err(DiskError::Name);
    }
    let mut short = [b' '; 11];
    let (first, last) = short.split_at_mut(8);
    for (to, from) in [(first, stem), (last, ending)] {
        for (to, from) in to.iter_mut().zip(from.bytes()) {
            *to = from.to_ascii_uppercase();
        }
    }
    Ok(short)
}

/// The same, as it is written.
fn written(name: [u8; 11]) -> String {
    let (stem, ending) = name.split_at(8);
    let [stem, ending] = [stem, ending].map(|part| String::from_utf8_lossy(part).into_owned());
    let (stem, ending) = (stem.trim_end(), ending.trim_end());
    if ending.is_empty() {
        stem.to_owned()
    } else {
        format!("{stem}.{ending}")
    }
}
