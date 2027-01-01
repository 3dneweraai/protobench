//! Keeping the project between visits, in a browser, and how it is looked at
//! and in what language, there and on a desktop.

use std::collections::BTreeMap;

use protobench_project::Region;
#[cfg(not(target_arch = "wasm32"))]
use protobench_publish::Memory;
#[cfg(target_arch = "wasm32")]
use protobench_publish::Put;
use protobench_publish::{Drawer, Limits};

use crate::{carry::Shown, palette, shelf, text::Language};

/// What was kept last time.
#[cfg(target_arch = "wasm32")]
pub(crate) fn load() -> Option<String> {
    storage()?.get_item(KEY).ok()?
}

/// Keeps a project. A browser that does not let it loses nothing else.
#[cfg(target_arch = "wasm32")]
pub(crate) fn save(project: &protobench_project::Project) {
    if let (Some(storage), Ok(text)) = (storage(), project.write()) {
        let _ = storage.set_item(KEY, &text);
    }
}

#[cfg(target_arch = "wasm32")]
const KEY: &str = "protobench.project";

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

/// On a desktop a project is a file of the person's, and the window that
/// follows one writes it there itself: see `follow`. Nothing else is kept.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn save(_: &protobench_project::Project) {}

/// What a test kept: nothing of the person's is read or written by one.
#[cfg(test)]
pub(crate) mod kept {
    use std::cell::{Cell, RefCell};

    use protobench_project::{Project, Region};

    use crate::{shelf, text::Language};

