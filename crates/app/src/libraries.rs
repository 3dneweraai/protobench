//! The Arduino libraries a sketch may include: the ones the container of the
//! compilers is made with, and the ones an arduino-cli says it has.

use std::fmt::Write as _;

#[cfg(not(target_arch = "wasm32"))]
use serde_json::Value;

use crate::{
    firmware::{Kit, files},
    text::Language,
};

/// What is there and is not told: one that only another library needs, and
/// one of the core for the boards whose chip has USB, which the Uno's has not.
const NOT_TOLD: [&str; 2] = ["Adafruit_I2CDevice.h", "HID.h"];

/// A library the container is made with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Library {
    /// Its name and its version, as arduino-cli is asked for them.
    pub(crate) asked: &'static str,
    /// What a sketch includes.
    pub(crate) header: &'static str,
    /// Its license.
    pub(crate) license: &'static str,
}

impl Library {
    /// Its name, as the Arduino IDE lists it.
    pub(crate) fn name(&self) -> &'static str {
        self.asked
            .split_once('@')
            .map_or(self.asked, |(name, _)| name)
    }
}

/// The libraries the container is made with, read from what it is made from:
/// they are written down there and nowhere else.
pub(crate) fn kept(kit: Kit) -> impl Iterator<Item = Library> {
    kit.dockerfile().lines().filter_map(|line| {
        let line = line.trim().strip_prefix('\'')?.strip_suffix("' \\")?;
        let mut told = line.split('|');
        let (asked, header, license) = (told.next()?, told.next()?, told.next()?);
        (asked.contains('@') && told.next().is_none()).then_some(Library {
            asked,
            header,
            license,
        })
    })
}

/// How an arduino-cli gets these.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn how_to_get(these: &[Library]) -> String {
    let asked: Vec<String> = these
        .iter()
        .map(|one| format!("\"{}\"", one.asked))
        .collect();
    format!("arduino-cli lib install {}", asked.join(" "))
}

/// A library that is there: its name, and what a sketch includes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct There {
    pub(crate) name: String,
    pub(crate) header: String,
}

/// The ones that are in the container.
pub(crate) fn in_the_container(kit: Kit) -> Vec<There> {
    let own = kit.with_the_core().iter().map(|name| There {
        name: (*name).to_owned(),
        header: format!("{name}.h"),
    });
    let kept = kept(kit).map(|library| There {
        name: library.name().to_owned(),
        header: library.header.to_owned(),
    });
    own.chain(kept).collect()
}

/// The ones an arduino-cli says it has for these chips, asked with `lib list
/// --all --json`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn listed(said: &str, kit: Kit) -> Option<Vec<There>> {
    let said: Value = serde_json::from_str(said).ok()?;
    // With none at all, there is no list.
    let all = said["installed_libraries"].as_array().cloned();
    let there = all.unwrap_or_default().into_iter().filter_map(|one| {
        let library = &one["library"];
        // One that came with another core is of other chips.
        let core = library["container_platform"].as_str();
        if core.is_some_and(|core| !core.starts_with(kit.core())) {
            return None;
        }
        let name = library["name"].as_str()?.to_owned();
        let mut headers = library["provides_includes"].as_array()?.iter();
        let known = kept(kit).find(|kept| kept.name() == name);
        let known = known.map(|kept| kept.header);
        let header = known.or_else(|| headers.next().and_then(Value::as_str))?;
        Some(There {
            header: header.to_owned(),
            name,
        })
    });
    Some(there.collect())
}

/// What a sketch includes for these, in the order of the alphabet.
pub(crate) fn headers(there: &[There]) -> Vec<&str> {
    let mut headers: Vec<&str> = there
        .iter()
        .map(|one| one.header.as_str())
        .filter(|header| !NOT_TOLD.contains(header))
        .collect();
    headers.sort_unstable_by_key(|header| header.to_lowercase());
    headers.dedup();
    headers
}

/// The ones the container is made with that are not among these.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn lacking(there: &[There], kit: Kit) -> Vec<Library> {
    kept(kit)
        .filter(|kept| !there.iter().any(|one| one.name == kept.name()))
        .collect()
}

