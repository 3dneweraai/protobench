//! Every example, for the tests that run them all: its name, the project and
//! the program.

macro_rules! examples {
    ($($project:literal $program:literal),* $(,)?) => {
        [$((
            $project,
            include_str!(concat!("../../../../examples/", $project, "/", $project, ".json")),
            include_str!(concat!("../../../../examples/", $program, "/", $program, ".hex")),
        )),*]
    };
}

pub(crate) const EXAMPLES: [(&str, &str, &str); 23] = examples![
    "alarm" "alarm",
    "blink" "blink",
    "chaser" "chaser",
    "conveyor" "conveyor",
    "crossing" "crossing",
    "dimmer" "dimmer",
    "fan" "fan",
    "filter" "filter",
    "level" "level",
    "loose" "blink",
    "melody" "melody",
    "nightlight" "nightlight",
    "parking" "parking",
    "plotter" "plotter",
    "rainbow" "rainbow",
    "remote" "remote",
    "safe" "safe",
    "stored" "blink",
    "talk" "talk",
    "thermometer" "thermometer",
    "turntable" "turntable",
    "volume" "volume",
    "weather" "weather",
];
