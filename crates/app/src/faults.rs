//! Catching what breaks: the report of it is made on the spot, by whatever
//! panics, and waits for the person to say what is done with it. On a desktop
//! it waits in a file, since the window may be gone; on a page, the page
//! itself asks, over the bench that stopped.

use std::{
    collections::BTreeSet,
    panic::PanicHookInfo,
    sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError},
};

use protobench_project::Project;
use protobench_report::{Attachment, Broke, Recorder, Report, What};

/// How many different faults a session tells of, at most.
const MOST: usize = 20;

/// Something that broke, with what was on the bench: that goes with the
/// report only if the person says so.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Caught {
    pub(crate) report: Report,
    /// The project, as it is written in its file.
    pub(crate) project: Option<String>,
    /// What its program was made from.
    pub(crate) code: Option<String>,
}

impl Caught {
    /// What goes with the report when the person says that it does.
    pub(crate) fn with(&self) -> Vec<Attachment> {
        let project = self.project.as_deref().and_then(Attachment::project);
        let code = self.code.as_deref().and_then(Attachment::code);
        project.into_iter().chain(code).collect()
    }

    /// All that would be sent with these, to the letter: what the person is
    /// shown.
    pub(crate) fn text(&self, with: &[Attachment]) -> String {
        let mut text = self.report.text();
        for with in with {
            text = format!("{text}\n\n{}:\n{}", with.name(), with.text());
        }
        text
    }
}

/// What the window leaves ready for whatever breaks, since nothing can be
/// asked of the window then. Every clone is the same one.
#[derive(Debug, Clone, Default)]
pub(crate) struct Ready(Arc<Mutex<Bench>>);

#[derive(Debug, Default)]
struct Bench {
    project: Option<Project>,
    code: Option<String>,
    /// The faults told of so far: the same one is told of once.
    told: BTreeSet<String>,
    /// One that nobody asked the person about yet.
    caught: Option<Caught>,
}

impl Ready {
    fn bench(&self) -> MutexGuard<'_, Bench> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The same, or nothing where whatever breaks may be what holds it.
    fn bench_now(&self) -> Option<MutexGuard<'_, Bench>> {
        match self.0.try_lock() {
            Ok(bench) => Some(bench),
            Err(TryLockError::Poisoned(bench)) => Some(bench.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        }
    }

    /// What is on the bench now.
    pub(crate) fn hold_project(&self, project: &Project) {
        self.bench().project = Some(project.clone());
    }

    /// And what its program was made from.
    pub(crate) fn hold_code(&self, code: Option<String>) {
        self.bench().code = code;
    }

    /// The report of something that broke now, with what was on the bench,
    /// unless the same fault was told of already.
    pub(crate) fn catch(&self, recorder: &Recorder, broke: &Broke<'_>) -> Option<Caught> {
        let mut bench = self.bench_now()?;
        let report = recorder.report(drawn(), broke);
        if bench.told.len() >= MOST || !bench.told.insert(report.key()) {
            return None;
        }
        let project = bench.project.as_ref();
        Some(Caught {
            report,
            project: project.and_then(|project| project.write().ok()),
            code: bench.code.clone(),
        })
    }

    /// The report of something the person saw and nothing caught, with what
    /// is on the bench. They ask for it, as many times as they like.
    pub(crate) fn told(&self, recorder: &Recorder) -> Caught {
        let broke = Broke {
            what: What::Told,
            message: "",
            is_written: true,
            place: None,
            trace: None,
        };
        let bench = self.bench();
        let project = bench.project.as_ref();
        Caught {
            report: recorder.report(drawn(), &broke),
            project: project.and_then(|project| project.write().ok()),
            code: bench.code.clone(),
        }
    }

    /// That one was told of already, by a window that is gone.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn know(&self, report: &Report) {
        self.bench().told.insert(report.key());
    }

    /// What broke in some corner while the window went on, once.
    pub(crate) fn take(&self) -> Option<Caught> {
        self.bench().caught.take()
    }
}

/// What tells a report from any other.
fn drawn() -> [u8; 16] {
    let mut id = [0; 16];
    #[cfg(not(target_arch = "wasm32"))]
    {
        // With no randomness from the system it is still a report.
        let _ = getrandom::fill(&mut id);
    }
    #[cfg(target_arch = "wasm32")]
    for byte in &mut id {
        // From 0 to 255.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let drawn = (web_sys::js_sys::Math::random() * 256.0) as u8;
        *byte = drawn;
    }
    id
}

