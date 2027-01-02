//! The compiler of a page: avr-gcc itself, built to WebAssembly, which runs in
//! the browser of the person and asks nothing of any server. `web/compiler`
//! runs it, in a worker apart from the bench, and the page leaves the way to
//! it at `protobenchCompile`.

use std::{cell::Cell, path::Path, rc::Rc, sync::mpsc::Sender};

use eframe::wasm_bindgen::{self, JsCast, JsValue, prelude::*};
use protobench_project::Board;
use protobench_publish::write_hex;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::js_sys::{Array, Function, Promise, Uint8Array};

use super::{Kit, Written, avr_only, brief, files, plain, refused, remember};
use crate::{
    debug::program,
    libraries,
    text::{language, tr},
};

#[wasm_bindgen]
extern "C" {
    type WithCompiler;
    #[wasm_bindgen(method, getter, js_name = protobenchCompile)]
    fn compiler(this: &WithCompiler) -> Option<Function>;

    /// What came of a compile.
    type Made;
    /// The program with all that is known of it, when there is one.
    #[wasm_bindgen(method, getter)]
    fn elf(this: &Made) -> Option<Uint8Array>;
    /// What the compiler said.
    #[wasm_bindgen(method, getter)]
    fn said(this: &Made) -> Option<String>;
    /// What did not come, when the compiler could not be reached.
    #[wasm_bindgen(method, getter)]
    fn unreachable(this: &Made) -> Option<String>;
    /// The library that was not reached, when it was one.
    #[wasm_bindgen(method, getter)]
    fn library(this: &Made) -> Option<String>;
    /// Whether it took too long, and was stopped.
    #[wasm_bindgen(method, getter)]
    fn late(this: &Made) -> Option<bool>;
}

/// The compiler of this page.
#[derive(Debug, Clone)]
pub(crate) struct Page {
    compile: Function,
    coming: Rc<Cell<Option<(f64, f64)>>>,
}

impl Page {
    /// The one the page came with, if it did.
    pub(crate) fn here() -> Option<Self> {
        let window: WithCompiler = web_sys::window()?.unchecked_into();
        Some(Self {
            compile: window.compiler()?,
            coming: Rc::default(),
        })
    }

    /// How many bytes of the compiler came, of how many, while they do.
    pub(crate) fn coming(&self) -> Option<(f64, f64)> {
        self.coming.get()
    }

    /// Compiles a source, and sends its HEX and what was warned, or why there
    /// is none. `wake` is called when there is something new to show.
    pub(crate) fn compile(
        &self,
        board: Board,
        code: String,
        answer: Sender<Result<(String, String), String>>,
        wake: impl Fn() + 'static,
    ) {
        if let Err(why) = avr_only(board, language()) {
            // Who asked may have gone.
            let _ = answer.send(Err(why));
            return wake();
        }
        let wake = Rc::new(wake);
        let (coming, seen) = (self.coming.clone(), wake.clone());
        let tell = Closure::<dyn Fn(f64, f64)>::new(move |got: f64, all: f64| {
            coming.set((got < all).then_some((got, all)));
            seen();
        });
        let is_sketch = Written::of(&code) == Written::Sketch;
        let of = &board.package().program;
        let all = files::all(&code);
        let others: Array = all[1..]
            .iter()
            .map(|file| Array::of2(&file.name.as_str().into(), &file.text.as_str().into()))
            .collect();
        let given = Array::of5(
            &JsValue::from_str(&all[0].text),
            &JsValue::from_bool(is_sketch),
            tell.as_ref(),
            &JsValue::from_str(&of.define),
            &JsValue::from_str(&of.variant),
        );
        given.push(&others);
        let asked = self.compile.apply(&JsValue::NULL, &given);
        let coming = self.coming.clone();
        spawn_local(async move {
            let made = match asked.map(JsCast::dyn_into::<Promise>) {
                Ok(Ok(promise)) => JsFuture::from(promise).await,
                Ok(Err(other)) => Err(other),
                Err(error) => Err(error),
            };
            // Until then it may still be told how much came.
            drop(tell);
            coming.set(None);
            let made = match made {
                Ok(made) => read(board, &code, &made.unchecked_into()),
                Err(error) => Err(broke(&format!("{error:?}"))),
            };
            // Who asked may have gone.
            let _ = answer.send(made);
            wake();
        });
    }
}

/// What the page answered, as any compiler here answers.
fn read(board: Board, code: &str, made: &Made) -> Result<(String, String), String> {
    // The folder it is compiled in, in a memory of its own.
    let folder = Path::new("/work");
    let said = made.said().unwrap_or_default();
    if let Some(what) = made.unreachable() {
        return Err(unreached(&what, made.library().as_deref()));
    }
    if made.late() == Some(true) {
        return Err(tr(
            "The compiler took more than a minute at this, and was stopped. Something in the \
             code may be asking for work that never ends.",
            "O compilador levou mais de um minuto nisto, e foi parado. Algo no código pode estar \
             pedindo um trabalho que não acaba.",
        )
        .to_owned());
    }
    let written = Written::of(code);
    let Some(elf) = made.elf().map(|elf| elf.to_vec()) else {
        let there = || libraries::in_the_container(Kit::Avr);
        return Err(refused(
            board,
            written,
            code,
            &said,
            folder,
            language(),
            there,
        ));
    };
    let hex = program(&elf).map(|program| write_hex(&program));
    let hex = hex.ok_or_else(|| broke("the linker left no program"))?;
    remember(board, code, &hex, &elf);
    Ok((hex, brief(&plain(&said, folder))))
}

/// What to say when the compiler did not come: it is no fault of the code.
fn unreached(what: &str, library: Option<&str>) -> String {
    let why = match library {
        Some(name) => {
            let missing = tr(
                "could not be reached, so nothing was built. Its author lets nobody else give \
                 it, and it comes from Arduino, at downloads.arduino.cc. See if there is a \
                 connection, and build again.",
                "não pôde ser buscada, e nada foi compilado. O autor não deixa outros a \
                 distribuírem, e ela vem da Arduino, em downloads.arduino.cc. Veja se há \
                 conexão, e compile de novo.",
            );
            format!("{} {name} {missing}", tr("The library", "A biblioteca"))
        }
        None => tr(
            "The compiler could not be reached, so nothing was built: it comes from this site \
             the first time. The code is as you left it. See if there is a connection, and \
             build again.",
            "O compilador não pôde ser buscado, e nada foi compilado: ele vem deste site na \
             primeira vez. O código está como você deixou. Veja se há conexão, e compile de \
             novo.",
        )
        .to_owned(),
    };
    format!("{why}\n{what}")
}

/// What to say when it broke by itself.
fn broke(what: &str) -> String {
    let broke = tr(
        "The compiler itself broke, and nothing was built. Build again; if it goes on, \
         Protobench on a computer builds it too.",
        "O próprio compilador quebrou, e nada foi compilado. Compile de novo; se continuar, o \
         Protobench num computador também compila.",
    );
    format!("{broke}\n{what}")
}
