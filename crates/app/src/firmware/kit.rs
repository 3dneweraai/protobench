//! The tools that compile for each family of chips, and the container each
//! come in.

use protobench_project::Board;

/// What compiles for a family of chips.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kit {
    /// avr-gcc, and arduino-cli with the core of Arduino for an AVR.
    Avr,
    /// arduino-cli with the core of Espressif, which has its own compiler.
    Espressif,
}

impl Kit {
    /// The one a board is compiled for with.
    pub(crate) fn of(board: Board) -> Self {
        if board.chip().avr().is_some() {
            Self::Avr
        } else {
            Self::Espressif
        }
    }

    /// What makes its container, with the libraries a sketch may include.
    pub(crate) fn dockerfile(self) -> &'static str {
        match self {
            Self::Avr => include_str!("../../../../tools/avr-tools/Dockerfile"),
            Self::Espressif => include_str!("../../../../tools/esp-tools/Dockerfile"),
        }
    }

    /// The libraries that come with its core, by name: a sketch includes each
    /// by a header of the same name.
    pub(crate) fn with_the_core(self) -> &'static [&'static str] {
        match self {
            Self::Avr => &["Wire", "SPI", "EEPROM", "SoftwareSerial"],
            Self::Espressif => &[
                "Wire",
                "SPI",
                "WiFi",
                "HTTPClient",
                "WebServer",
                "Preferences",
            ],
        }
    }

    /// What makes its container, as a person runs it.
    pub(crate) fn remake(self) -> &'static str {
        match self {
            Self::Avr => "protobench doctor --fix --docker",
            Self::Espressif => "protobench doctor --fix --esp32",
        }
    }

    /// How an arduino-cli gets its core.
    pub(crate) fn get_core(self) -> &'static str {
        match self {
            Self::Avr => "arduino-cli core install arduino:avr",
            Self::Espressif => {
                "arduino-cli core install esp32:esp32 --additional-urls \
                 https://espressif.github.io/arduino-esp32/package_esp32_index.json"
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Kit {
    /// Its core, as arduino-cli calls it.
    pub(crate) fn core(self) -> &'static str {
        match self {
            Self::Avr => "arduino:avr",
            Self::Espressif => "esp32:esp32",
        }
    }

    /// The image its container is made from: the one its Dockerfile says, or
    /// the one that was named.
    pub(crate) fn image(self) -> String {
        let (variable, image) = match self {
            Self::Avr => ("PROTOBENCH_AVR_IMAGE", super::IMAGE),
            Self::Espressif => ("PROTOBENCH_ESP_IMAGE", "protobench-esp-tools"),
        };
        std::env::var(variable).unwrap_or_else(|_| image.to_owned())
    }

    /// What an arduino-cli that compiles with it answers, and ends well. One
    /// without the core of Espressif is no compiler for an ESP32, and the
    /// container may be there.
    pub(super) fn asks(self) -> &'static [&'static str] {
        match self {
            Self::Avr => &["version"],
            Self::Espressif => &["board", "details", "--fqbn", "esp32:esp32:esp32c3"],
        }
    }
}
