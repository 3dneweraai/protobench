//! Keeping the project between visits, in a browser.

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
