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

/// On a desktop a project is a file of the person's: nothing writes over it on
/// its own.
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