/// The header a compiler said it did not find: `DHT.h`.
pub(crate) fn missing(said: &str) -> Option<&str> {
    let line = said
        .lines()
        .find(|line| line.ends_with(": No such file or directory") && line.contains("error: "))?;
    let line = line.strip_suffix(": No such file or directory")?;
    let (_, header) = line.rsplit_once("error: ")?;
    Some(header.trim())
}

/// What to say of a header that was not found, with the libraries there are.
pub(crate) fn no_library(header: &str, there: &[There], kit: Kit, language: Language) -> String {
    let mut told = match language {
        Language::English => {
            format!("There is no library with {header} here, and none is fetched.")
        }
        Language::Portuguese => {
            format!("Não há aqui uma biblioteca com {header}, e nenhuma é buscada.")
        }
    };
    // One that is known, and is not where this was compiled.
    if let Some(library) = kept(kit).find(|library| library.header == header) {
        let (name, asked, remake) = (library.name(), library.asked, kit.remake());
        let _ = match language {
            Language::English => write!(
                told,
                " It is of the library \"{name}\", which the container of Protobench has: \
                 `{remake}` makes it again. An arduino-cli gets it with \
                 `arduino-cli lib install \"{asked}\"`."
            ),
            Language::Portuguese => write!(
                told,
                " Ela é da biblioteca \"{name}\", que o contêiner do Protobench tem: \
                 `{remake}` o faz de novo. Um arduino-cli a obtém com `arduino-cli \
                 lib install \"{asked}\"`."
            ),
        };
    } else if files::is_name(header) {
        // It may be no library, but another tab the sketch came with.
        let mark = files::mark(header);
        let _ = match language {
            Language::English => write!(
                told,
                " If it is a file that came with the program, put what it has at the end of the \
                 program, after a line `{mark}`."
            ),
            Language::Portuguese => write!(
                told,
                " Se é um arquivo que veio com o programa, ponha o que ele tem no fim do \
                 programa, depois de uma linha `{mark}`."
            ),
        };
    }
    let mut headers = headers(there);
    headers.retain(|one| *one != header);
    if headers.is_empty() {
        told += language.pick(
            " The arduino-cli of this computer has none.\n",
            " O arduino-cli deste computador não tem nenhuma.\n",
        );
    } else {
        let are = language.pick("The ones there are", "As que há");
        let _ = writeln!(told, " {are}: {}.", headers.join(", "));
    }
    told
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_libraries_are_read_from_what_the_container_is_made_from() {
        let kept: Vec<Library> = kept(Kit::Avr).collect();
        let servo = Library {
            asked: "Servo@1.3.0",
            header: "Servo.h",
            license: "LGPL-2.1-or-later",
        };
        assert_eq!(kept[0], servo);
        for name in [
            "LiquidCrystal",
            "LiquidCrystal I2C",
            "Adafruit NeoPixel",
            "FastLED",
            "DHT sensor library",
            "Adafruit SSD1306",
            "Adafruit GFX Library",
            "U8g2",
            "Keypad",
            "Encoder",
            "NewPing",
            "Stepper",
            "AccelStepper",
            "RTClib",
            "SD",
            "Adafruit ST7735 and ST7789 Library",
            "Adafruit ILI9341",
            "Adafruit MPU6050",
            "MPU6050",
            "IRremote",
            "Adafruit BME280 Library",
            "Adafruit BMP280 Library",
            "Adafruit AHTX0",
            "Adafruit SHT31 Library",
            "Adafruit HTU21DF Library",
            "Adafruit ADS1X15",
            "Adafruit INA219",
            "Adafruit MCP4725",
            "Adafruit MCP23017 Arduino Library",
            "Adafruit PCF8574",
            "Adafruit PWM Servo Driver Library",
            "Adafruit TCS34725",
            "Adafruit_VL53L0X",
            "Adafruit HMC5883 Unified",
            "Adafruit SH110X",
            "BH1750",
            "QMC5883LCompass",
            "VL53L0X",
            "LM75A Arduino library",
            "GyverBME280",
            "AHT20",
            "SHT31",
            "ADS1X15",
            "INA219_WE",
            "MCP4725",
            "MCP23017",
            "PCF8574",
            "OneWire",
            "DallasTemperature",
            "HX711 Arduino Library",
            "TM1637",
            "LedControl",
            "MD_MAX72XX",
            "MD_Parola",
        ] {
            assert!(kept.iter().any(|one| one.name() == name), "{name}");
        }
        // Each at one version, with a license.
        for library in &kept {
            let (_, version) = library.asked.split_once('@').unwrap();
            let is_exact = version.split('.').all(|part| part.parse::<u32>().is_ok());
            assert!(is_exact && version.contains('.'), "{library:?}");
            let ending = library.header.rsplit_once('.').unwrap().1;
            assert!(["h", "hpp"].contains(&ending), "{library:?}");
            assert!(!library.license.is_empty(), "{library:?}");
        }
        // And every line that looks like one is one.
        let lines = Kit::Avr.dockerfile().lines();
        let lines = lines.filter(|line| line.contains(".h|") || line.contains(".hpp|"));
        assert_eq!(lines.count(), kept.len());
        assert!(how_to_get(&kept).contains(" \"LiquidCrystal I2C@1.1.2\" "));
    }

    #[test]
    fn a_header_that_is_not_there_is_told_with_the_ones_that_are() {
        let said = "sketch.ino:1:10: fatal error: PubSubClient.h: No such file or directory\n \
                    #include <PubSubClient.h>\n          ^~~~~~~\ncompilation terminated.";
        assert_eq!(missing(said), Some("PubSubClient.h"));
        let told = no_library(
            "PubSubClient.h",
            &in_the_container(Kit::Avr),
            Kit::Avr,
            Language::English,
        );
        assert!(told.starts_with("There is no library with PubSubClient.h here"));
        // One that is a file of the person goes where it says.
        let of_a_tab = no_library("pitches.h", &[], Kit::Avr, Language::Portuguese);
        let mark = of_a_tab.split('`').nth(1).unwrap();
        let whole = format!("void setup() {{}}\nvoid loop() {{}}\n{mark}\n#define NOTE_A4 440\n");
        assert_eq!(files::all(&whole)[1].name, "pitches.h");
        // And one that is of a library is told as such.
        assert!(!no_library("Servo.h", &[], Kit::Avr, Language::English).contains("file:"));
        for header in ["DHT.h", "Servo.h", "Wire.h", "LiquidCrystal_I2C.h"] {
            assert!(told.contains(header), "{told}");
        }
        // What is there only for others is not offered, nor a library to get.
        assert!(!told.contains("Adafruit_I2CDevice.h"), "{told}");
        assert!(!told.contains("lib install"), "{told}");
        assert_eq!(missing("sketch.ino:3:1: error: expected ';'"), None);
    }

    #[test]
    fn a_known_library_that_is_not_there_is_told_with_how_to_get_it() {
        let told = no_library("DHT.h", &[], Kit::Avr, Language::English);
        assert!(told.contains("\"DHT sensor library\""), "{told}");
        assert!(
            told.contains("arduino-cli lib install \"DHT sensor library@1.4.7\""),
            "{told}"
        );
        assert!(told.ends_with("has none.\n"), "{told}");
        // Whatever else is thought to be there, it is not.
        let told = no_library(
            "DHT.h",
            &in_the_container(Kit::Avr),
            Kit::Avr,
            Language::English,
        );
        assert!(!told.contains(" DHT.h,"), "{told}");
    }

    #[test]
    fn an_arduino_cli_says_which_it_has() {
        let said = r#"{"installed_libraries": [
            {"library": {"name": "Adafruit GFX Library", "version": "2.0.1",
                "provides_includes": ["Adafruit_GrayOLED.h", "Adafruit_GFX.h"]}},
            {"library": {"name": "PubSubClient", "version": "2.8.0",
                "provides_includes": ["PubSubClient.h"]}},
            {"library": {"name": "HID", "version": "1.0", "provides_includes": ["HID.h"]}},
            {"library": {"name": "Broken"}}
        ]}"#;
        let there = listed(said, Kit::Avr).unwrap();
        assert_eq!(there.len(), 3);
        assert_eq!(headers(&there), ["Adafruit_GFX.h", "PubSubClient.h"]);
        let lacking = lacking(&listed(said, Kit::Avr).unwrap(), Kit::Avr);
        assert_eq!(lacking.len(), kept(Kit::Avr).count() - 1);
        assert_eq!(listed("{}", Kit::Avr), Some(Vec::new()));
        assert_eq!(listed("not JSON", Kit::Avr), None);
    }
}