    thread_local! {
        static PALETTE: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        static PARTS: RefCell<Option<shelf::Kept>> = const { RefCell::new(None) };
        static PROJECT: RefCell<Option<Project>> = const { RefCell::new(None) };
        static PROGRAM: RefCell<Option<(Option<String>, Vec<u16>)>> = const { RefCell::new(None) };
        static LANGUAGE: Cell<Option<Language>> = const { Cell::new(None) };
        static REPORTS: Cell<bool> = const { Cell::new(false) };
        static REGION: Cell<Option<Region>> = const { Cell::new(None) };
        static FLAGS: RefCell<Vec<(&'static str, bool)>> = const { RefCell::new(Vec::new()) };
        static TEXTS: RefCell<Vec<(&'static str, String)>> = const { RefCell::new(Vec::new()) };
    }

    pub(crate) fn keep_region(region: Region) {
        REGION.with(|kept| kept.set(Some(region)));
    }

    /// Where parts are bought, as it was kept last.
    pub(crate) fn region() -> Option<Region> {
        REGION.with(Cell::get)
    }

    pub(crate) fn keep_flag(name: &'static str, on: bool) {
        FLAGS.with(|kept| kept.borrow_mut().push((name, on)));
    }

    /// Whether something of that name is on, as it was kept last.
    pub(crate) fn flag(name: &str) -> Option<bool> {
        FLAGS.with(|kept| {
            let kept = kept.borrow();
            let mut last = kept.iter().rev();
            last.find(|(known, _)| *known == name).map(|(_, on)| *on)
        })
    }

    pub(crate) fn keep_text(name: &'static str, text: &str) {
        TEXTS.with(|kept| kept.borrow_mut().push((name, text.to_owned())));
    }

    /// The words of that name, as they were kept last.
    pub(crate) fn text(name: &str) -> Option<String> {
        TEXTS.with(|kept| {
            let kept = kept.borrow();
            let mut last = kept.iter().rev();
            let last = last.find(|(known, _)| *known == name);
            last.map(|(_, text)| text.clone())
        })
    }

    pub(crate) fn keep_reports(go: bool) {
        REPORTS.with(|kept| kept.set(go));
    }

    /// Whether reports of faults go without asking, as it was kept last.
    pub(crate) fn reports() -> bool {
        REPORTS.with(Cell::get)
    }

    pub(crate) fn keep_project(project: &Project) {
        PROJECT.with(|kept| *kept.borrow_mut() = Some(project.clone()));
    }

    pub(crate) fn keep_program(project: &Project, program: &[u16]) {
        let program = (project.repository.clone(), program.to_vec());
        PROGRAM.with(|kept| *kept.borrow_mut() = Some(program));
    }

    pub(crate) fn keep_language(language: Language) {
        LANGUAGE.with(|kept| kept.set(Some(language)));
    }

    pub(crate) fn keep_parts(parts: &shelf::Kept) {
        PARTS.with(|kept| *kept.borrow_mut() = Some(parts.clone()));
    }

    pub(crate) fn keep_palette(used: &[String]) {
        PALETTE.with(|kept| *kept.borrow_mut() = used.to_vec());
    }

    /// What was used last from the palette.
    pub(crate) fn palette() -> Vec<String> {
        PALETTE.with(|kept| kept.borrow().clone())
    }

    /// How the list of parts was kept last.
    pub(crate) fn parts() -> Option<shelf::Kept> {
        PARTS.with(|kept| kept.borrow().clone())
    }

    /// The project that was kept last on this thread.
    pub(crate) fn project() -> Option<Project> {
        PROJECT.with(|kept| kept.borrow().clone())
    }

    /// The repository of the program that was kept last, and the program.
    pub(crate) fn program() -> Option<(Option<String>, Vec<u16>)> {
        PROGRAM.with(|kept| kept.borrow().clone())
    }

    /// The language that was kept last.
    pub(crate) fn language() -> Option<Language> {
        LANGUAGE.with(Cell::get)
    }
}

#[cfg(test)]
pub(crate) fn save(project: &protobench_project::Project) {
    kept::keep_project(project);
}

#[cfg(target_arch = "wasm32")]
const LANGUAGE: &str = "protobench.language";

/// The language picked last time, if one was.
#[cfg(target_arch = "wasm32")]
pub(crate) fn load_language() -> Option<Language> {
    Language::read(&storage()?.get_item(LANGUAGE).ok()??)
}

/// Keeps the language, and tells the page: what reads it aloud goes by that.
#[cfg(target_arch = "wasm32")]
pub(crate) fn save_language(language: Language) {
    if let Some(storage) = storage() {
        let _ = storage.set_item(LANGUAGE, language.code());
    }
    let page = web_sys::window().and_then(|window| window.document());
    if let Some(page) = page.and_then(|page| page.document_element()) {
        let _ = page.set_attribute("lang", language.code());
    }
}

/// The file beside the account where the rest is remembered on a desktop.
/// Not in the file of the account: that one is forgotten whole when the
/// account is disconnected, and holds what speaks for the person on GitHub.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
const SETTINGS: &str = "settings.json";

#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn load_language() -> Option<Language> {
    let file = protobench_publish::native::folder()?.join(SETTINGS);
    language_in(&std::fs::read_to_string(file).ok()?)
}

/// A desktop that does not let it be written speaks it until it is closed.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn save_language(language: Language) {
    let kept = write_settings(|before| with_language(before, language));
    if let Err(error) = kept {
        eprintln!("protobench: the language was not kept: {error}");
    }
}

/// Writes the settings over with what `change` makes of them.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
fn write_settings(change: impl FnOnce(&str) -> String) -> std::io::Result<()> {
    let Some(folder) = protobench_publish::native::folder() else {
        return Ok(());
    };
    let file = folder.join(SETTINGS);
    let before = std::fs::read_to_string(&file).unwrap_or_default();
    std::fs::create_dir_all(&folder)?;
    std::fs::write(&file, change(&before))
}

/// How the list of parts was left, and what was used of it.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn load_parts() -> shelf::Kept {
    let file = protobench_publish::native::folder().map(|folder| folder.join(SETTINGS));
    let settings = file.and_then(|file| std::fs::read_to_string(file).ok());
    parts_in(&settings.unwrap_or_default())
}

