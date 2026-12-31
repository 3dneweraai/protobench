//! What each part is in KiCad: its symbol, its footprint, and which pin of
//! them each of its legs is.

use protobench_project::{Kind, Terminal};

/// What KiCad has for one of our parts.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Entry {
    /// The library of its symbol, and what it is called there.
    pub(crate) library: &'static str,
    pub(crate) name: &'static str,
    /// What is soldered in its place, with its library.
    pub(crate) footprint: &'static str,
    /// The pins of the symbol each leg is, in the order of [`Kind::legs`]. The
    /// pads of the footprint have the same numbers.
    pub(crate) pins: &'static [&'static [&'static str]],
    /// Whether what goes to the board is on the right of the symbol.
    pub(crate) is_backwards: bool,
    /// Whether what stands out of it goes over it when it lies.
    pub(crate) is_upright: bool,
    /// How much of a wire each leg has, where the symbol needs it to be clear
    /// of what it is joined to.
    pub(crate) lead: i32,
}

/// The library of the symbols KiCad has none for.
pub(crate) const OWN: &str = "Protobench";

/// The board, which the one that is made of the project stands on.
pub(crate) const BOARD: Entry = entry(
    "MCU_Module",
    "Arduino_UNO_R3",
    "Protobench:Arduino_UNO_R3_Shield",
    &[],
);

/// Where a supply of their own comes in, for motors and all that takes much.
pub(crate) const SUPPLY: Entry = entry(
    OWN,
    "Supply_5V",
    "TerminalBlock_Phoenix:TerminalBlock_Phoenix_MKDS-1,5-2_1x02_P5.00mm_Horizontal",
    IN_ORDER,
);
/// What feeds them from the board instead, while it is on.
pub(crate) const JUMPER: Entry = entry(
    "Jumper",
    "Jumper_2_Open",
    "Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical",
    IN_ORDER,
);

const fn entry(
    library: &'static str,
    name: &'static str,
    footprint: &'static str,
    pins: &'static [&'static [&'static str]],
) -> Entry {
    Entry {
        library,
        name,
        footprint,
        pins,
        is_backwards: false,
        is_upright: false,
        lead: 0,
    }
}

/// The pins of the symbol of the board that a pin of ours is. KiCad has each
/// `GND` of it, and ours is all of them.
pub(crate) fn board_pins(terminal: Terminal) -> &'static [&'static str] {
    const DIGITAL: [&[&str]; 14] = [
        &["15"],
        &["16"],
        &["17"],
        &["18"],
        &["19"],
        &["20"],
        &["21"],
        &["22"],
        &["23"],
        &["24"],
        &["25"],
        &["26"],
        &["27"],
        &["28"],
    ];
    const ANALOG: [&[&str]; 6] = [&["9"], &["10"], &["11"], &["12"], &["13"], &["14"]];
    match terminal {
        Terminal::Digital(n) => DIGITAL.get(usize::from(n)).copied().unwrap_or(&[]),
        Terminal::Analog(n) => ANALOG.get(usize::from(n)).copied().unwrap_or(&[]),
        Terminal::Five => &["5"],
        Terminal::Ground => &["6", "7", "29"],
        _ => &[],
    }
}

/// Two pins, the first leg on the first.
const IN_ORDER: &[&[&str]] = &[&["1"], &["2"]];
/// Those with a cathode, which KiCad counts first: our `+` is the second.
const ANODE_FIRST: &[&[&str]] = &[&["2"], &["1"]];