/// The report of a panic, by the one who catches it.
fn panicked(
    recorder: &Recorder,
    ready: &Ready,
    info: &PanicHookInfo<'_>,
    trace: &str,
) -> Option<Caught> {
    let broke = Broke {
        what: What::Stopped,
        message: info.payload_as_str().unwrap_or_default(),
        // One put together while running comes as a `String`.
        is_written: info.payload().is::<&'static str>(),
        place: info.location().map(|at| (at.file(), at.line())),
        trace: Some(trace),
    };
    ready.catch(recorder, &broke)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use desktop::{file, forget, keep, read, watch};

#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use std::{
        backtrace::Backtrace,
        io,
        path::{Path, PathBuf},
    };

    use protobench_report::Recorder;
    use serde_json::{Value, json};

    use super::{Caught, Ready, panicked};

    /// The file where what broke waits for the next start, beside the
    /// settings. A test has none: nothing of the person's is touched by one.
    pub(crate) fn file() -> Option<PathBuf> {
        let folder = protobench_publish::native::folder().filter(|_| !cfg!(test));
        folder.map(|folder| folder.join("stopped.json"))
    }

    /// From now on, whatever panics leaves a report of it in that file, and
    /// says what it always said.
    pub(crate) fn watch(recorder: Recorder, ready: Ready, file: Option<PathBuf>) {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            before(info);
            let trace = Backtrace::force_capture().to_string();
            let Some(caught) = panicked(&recorder, &ready, info, &trace) else {
                return;
            };
            if let Some(file) = &file {
                // There is nobody to tell if it is not kept.
                let _ = keep(file, &caught);
            }
            // It may be a corner of the window that broke, and not all of it.
            if let Some(mut bench) = ready.bench_now() {
                bench.caught = Some(caught);
            }
        }));
    }

    /// Only the person can read it: the project in it is theirs, and goes
    /// nowhere unless they say so.
    pub(crate) fn keep(file: &Path, caught: &Caught) -> io::Result<()> {
        let kept = json!({
            "report": caught.report,
            "project": caught.project,
            "code": caught.code,
        });
        protobench_publish::native::write_private(file, &kept.to_string())
    }

    /// What broke last time, if something did and nothing was said of it yet.
    pub(crate) fn read(file: &Path) -> Option<Caught> {
        let kept: Value = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
        let text = |key: &str| Some(kept.get(key)?.as_str()?.to_owned());
        Some(Caught {
            report: serde_json::from_value(kept.get("report")?.clone()).ok()?,
            project: text("project"),
            code: text("code"),
        })
    }

    /// A window has that one now, and no other is to ask about it.
    pub(crate) fn forget(file: &Path, caught: &Caught) {
        // Another may have taken its place since.
        if read(file).is_some_and(|kept| kept.report.id == caught.report.id) {
            let _ = std::fs::remove_file(file);
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) use page::watch;

#[cfg(target_arch = "wasm32")]
mod page {
    use eframe::wasm_bindgen::{JsCast, JsValue};
    use protobench_report::Recorder;
    use web_sys::js_sys::{Error, Function, Reflect};

    use super::{Ready, panicked};
    use crate::reports;

    /// From now on, whatever panics makes the page ask what is done with the
    /// report of it: no frame is drawn after it, and the window cannot ask.
    pub(crate) fn watch(recorder: Recorder, ready: Ready) {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            before(info);
            let trace = stack().unwrap_or_default();
            if let Some(caught) = panicked(&recorder, &ready, info, &trace) {
                let _ = ask(&reports::on_a_page(&caught).to_string());
            }
        }));
    }

    /// The calls this is in, as the browser writes them.
    fn stack() -> Option<String> {
        Reflect::get(&Error::new(""), &"stack".into())
            .ok()?
            .as_string()
    }

    /// `web/index.html` has the function that asks.
    fn ask(report: &str) -> Result<(), JsValue> {
        let page = web_sys::window().ok_or("there is no window")?;
        let ask: Function = Reflect::get(&page, &"protobenchStopped".into())?.dyn_into()?;
        ask.call1(&JsValue::NULL, &report.into())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use protobench_report::Facts;

    use super::*;
    use crate::Opened;

    const BROKE: Broke<'static> = Broke {
        what: What::Simulation,
        message: "engine failed: 3",
        is_written: false,
        place: None,
        trace: None,
    };

    /// A folder of this test's own, empty.
    fn scratch(name: &str) -> std::path::PathBuf {
        let folder = format!("protobench-faults-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn the_same_fault_is_told_of_once_in_a_session_and_only_so_many_are() {
        let (recorder, ready) = (Recorder::new(Facts::default()), Ready::default());
        assert!(ready.catch(&recorder, &BROKE).is_some());
        let again = Broke {
            message: "engine failed: 412",
            ..BROKE
        };
        assert_eq!(ready.catch(&recorder, &again), None);
        let others = ('a'..='z').filter(|letter| {
            let message = format!("engine failed by {letter}");
            let other = Broke {
                message: &message,
                ..BROKE
            };
            ready.catch(&recorder, &other).is_some()
        });
        assert_eq!(others.count(), MOST - 1);
    }

    #[test]
    fn what_is_on_the_bench_is_shown_only_as_it_would_go() {
        let (recorder, ready) = (Recorder::new(Facts::default()), Ready::default());
        let project = Opened::blink().unwrap().project;
        ready.hold_project(&project);
        ready.hold_code(Some("void loop() { porch(); }".to_owned()));
        let caught = ready.catch(&recorder, &BROKE).unwrap();
        let alone = caught.text(&[]);
        assert_eq!(alone, caught.report.text());
        assert!(!alone.contains("porch") && !alone.contains(&project.name));
        let all = caught.text(&caught.with());
        assert!(all.starts_with(&alone));
        assert!(all.contains(&project.write().unwrap()));
        assert!(all.contains("void loop() { porch(); }"));
        // One that is too large to go is not shown as if it did.
        ready.hold_code(Some("x".repeat(2 * 1024 * 1024)));
        let other = Broke {
            message: "another",
            ..BROKE
        };
        let caught = ready.catch(&recorder, &other).unwrap();
        assert!(!caught.text(&caught.with()).contains("code.txt"));
        assert_eq!(caught.with().len(), 1);
    }

    #[test]
    fn a_file_that_is_no_report_is_nothing_that_broke() {
        let folder = scratch("odd");
        let file = folder.join("stopped.json");
        assert_eq!(read(&file), None);
        for odd in ["", "[1]", "7", "{}", r#"{"report":7}"#, r#"{"report":{}}"#] {
            std::fs::write(&file, odd).unwrap();
            assert_eq!(read(&file), None, "{odd}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Names the file for the process that breaks on purpose.
    const BREAKS: &str = "PROTOBENCH_TEST_BREAKS_INTO";

    /// This does nothing by itself: the test after it runs it in a process of
    /// its own, where breaking harms nobody.
    #[test]
    fn it_breaks_when_the_next_one_asks() {
        let Some(file) = std::env::var_os(BREAKS) else {
            return;
        };
        let recorder = Recorder::new(Facts::default());
        recorder.hide(vec!["Porch light".to_owned()]);
        recorder.note("started the run", "");
        let ready = Ready::default();
        ready.hold_project(&Opened::blink().unwrap().project);
        watch(recorder, ready, Some(file.into()));
        panic!("the Porch light has a place");
    }

    #[test]
    fn what_stops_it_waits_in_a_file_for_the_next_start() {
        let folder = scratch("stopped");
        let file = folder.join("deep").join("stopped.json");
        let name = "faults::tests::it_breaks_when_the_next_one_asks";
        let ran = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name])
            .env(BREAKS, &file)
            .output()
            .unwrap();
        assert!(!ran.status.success());
        let caught = read(&file).unwrap();
        let fault = &caught.report.fault;
        assert_eq!(fault.message, "the … has a place");
        assert_eq!(
            fault.place.as_ref().unwrap().file,
            "crates/app/src/faults.rs"
        );
        assert_eq!(caught.report.did.len(), 1);
        assert_ne!(caught.report.id, "0".repeat(32));
        let project = Opened::blink().unwrap().project;
        assert_eq!(caught.project, project.write().ok());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // It is there until something is said of it, and of no other.
        let mut other = caught.clone();
        "another".clone_into(&mut other.report.id);
        forget(&file, &other);
        assert_eq!(read(&file).as_ref(), Some(&caught));
        forget(&file, &caught);
        assert!(!file.exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
