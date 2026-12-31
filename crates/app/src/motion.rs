//! Whether the person asked their system for less motion, which what moves
//! on the bench by itself goes by.

/// Whether they did. A desktop is asked once, aside, and until it answers it
/// is as if they had not.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn is_reduced() -> bool {
    use std::sync::{Once, OnceLock};
    static ASKED: Once = Once::new();
    static SAID: OnceLock<bool> = OnceLock::new();
    ASKED.call_once(|| {
        std::thread::spawn(|| SAID.set(asks_for_less()));
    });
    SAID.get().copied().unwrap_or(false)
}

/// A test is the same on any computer.
#[cfg(test)]
pub(crate) fn is_reduced() -> bool {
    false
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn is_reduced() -> bool {
    use wasm_bindgen::{JsCast, JsValue};
    let asks = || {
        let window: JsValue = web_sys::window()?.into();
        let get = |of: &JsValue, name: &str| js_sys::Reflect::get(of, &name.into()).ok();
        let matches: js_sys::Function = get(&window, "matchMedia")?.dyn_into().ok()?;
        let query = "(prefers-reduced-motion: reduce)".into();
        get(&matches.call1(&window, &query).ok()?, "matches")?.as_bool()
    };
    asks().unwrap_or(false)
}

/// What a program of the system says, or nothing.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
fn said(program: &str, args: &[&str]) -> String {
    let mut ask = std::process::Command::new(program);
    ask.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// So that no black window flashes: `CREATE_NO_WINDOW`.
        const UNSEEN: u32 = 0x0800_0000;
        ask.creation_flags(UNSEEN);
    }
    let said = ask.stderr(std::process::Stdio::null()).output();
    said.map_or_else(
        |_| String::new(),
        |said| String::from_utf8_lossy(&said.stdout).into_owned(),
    )
}

#[cfg(all(windows, not(test)))]
fn asks_for_less() -> bool {
    let desk = r"HKCU\Control Panel\Desktop";
    is_still_by_mask(&said("reg", &["query", desk, "/v", "UserPreferencesMask"]))
}

#[cfg(all(target_os = "macos", not(test)))]
fn asks_for_less() -> bool {
    let domain = "com.apple.universalaccess";
    said("defaults", &["read", domain, "reduceMotion"]).trim() == "1"
}

/// The two desktops that most of them are made of.
#[cfg(all(
    not(any(windows, target_os = "macos", target_arch = "wasm32")),
    not(test)
))]
fn asks_for_less() -> bool {
    use std::path::PathBuf;
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let home = || Some(PathBuf::from(std::env::var_os("HOME")?).join(".config"));
    let kde = config.or_else(home).map(|folder| folder.join("kdeglobals"));
    let kde = kde.and_then(|file| std::fs::read_to_string(file).ok());
    let gnome = "org.gnome.desktop.interface";
    kde.is_some_and(|settings| is_still_by_factor(&settings))
        || said("gsettings", &["get", gnome, "enable-animations"]).trim() == "false"
}

/// Whether the settings of KDE say that nothing takes time to move.
#[cfg(all(not(target_arch = "wasm32"), any(test, unix)))]
#[cfg_attr(all(target_os = "macos", not(test)), expect(dead_code))]
fn is_still_by_factor(settings: &str) -> bool {
    let mut lines = settings.lines().map(str::trim);
    let factor = lines.find_map(|line| line.strip_prefix("AnimationDurationFactor="));
    factor.and_then(|factor| factor.parse::<f64>().ok()) == Some(0.0)
}

/// Whether the mask of what Windows does on the desk says that nothing in a
/// window moves: the second bit of its fifth byte is off.
#[cfg(all(not(target_arch = "wasm32"), any(test, windows)))]
fn is_still_by_mask(said: &str) -> bool {
    let mut words = said.split_whitespace();
    let mask = words
        .find(|word| *word == "REG_BINARY")
        .and_then(|_| words.next());
    let byte = mask.and_then(|mask| u8::from_str_radix(mask.get(8..10)?, 16).ok());
    byte.is_some_and(|byte| byte & 0x02 == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_each_system_says_of_motion_is_read() {
        let kde = |factor: &str| format!("[KDE]\nAnimationDurationFactor={factor}\nother=0\n");
        assert!(is_still_by_factor(&kde("0")));
        assert!(!is_still_by_factor(&kde("1")));
        assert!(!is_still_by_factor(""));

        let windows = |mask: &str| {
            format!(
                "\r\nHKEY_CURRENT_USER\\Control Panel\\Desktop\r\n    UserPreferencesMask    \
                 REG_BINARY    {mask}\r\n"
            )
        };
        assert!(!is_still_by_mask(&windows("9E3E078012000000")));
        assert!(is_still_by_mask(&windows("9032078010000000")));
        // What says nothing asks for nothing.
        for said in ["", "ERROR: not found", &windows("90"), &windows("")] {
            assert!(!is_still_by_mask(said), "{said}");
        }
    }
}