#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn save_parts(parts: &shelf::Kept) {
    let kept = write_settings(|before| with_setting(before, PARTS, parts.write()));
    if let Err(error) = kept {
        eprintln!("protobench: how the list of parts is was not kept: {error}");
    }
}

/// Under what name the list of parts is in the settings.
#[cfg(not(target_arch = "wasm32"))]
const PARTS: &str = "parts";

#[cfg(target_arch = "wasm32")]
const PARTS: &str = "protobench.parts";

#[cfg(target_arch = "wasm32")]
pub(crate) fn load_parts() -> shelf::Kept {
    let kept = storage().and_then(|storage| storage.get_item(PARTS).ok()?);
    let kept = kept.and_then(|kept| serde_json::from_str(&kept).ok());
    shelf::Kept::read(&kept.unwrap_or_default())
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn save_parts(parts: &shelf::Kept) {
    if let Some(storage) = storage() {
        let _ = storage.set_item(PARTS, &parts.write().to_string());
    }
}

#[cfg(test)]
pub(crate) fn load_parts() -> shelf::Kept {
    kept::parts().unwrap_or_default()
}

#[cfg(test)]
pub(crate) fn save_parts(parts: &shelf::Kept) {
    kept::keep_parts(parts);
}

/// How the settings have the list of parts.
#[cfg(not(target_arch = "wasm32"))]
fn parts_in(settings: &str) -> shelf::Kept {
    let settings: serde_json::Value = serde_json::from_str(settings).unwrap_or_default();
    shelf::Kept::read(&settings[PARTS])
}

/// Under what name what was used last from the palette is in the settings.
#[cfg(not(target_arch = "wasm32"))]
const PALETTE: &str = "palette";

#[cfg(target_arch = "wasm32")]
const PALETTE: &str = "protobench.palette";

/// What was used last from the palette, the last first.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn load_palette() -> Vec<String> {
    let file = protobench_publish::native::folder().map(|folder| folder.join(SETTINGS));
    let settings = file.and_then(|file| std::fs::read_to_string(file).ok());
    palette_in(&settings.unwrap_or_default())
}

#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn save_palette(used: &[String]) {
    let kept = write_settings(|before| with_setting(before, PALETTE, used.into()));
    if let Err(error) = kept {
        eprintln!("protobench: what was used from the palette was not kept: {error}");
    }
}

