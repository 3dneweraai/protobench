//! The C side: `sharedspice.h`, as far as it is used here.

use std::{
    ffi::{CStr, CString, c_char, c_double, c_int, c_short, c_void},
    path::Path,
    ptr,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU32, Ordering},
    },
};

use libloading::Library;

type SendChar = unsafe extern "C" fn(*mut c_char, c_int, *mut c_void) -> c_int;
type Exit = unsafe extern "C" fn(c_int, bool, bool, c_int, *mut c_void) -> c_int;
type Init = unsafe extern "C" fn(
    Option<SendChar>,
    *const c_void,
    Option<Exit>,
    *const c_void,
    *const c_void,
    *const c_void,
    *mut c_void,
) -> c_int;
type Command = unsafe extern "C" fn(*mut c_char) -> c_int;
type Load = unsafe extern "C" fn(*mut *mut c_char) -> c_int;
type Vector = unsafe extern "C" fn(*mut c_char) -> *mut VectorInfo;

/// `struct vector_info`.
#[repr(C)]
struct VectorInfo {
    name: *mut c_char,
    kind: c_int,
    flags: c_short,
    real: *mut c_double,
    complex: *mut c_void,
    length: c_int,
}

/// What ngspice said since it was last asked to do something.
#[derive(Debug, Default)]
struct Said {
    lines: Vec<String>,
    /// It asked to be unloaded, which it does when it breaks.
    gone: bool,
}

/// One ngspice. It keeps everything in globals, so each needs a library of its
/// own: a copy of the file, which the system loads as another library.
#[derive(Debug)]
pub(crate) struct Spice {
    command: Command,
    load: Load,
    vector: Vector,
    /// ngspice holds a pointer to it: boxed, so it never moves.
    said: Box<Mutex<Said>>,
    /// Never read, only kept: the pointers above are into it.
    _library: Library,
}

unsafe extern "C" fn heard(text: *mut c_char, _: c_int, said: *mut c_void) -> c_int {
    // SAFETY: ngspice passes a C string, valid during the call, and the pointer
    // given to `ngSpice_Init`, which is the `said` of a living `Spice`.
    let (text, said) = unsafe { (CStr::from_ptr(text), &*said.cast::<Mutex<Said>>()) };
    let mut said = said.lock().unwrap_or_else(PoisonError::into_inner);
    said.lines.push(text.to_string_lossy().into_owned());
    0
}

unsafe extern "C" fn exits(_: c_int, _: bool, _: bool, _: c_int, said: *mut c_void) -> c_int {
    // SAFETY: as in `heard`.
    let said = unsafe { &*said.cast::<Mutex<Said>>() };
    said.lock().unwrap_or_else(PoisonError::into_inner).gone = true;
    0
}

fn text(text: &str) -> Result<CString, String> {
    CString::new(text).map_err(|e| e.to_string())
}

impl Spice {
    /// Loads a copy of the library at `path`.
    pub(crate) fn open(path: &Path) -> Result<Self, String> {
        static COPIES: AtomicU32 = AtomicU32::new(0);
        let number = COPIES.fetch_add(1, Ordering::Relaxed);
        let name = format!("protobench-ngspice-{}-{number}", std::process::id());
        let mut copy = std::env::temp_dir().join(name);
        if let Some(extension) = path.extension() {
            copy.set_extension(extension);
        }
        std::fs::copy(path, &copy).map_err(|e| format!("{}: {e}", path.display()))?;
        // SAFETY: loading a library runs its initializers. ngspice's only set
        // up its own memory.
        let library = unsafe { Library::new(&copy) }.map_err(|e| e.to_string());
        // Loaded, it needs the file no more, except on Windows, where this
        // fails and the copy stays in the temporary folder.
        let _ = std::fs::remove_file(&copy);
        let library = library?;

        // SAFETY: the types are those of `sharedspice.h`, unchanged from
        // ngspice 26 to 45, and the pointers are used only while `library`,
        // kept beside them, is loaded.
        let (init, command, load, vector) = unsafe {
            (
                *library
                    .get::<Init>(b"ngSpice_Init\0")
                    .map_err(|e| e.to_string())?,
                *library
                    .get::<Command>(b"ngSpice_Command\0")
                    .map_err(|e| e.to_string())?,
                *library
                    .get::<Load>(b"ngSpice_Circ\0")
                    .map_err(|e| e.to_string())?,
                *library
                    .get::<Vector>(b"ngGet_Vec_Info\0")
                    .map_err(|e| e.to_string())?,
            )
        };
        let spice = Self {
            command,
            load,
            vector,
            said: Box::default(),
            _library: library,
        };
        let none = ptr::null();
        let said: *const Mutex<Said> = &raw const *spice.said;
        // SAFETY: the callbacks have the types ngspice expects, the ones left
        // null are documented as optional, and `said` outlives the library.
        let code = unsafe {
            init(
                Some(heard),
                none,
                Some(exits),
                none,
                none,
                none,
                said.cast_mut().cast(),
            )
        };
        if code != 0 {
            return Err(format!("ngspice did not start: {code}"));
        }
        spice.run("set ngbehavior=ps")?;
        Ok(spice)
    }

    fn checked(&self, code: c_int) -> Result<(), String> {
        let mut said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        let lines = std::mem::take(&mut said.lines);
        let error = lines.iter().find(|line| {
            let line = line.to_lowercase();
            line.contains("error") || line.contains("aborted") || line.contains("too small")
        });
        if said.gone {
            return Err(format!("ngspice gave up: {}", lines.join("; ")));
        }
        match error {
            Some(error) => Err(error.trim_start_matches("stderr ").to_owned()),
            None if code != 0 => Err(format!("ngspice failed: {}", lines.join("; "))),
            None => Ok(()),
        }
    }

    pub(crate) fn run(&self, command: &str) -> Result<(), String> {
        let command = text(command)?;
        // SAFETY: a C string that outlives the call; ngspice copies it.
        let code = unsafe { (self.command)(command.as_ptr().cast_mut()) };
        self.checked(code)
    }

    /// Hands over a circuit, a line at a time, the first being its title.
    pub(crate) fn circuit(&self, lines: &[String]) -> Result<(), String> {
        let lines: Vec<CString> = lines.iter().map(|l| text(l)).collect::<Result<_, _>>()?;
        let mut pointers: Vec<*mut c_char> = lines.iter().map(|l| l.as_ptr().cast_mut()).collect();
        pointers.push(ptr::null_mut());
        // SAFETY: C strings, then the null that ends them, all outliving the
        // call; ngspice copies them.
        let code = unsafe { (self.load)(pointers.as_mut_ptr()) };
        self.checked(code)
    }

    /// Copies a vector of the last run.
    pub(crate) fn vector(&self, name: &str) -> Result<Vec<f64>, String> {
        let missing = || format!("ngspice has no vector {name}");
        let c_name = text(name)?;
        // SAFETY: a C string that outlives the call.
        let info = unsafe { (self.vector)(c_name.as_ptr().cast_mut()) };
        // SAFETY: null, or a structure ngspice keeps until its next command,
        // and none runs before the copy below is made.
        let info = unsafe { info.as_ref() }.ok_or_else(missing)?;
        let length = usize::try_from(info.length).map_err(|_| missing())?;
        if info.real.is_null() {
            return Err(missing());
        }
        // SAFETY: `real` has `length` numbers when it is not null.
        Ok(unsafe { std::slice::from_raw_parts(info.real, length) }.to_vec())
    }
}
