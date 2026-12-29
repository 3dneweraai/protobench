//! Keeping the project between visits, in a browser, and how it is looked at.

use crate::carry::Shown;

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
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn save(_: &protobench_project::Project) {}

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

#[cfg(target_arch = "wasm32")]
const PROGRAM: &str = "protobench.program";

/// Keeps the program of a project that came from GitHub: the page has those
/// of the examples, and no other.
#[cfg(target_arch = "wasm32")]
pub(crate) fn save_program(project: &protobench_project::Project, program: &[u16]) {
    let kept = serde_json::json!({
        "repository": project.repository,
        "firmware": project.firmware,
        "hex": protobench_publish::write_hex(program),
    });
    if let Some(storage) = storage() {
        let _ = storage.set_item(PROGRAM, &kept.to_string());
    }
}

/// The program that was kept, if it is the one of this project.
#[cfg(target_arch = "wasm32")]
pub(crate) fn load_program(project: &protobench_project::Project) -> Option<Vec<u16>> {
    let kept: serde_json::Value =
        serde_json::from_str(&storage()?.get_item(PROGRAM).ok()??).ok()?;
    let text = |key: &str| kept.get(key).and_then(serde_json::Value::as_str);
    let is_its = text("repository") == project.repository.as_deref()
        && project.repository.is_some()
        && text("firmware") == Some(project.firmware.as_str());
    let hex = text("hex").filter(|_| is_its)?;
    protobench_engine_avr::parse_hex(hex).ok()
}

/// On a desktop nothing is kept between visits but what is on GitHub.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn save_program(_: &protobench_project::Project, _: &[u16]) {}