/// How the settings have what was used from the palette.
#[cfg(not(target_arch = "wasm32"))]
fn palette_in(settings: &str) -> Vec<String> {
    let settings: serde_json::Value = serde_json::from_str(settings).unwrap_or_default();
    palette::read_used(&settings[PALETTE])
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn load_palette() -> Vec<String> {
    let kept = storage().and_then(|storage| storage.get_item(PALETTE).ok()?);
    let kept = kept.and_then(|kept| serde_json::from_str(&kept).ok());
    palette::read_used(&kept.unwrap_or_default())
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn save_palette(used: &[String]) {
    if let (Some(storage), Ok(text)) = (storage(), serde_json::to_string(used)) {
        let _ = storage.set_item(PALETTE, &text);
    }
}

#[cfg(test)]
pub(crate) fn load_palette() -> Vec<String> {
    kept::palette()
}

#[cfg(test)]
pub(crate) fn save_palette(used: &[String]) {
    kept::keep_palette(used);
}

/// A test speaks the language of the system, and keeps what is picked where
/// it can be asked about.
#[cfg(test)]
pub(crate) fn load_language() -> Option<Language> {
    None
}

#[cfg(test)]
pub(crate) fn save_language(language: Language) {
    kept::keep_language(language);
}

/// The language the settings name.
#[cfg(not(target_arch = "wasm32"))]
fn language_in(settings: &str) -> Option<Language> {
    let settings: serde_json::Value = serde_json::from_str(settings).ok()?;
    Language::read(settings.get("language")?.as_str()?)
}

/// The settings with that language in them, and all else they had.
#[cfg(not(target_arch = "wasm32"))]
fn with_language(settings: &str, language: Language) -> String {
    with_setting(settings, "language", language.code().into())
}

/// The settings with one of them changed, and all else they had.
#[cfg(not(target_arch = "wasm32"))]
fn with_setting(settings: &str, name: &str, value: serde_json::Value) -> String {
    let read = serde_json::from_str(settings).ok();
    let mut settings = match read {
        Some(serde_json::Value::Object(settings)) => settings,
        _ => serde_json::Map::new(),
    };
    settings.insert(name.to_owned(), value);
    let text = serde_json::to_string_pretty(&settings).unwrap_or_default();
    text + "\n"
}

/// Whether something a feature lets be turned on or off is on, by the name it
/// has in the settings. `None` until the person said.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn load_flag(name: &'static str) -> Option<bool> {
    let file = protobench_publish::native::folder()?.join(SETTINGS);
    flag_in(&std::fs::read_to_string(file).ok()?, name)
}

#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn save_flag(name: &'static str, on: bool) {
    let kept = write_settings(|before| with_setting(before, name, on.into()));
    if let Err(error) = kept {
        eprintln!("protobench: the setting {name} was not kept: {error}");
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn flag_in(settings: &str, name: &str) -> Option<bool> {
    let settings: serde_json::Value = serde_json::from_str(settings).ok()?;
    settings.get(name)?.as_bool()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn load_flag(name: &'static str) -> Option<bool> {
    let kept = storage()?.get_item(&format!("protobench.{name}")).ok()??;
    kept.parse().ok()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn save_flag(name: &'static str, on: bool) {
    if let Some(storage) = storage() {
        let _ = storage.set_item(&format!("protobench.{name}"), &on.to_string());
    }
}

#[cfg(test)]
pub(crate) fn load_flag(name: &'static str) -> Option<bool> {
    kept::flag(name)
}

#[cfg(test)]
pub(crate) fn save_flag(name: &'static str, on: bool) {
    kept::keep_flag(name, on);
}

/// Something a feature keeps in words of its own, by the name it has in the
/// settings.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn load_text(name: &'static str) -> Option<String> {
    let file = protobench_publish::native::folder()?.join(SETTINGS);
    let settings = std::fs::read_to_string(file).ok()?;
    let settings: serde_json::Value = serde_json::from_str(&settings).ok()?;
    settings.get(name)?.as_str().map(str::to_owned)
}

#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn save_text(name: &'static str, text: &str) {
    let kept = write_settings(|before| with_setting(before, name, text.into()));
    if let Err(error) = kept {
        eprintln!("protobench: the setting {name} was not kept: {error}");
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn load_text(name: &'static str) -> Option<String> {
    storage()?.get_item(&format!("protobench.{name}")).ok()?
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn save_text(name: &'static str, text: &str) {
    if let Some(storage) = storage() {
        let _ = storage.set_item(&format!("protobench.{name}"), text);
    }
}

#[cfg(test)]
pub(crate) fn load_text(name: &'static str) -> Option<String> {
    kept::text(name)
}

#[cfg(test)]
pub(crate) fn save_text(name: &'static str, text: &str) {
    kept::keep_text(name, text);
}

/// Under what name it is that reports of faults go without asking.
#[cfg(not(target_arch = "wasm32"))]
const REPORTS: &str = "reports";

#[cfg(target_arch = "wasm32")]
const REPORTS: &str = "protobench.reports";

/// Whether the person said that reports of faults go without asking. Until
/// they say so, they do not.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn load_reports() -> bool {
    let file = protobench_publish::native::folder().map(|folder| folder.join(SETTINGS));
    let settings = file.and_then(|file| std::fs::read_to_string(file).ok());
    reports_in(&settings.unwrap_or_default())
}

#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn save_reports(go: bool) {
    let kept = write_settings(|before| with_setting(before, REPORTS, go.into()));
    if let Err(error) = kept {
        eprintln!("protobench: whether reports are sent was not kept: {error}");
    }
}

/// How the settings have it.
#[cfg(not(target_arch = "wasm32"))]
fn reports_in(settings: &str) -> bool {
    let settings: serde_json::Value = serde_json::from_str(settings).unwrap_or_default();
    settings.get(REPORTS) == Some(&serde_json::Value::Bool(true))
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn load_reports() -> bool {
    let kept = storage().and_then(|storage| storage.get_item(REPORTS).ok()?);
    kept.as_deref() == Some("true")
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn save_reports(go: bool) {
    if let Some(storage) = storage() {
        let _ = storage.set_item(REPORTS, &go.to_string());
    }
}

#[cfg(test)]
pub(crate) fn load_reports() -> bool {
    kept::reports()
}

#[cfg(test)]
pub(crate) fn save_reports(go: bool) {
    kept::keep_reports(go);
}

/// Under what name it is where the person buys parts.
#[cfg(not(target_arch = "wasm32"))]
const REGION: &str = "region";

#[cfg(target_arch = "wasm32")]
const REGION: &str = "protobench.region";

/// Where the person buys parts, when they said it.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn load_region() -> Option<Region> {
    let file = protobench_publish::native::folder()?.join(SETTINGS);
    region_in(&std::fs::read_to_string(file).ok()?)
}

#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn save_region(region: Region) {
    let kept = write_settings(|before| with_setting(before, REGION, region.key().into()));
    if let Err(error) = kept {
        eprintln!("protobench: where parts are bought was not kept: {error}");
    }
}

/// How the settings have it.
#[cfg(not(target_arch = "wasm32"))]
fn region_in(settings: &str) -> Option<Region> {
    let settings: serde_json::Value = serde_json::from_str(settings).ok()?;
    Region::read(settings.get(REGION)?.as_str()?)
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn load_region() -> Option<Region> {
    Region::read(&storage()?.get_item(REGION).ok()??)
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn save_region(region: Region) {
    if let Some(storage) = storage() {
        let _ = storage.set_item(REGION, region.key());
    }
}

#[cfg(test)]
pub(crate) fn load_region() -> Option<Region> {
    kept::region()
}

#[cfg(test)]
pub(crate) fn save_region(region: Region) {
    kept::keep_region(region);
}

#[cfg(target_arch = "wasm32")]
const HIDDEN: &str = "protobench.hidden";

/// What showed over the bench last time: everything, unless it was hidden.
pub(crate) fn load_shown() -> Shown {
    #[cfg(target_arch = "wasm32")]
    let hidden = storage()
        .and_then(|s| s.get_item(HIDDEN).ok()?)
        .unwrap_or_default();
    #[cfg(not(target_arch = "wasm32"))]
    let hidden = "";
    Shown {
        labels: !hidden.contains("labels"),
        current: !hidden.contains("current"),
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn save_shown(shown: Shown) {
    let hidden = match (shown.labels, shown.current) {
        (true, true) => "",
        (false, true) => "labels",
        (true, false) => "current",
        (false, false) => "labels current",
    };
    if let Some(storage) = storage() {
        let _ = storage.set_item(HIDDEN, hidden);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn save_shown(_: Shown) {}

/// How many versions of a project are kept on this computer, and how much
/// room they take: on a disk, plenty.
#[cfg(not(target_arch = "wasm32"))]
const ROOM: Limits = Limits {
    versions: 50,
    project: 8 * 1024 * 1024,
    all: 64 * 1024 * 1024,
};

/// A page has some five million letters for all it keeps, and the project
/// that is on the bench and its program are never to be left out.
#[cfg(target_arch = "wasm32")]
const ROOM: Limits = Limits {
    versions: 50,
    project: 600_000,
    all: 1_500_000,
};

/// Where the versions of the projects of this computer are, and how much
/// goes there: in a folder beside the settings.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn drawer() -> (Box<dyn Drawer>, Limits) {
    use protobench_publish::native::{Folder, folder};
    match folder() {
        Some(folder) => (Box::new(Folder::new(folder.join("history"))), ROOM),
        None => (Box::new(Memory::default()), ROOM),
    }
}

#[cfg(test)]
pub(crate) fn drawer() -> (Box<dyn Drawer>, Limits) {
    (Box::new(Memory::default()), ROOM)
}

/// In a browser they are with the rest that the page keeps.
#[cfg(target_arch = "wasm32")]
pub(crate) fn drawer() -> (Box<dyn Drawer>, Limits) {
    (Box::new(Page), ROOM)
}

#[cfg(target_arch = "wasm32")]
#[derive(Debug)]
struct Page;

#[cfg(target_arch = "wasm32")]
impl Page {
    const START: &str = "protobench.history.";

    fn key(name: &str) -> String {
        format!("{}{name}", Self::START)
    }
}

#[cfg(target_arch = "wasm32")]
impl Drawer for Page {
    fn names(&self) -> Vec<String> {
        let Some(storage) = storage() else {
            return Vec::new();
        };
        let many = storage.length().unwrap_or(0);
        let keys = (0..many).filter_map(|n| storage.key(n).ok()?);
        keys.filter_map(|key| Some(key.strip_prefix(Self::START)?.to_owned()))
            .collect()
    }

    fn read(&self, name: &str) -> Option<String> {
        storage()?.get_item(&Self::key(name)).ok()?
    }

    fn write(&mut self, name: &str, text: &str) -> Put {
        let Some(storage) = storage() else {
            return Put::Refused;
        };
        match storage.set_item(&Self::key(name), text) {
            Ok(()) => Put::There,
            // The one thing a page is refused this for, once it has storage.
            Err(_) => Put::NoRoom,
        }
    }

    fn remove(&mut self, name: &str) {
        if let Some(storage) = storage() {
            let _ = storage.remove_item(&Self::key(name));
        }
    }
}

/// The GitHub account that was connected here, if one was.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn load_account() -> Option<protobench_publish::Account> {
    protobench_publish::native::kept_account()
}

/// Keeps the account for the next time, or forgets it. On a desktop it goes
/// in a file only the person can read.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn save_account(account: Option<&protobench_publish::Account>) {
    if let Err(error) = protobench_publish::native::keep_account(account) {
        eprintln!("protobench: the account was not kept: {error}");
    }
}

#[cfg(target_arch = "wasm32")]
const ACCOUNT: &str = "protobench.account";

#[cfg(target_arch = "wasm32")]
pub(crate) fn load_account() -> Option<protobench_publish::Account> {
    serde_json::from_str(&storage()?.get_item(ACCOUNT).ok()??).ok()
}

/// In a browser it goes with the rest that the page keeps.
#[cfg(target_arch = "wasm32")]
pub(crate) fn save_account(account: Option<&protobench_publish::Account>) {
    let Some(storage) = storage() else {
        return;
    };
    let _ = match account.and_then(|account| serde_json::to_string(account).ok()) {
        Some(text) => storage.set_item(ACCOUNT, &text),
        None => storage.remove_item(ACCOUNT),
    };
}

/// The keys that read private libraries, by the name of each, that were given
/// here.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn load_library_keys() -> BTreeMap<String, String> {
    protobench_publish::native::kept_library_keys()
}

/// Keeps them for the next time, where the account is, or forgets them.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn save_library_keys(keys: &BTreeMap<String, String>) {
    if let Err(error) = protobench_publish::native::keep_library_keys(keys) {
        eprintln!("protobench: the key of a library was not kept: {error}");
    }
}

#[cfg(target_arch = "wasm32")]
const LIBRARY_KEYS: &str = "protobench.library-keys";

#[cfg(target_arch = "wasm32")]
pub(crate) fn load_library_keys() -> BTreeMap<String, String> {
    let kept = storage().and_then(|storage| storage.get_item(LIBRARY_KEYS).ok()?);
    kept.and_then(|kept| serde_json::from_str(&kept).ok())
        .unwrap_or_default()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn save_library_keys(keys: &BTreeMap<String, String>) {
    let Some(storage) = storage() else {
        return;
    };
    let _ = match serde_json::to_string(keys) {
        Ok(text) if !keys.is_empty() => storage.set_item(LIBRARY_KEYS, &text),
        _ => storage.remove_item(LIBRARY_KEYS),
    };
}

/// A test has none, and keeps none.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn load_library_keys() -> BTreeMap<String, String> {
    BTreeMap::new()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn save_library_keys(_: &BTreeMap<String, String>) {}

#[cfg(target_arch = "wasm32")]
const PROGRAM: &str = "protobench.program";

/// Keeps the program of the project on the bench, and what it was made from
/// when that is known: one that came from GitHub, or one the person loaded.
/// The page has those that come with Protobench, and no other.
#[cfg(target_arch = "wasm32")]
pub(crate) fn save_program(
    project: &protobench_project::Project,
    program: &[u16],
    source: Option<&(String, String)>,
) {
    let Some(storage) = storage() else {
        return;
    };
    if crate::Opened::program_called(&project.firmware).as_deref() == Some(program) {
        // What was kept was of another project, or of this one before.
        let _ = storage.remove_item(PROGRAM);
        return;
    }
    let kept = serde_json::json!({
        "repository": project.repository,
        "firmware": project.firmware,
        "hex": protobench_publish::write_hex(program),
        "source": source.map(|(name, text)| serde_json::json!({"name": name, "text": text})),
    });
    let _ = storage.set_item(PROGRAM, &kept.to_string());
}

/// What a program was made from, when that is known: the name of the file
/// and its text.
#[cfg(target_arch = "wasm32")]
type Source = Option<(String, String)>;

/// The program that was kept, if it is the one of this project, and what it
/// was made from.
#[cfg(target_arch = "wasm32")]
fn kept_program(project: &protobench_project::Project) -> Option<(Vec<u16>, Source)> {
    let kept: serde_json::Value =
        serde_json::from_str(&storage()?.get_item(PROGRAM).ok()??).ok()?;
    let text = |key: &str| kept.get(key).and_then(serde_json::Value::as_str);
    let is_its = text("repository") == project.repository.as_deref()
        && text("firmware") == Some(project.firmware.as_str());
    let program = protobench_engine_avr::parse_hex(text("hex").filter(|_| is_its)?).ok()?;
    let of = |key: &str| Some(kept.get("source")?.get(key)?.as_str()?.to_owned());
    Some((program, of("name").zip(of("text"))))
}

/// The program that was kept, if it is the one of this project.
#[cfg(target_arch = "wasm32")]
pub(crate) fn load_program(project: &protobench_project::Project) -> Option<Vec<u16>> {
    kept_program(project).map(|(program, _)| program)
}

/// What the program of a project was made from, if that was kept with it.
#[cfg(target_arch = "wasm32")]
pub(crate) fn load_source(
    project: &protobench_project::Project,
    program: &[u16],
) -> Option<(String, String)> {
    let (kept, source) = kept_program(project)?;
    source.filter(|_| kept == program)
}

/// On a desktop nothing is kept between visits but what is on GitHub and in
/// the files of the person.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn save_program(
    _: &protobench_project::Project,
    _: &[u16],
    _: Option<&(String, String)>,
) {
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn load_source(_: &protobench_project::Project, _: &[u16]) -> Option<(String, String)> {
    None
}

#[cfg(test)]
pub(crate) fn save_program(
    project: &protobench_project::Project,
    program: &[u16],
    _: Option<&(String, String)>,
) {
    if project.repository.is_some() {
        kept::keep_program(project, program);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_is_kept_with_whatever_else_the_settings_hold() {
        assert_eq!(language_in(""), None);
        assert_eq!(language_in("not json"), None);
        assert_eq!(language_in(r#"{"language":"fr"}"#), None);
        assert_eq!(language_in(r#"{"language":7}"#), None);
        let first = with_language("", Language::Portuguese);
        assert_eq!(first, "{\n  \"language\": \"pt\"\n}\n");
        assert_eq!(language_in(&first), Some(Language::Portuguese));
        // Another is written over it, and what else was there stays.
        let other = with_language(r#"{"language":"pt","theme":"day"}"#, Language::English);
        assert_eq!(language_in(&other), Some(Language::English));
        assert!(other.contains(r#""theme": "day""#), "{other}");
        // What was not settings is not kept as if it were.
        let mended = with_language("[1, 2]", Language::English);
        assert_eq!(language_in(&mended), Some(Language::English));
    }

    #[test]
    fn where_parts_are_bought_is_kept_with_the_rest() {
        for unsaid in ["", "[1]", "{}", r#"{"region":"mars"}"#, r#"{"region":1}"#] {
            assert_eq!(region_in(unsaid), None, "{unsaid}");
        }
        for region in Region::ALL {
            let kept = with_setting(r#"{"language":"pt"}"#, REGION, region.key().into());
            assert_eq!(region_in(&kept), Some(region));
            assert_eq!(language_in(&kept), Some(Language::Portuguese));
        }
    }

    #[test]
    fn reports_go_without_asking_only_where_the_settings_say_so_outright() {
        for unsaid in ["", "[1]", "{}", r#"{"reports":"true"}"#, r#"{"reports":1}"#] {
            assert!(!reports_in(unsaid), "{unsaid}");
        }
        let yes = with_setting(r#"{"language":"pt"}"#, REPORTS, true.into());
        assert!(reports_in(&yes));
        assert_eq!(language_in(&yes), Some(Language::Portuguese));
        assert!(!reports_in(&with_setting(&yes, REPORTS, false.into())));
    }

    #[test]
    fn what_is_on_or_off_is_kept_with_the_rest_and_is_neither_until_it_is_said() {
        for unsaid in ["", "[1]", "{}", r#"{"calm":"true"}"#, r#"{"burn":true}"#] {
            assert_eq!(flag_in(unsaid, "calm"), None, "{unsaid}");
        }
        for on in [true, false] {
            let kept = with_setting(r#"{"language":"pt"}"#, "calm", on.into());
            assert_eq!(flag_in(&kept, "calm"), Some(on));
            assert_eq!(language_in(&kept), Some(Language::Portuguese));
        }
    }

    #[test]
    fn how_the_list_of_parts_is_left_is_kept_with_the_rest() {
        use protobench_project::Kind;

        assert_eq!(parts_in(""), shelf::Kept::default());
        assert_eq!(parts_in(r#"{"parts":7}"#), shelf::Kept::default());
        let kept = shelf::Kept {
            grid: true,
            used: vec![
                Kind::ours("resistor").with("ohms", 10e3),
                Kind::ours("servo"),
            ],
        };
        let settings = with_setting(r#"{"language":"pt"}"#, PARTS, kept.write());
        assert_eq!(parts_in(&settings), kept);
        assert_eq!(language_in(&settings), Some(Language::Portuguese));
        // A part this version does not know, or that cannot be, is passed over.
        let odd = r#"{"parts":{"grid":true,"used":[{"kind":"warp"},{"kind":"resistor","ohms":-1},
            {"kind":"servo"}]}}"#;
        assert_eq!(parts_in(odd).used, [Kind::ours("servo")]);
    }

    #[test]
    fn what_was_used_from_the_palette_is_kept_with_the_rest() {
        assert_eq!(palette_in(""), [] as [String; 0]);
        assert_eq!(palette_in(r#"{"palette":"run"}"#), [] as [String; 0]);
        let used = ["scope".to_owned(), "run".to_owned()];
        let settings = with_setting(r#"{"language":"pt"}"#, PALETTE, serde_json::json!(used));
        assert_eq!(palette_in(&settings), used);
        assert_eq!(language_in(&settings), Some(Language::Portuguese));
        // What is not a name is passed over.
        assert_eq!(palette_in(r#"{"palette":[7,"run",null]}"#), ["run"]);
    }
}