/// The symbol of a part. `is_spare_free` is whether the third leg of a DHT22,
/// which is joined to nothing inside it, is joined to nothing outside, or to
/// its ground: KiCad has it as a second ground.
pub(crate) fn of(kind: Kind, is_spare_free: bool) -> Entry {
    match kind {
        Kind::Resistor { .. } => entry(
            "Device",
            "R",
            "Resistor_THT:R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal",
            IN_ORDER,
        ),
        Kind::Led { .. } => entry("Device", "LED", "LED_THT:LED_D5.0mm", ANODE_FIRST),
        Kind::Diode => entry(
            "Diode",
            "1N4148",
            "Diode_THT:D_DO-35_SOD27_P7.62mm_Horizontal",
            ANODE_FIRST,
        ),
        Kind::Button => Entry {
            is_upright: true,
            ..entry(
                "Switch",
                "SW_Push",
                "Button_Switch_THT:SW_PUSH_6mm_H5mm",
                IN_ORDER,
            )
        },
        Kind::Switch { .. } => Entry {
            is_upright: true,
            ..entry(
                "Switch",
                "SW_SPST",
                "Button_Switch_THT:SW_DIP_SPSTx01_Slide_9.78x4.72mm_W7.62mm_P2.54mm",
                IN_ORDER,
            )
        },
        Kind::LightSensor { .. } => entry(
            "Device",
            "R_Photo",
            "OptoDevice:R_LDR_5.1x4.3mm_P3.4mm_Vertical",
            IN_ORDER,
        ),
        Kind::TemperatureSensor { .. } => entry(
            "Device",
            "Thermistor_NTC",
            "Resistor_THT:R_Axial_DIN0204_L3.6mm_D1.6mm_P5.08mm_Horizontal",
            IN_ORDER,
        ),
        Kind::Buzzer | Kind::PassiveBuzzer => Entry {
            lead: 1,
            ..entry(
                "Device",
                "Buzzer",
                "Buzzer_Beeper:Buzzer_12x9.5RM7.6",
                IN_ORDER,
            )
        },
        Kind::Potentiometer { .. } => Entry {
            is_backwards: true,
            ..entry(
                "Device",
                "R_Potentiometer",
                "Potentiometer_THT:Potentiometer_Alps_RK09K_Single_Vertical",
                &[&["1"], &["2"], &["3"]],
            )
        },
        Kind::Capacitor { .. } => entry(
            "Device",
            "C",
            "Capacitor_THT:C_Disc_D5.0mm_W2.5mm_P5.00mm",
            IN_ORDER,
        ),
        Kind::Electrolytic { .. } => entry(
            "Device",
            "C_Polarized",
            "Capacitor_THT:CP_Radial_D6.3mm_P2.50mm",
            IN_ORDER,
        ),
        Kind::Transistor => entry(
            "Transistor_BJT",
            "PN2222A",
            "Package_TO_SOT_THT:TO-92_Inline_Wide",
            &[&["3"], &["2"], &["1"]],
        ),
        Kind::DistanceSensor { .. } => entry(
            OWN,
            "HC-SR04",
            "Protobench:HC-SR04_Upright",
            &[&["1"], &["2"], &["3"], &["4"]],
        ),
        Kind::MotionSensor { .. } => entry(
            OWN,
            "HC-SR501",
            "Connector_PinHeader_2.54mm:PinHeader_1x03_P2.54mm_Vertical",
            &[&["1"], &["2"], &["3"]],
        ),
        Kind::RgbLed => Entry {
            is_backwards: true,
            ..entry(
                "Device",
                "LED_RKGB",
                "LED_THT:LED_D5.0mm-4_RGB_Wide_Pins",
                &[&["1"], &["2"], &["3"], &["4"]],
            )
        },
        Kind::SevenSegment => entry(
            "Display_Character",
            "D168K",
            "Display_7Segment:D1X8K",
            &[
                &["1"],
                &["2"],
                &["3"],
                &["4"],
                &["5"],
                &["10"],
                &["9"],
                &["8"],
                &["7"],
                &["6"],
            ],
        ),
        Kind::Servo => entry(
            "Motor",
            "Motor_Servo",
            "Connector_PinHeader_2.54mm:PinHeader_1x03_P2.54mm_Vertical",
            &[&["3"], &["2"], &["1"]],
        ),
        Kind::Motor => entry(
            "Motor",
            "Motor_DC",
            "TerminalBlock_Phoenix:TerminalBlock_Phoenix_MKDS-1,5-2_1x02_P5.00mm_Horizontal",
            IN_ORDER,
        ),
        Kind::Relay => entry(
            "Relay",
            "SANYOU_SRD_Form_C",
            "Relay_THT:Relay_SPDT_SANYOU_SRD_Series_Form_C",
            &[&["5"], &["2"], &["4"], &["1"], &["3"]],
        ),
        Kind::Lcd => entry(
            OWN,
            "LCD_16x2_I2C",
            "Connector_PinHeader_2.54mm:PinHeader_1x04_P2.54mm_Vertical",
            &[&["1"], &["2"], &["3"], &["4"]],
        ),
        Kind::ShiftRegister => entry(
            "74xx",
            "74HC595",
            "Package_DIP:DIP-16_W7.62mm",
            &[
                &["1"],
                &["2"],
                &["3"],
                &["4"],
                &["5"],
                &["6"],
                &["7"],
                &["8"],
                &["9"],
                &["10"],
                &["11"],
                &["12"],
                &["13"],
                &["14"],
                &["15"],
                &["16"],
            ],
        ),
        Kind::Oled => entry(
            OWN,
            "OLED_128x64_I2C",
            "Protobench:OLED_0.96in_128x64_I2C",
            &[&["1"], &["2"], &["3"], &["4"]],
        ),
        Kind::Dht22 { .. } if is_spare_free => Entry {
            is_backwards: true,
            ..entry(
                "Sensor",
                "AM2302",
                "Sensor:ASAIR_AM2302_P2.54mm_Vertical",
                &[&["1"], &["2"], &[], &["3", "4"]],
            )
        },
        Kind::Dht11 { .. } | Kind::Dht22 { .. } => Entry {
            is_backwards: true,
            ..entry(
                "Sensor",
                "DHT11",
                "Sensor:Aosong_DHT11_5.5x12.0_P2.54mm",
                &[&["1"], &["2"], &["3"], &["4"]],
            )
        },
        Kind::Encoder { .. } => entry(
            OWN,
            "KY-040",
            "Connector_PinHeader_2.54mm:PinHeader_1x05_P2.54mm_Vertical",
            &[&["1"], &["2"], &["3"], &["4"], &["5"]],
        ),
        Kind::Keypad => entry(
            OWN,
            "Keypad_4x4",
            "Connector_PinHeader_2.54mm:PinHeader_1x08_P2.54mm_Vertical",
            &[
                &["1"],
                &["2"],
                &["3"],
                &["4"],
                &["5"],
                &["6"],
                &["7"],
                &["8"],
            ],
        ),
        Kind::Ws2812 => entry(
            OWN,
            "WS2812B_Stick_8",
            "Connector_PinHeader_2.54mm:PinHeader_1x03_P2.54mm_Vertical",
            &[&["1"], &["2"], &["3"]],
        ),
    }
}

/// What is written as the value of a part, as people do in KiCad, where a
/// value is matched letter by letter and has no spaces: `220`, `4.7k`,
/// `100nF`. Nothing where the symbol already tells.
pub(crate) fn value(kind: Kind) -> String {
    if kind == Kind::Relay {
        return "SRD-05VDC-SL-C".to_owned();
    }
    let mut text = crate::value(kind);
    for (from, to) in [
        (" kΩ", "k"),
        (" MΩ", "M"),
        (" Ω", ""),
        (" µF", "uF"),
        (" nF", "nF"),
        (" pF", "pF"),
        (" × ", "x"),
    ] {
        text = text.replace(from, to);
    }
    text
}
