//! The functions whose last digits every system has its own of: here they are
//! the same on all of them, and in a browser.

#[cfg(test)]
thread_local! {
    /// Whether a test asked for the functions of this system instead.
    static OF_THE_SYSTEM: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// How often the solver went around, to compare one with the other.
    pub(crate) static ROUNDS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

pub(crate) fn exp(of: f64) -> f64 {
    #[cfg(test)]
    if OF_THE_SYSTEM.get() {
        // Expected, and not allowed: where nobody forbids it any more, this
        // says so.
        #[expect(clippy::disallowed_methods)]
        return of.exp();
    }
    libm::exp(of)
}

pub(crate) fn log(of: f64) -> f64 {
    #[cfg(test)]
    if OF_THE_SYSTEM.get() {
        #[expect(clippy::disallowed_methods)]
        return of.ln();
    }
    libm::log(of)
}

/// Does something with the functions of this system.
#[cfg(test)]
pub(crate) fn of_the_system<T>(act: impl FnOnce() -> T) -> T {
    OF_THE_SYSTEM.set(true);
    let done = act();
    OF_THE_SYSTEM.set(false);
    done
}

#[cfg(test)]
mod tests {
    /// Every crate that simulates forbids the same, and forbids it at all.
    #[test]
    fn what_differs_from_one_system_to_another_is_forbidden_where_it_matters() {
        let all = [
            include_str!("../clippy.toml"),
            include_str!("../../air/clippy.toml"),
            include_str!("../../engine-avr/clippy.toml"),
            include_str!("../../engine-esp/clippy.toml"),
            include_str!("../../instruments/clippy.toml"),
            include_str!("../../parts/clippy.toml"),
            include_str!("../../project/clippy.toml"),
        ];
        for one in all {
            assert_eq!(one, all[0]);
            for method in ["exp", "ln", "powf", "sin", "cos", "tanh"] {
                for number in ["f32", "f64"] {
                    let path = format!("path = \"{number}::{method}\"");
                    assert!(one.contains(&path), "{path}");
                }
            }
        }
    }
}
