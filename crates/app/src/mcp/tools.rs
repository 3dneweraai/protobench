//! What is done to a project itself: seeing what there is, reading, building
//! and showing it. The tools of a feature are in the file of the feature.

use super::{
    build,
    hosted::{NETS, PARTS, WIRES},
    parts, read, show,
    tool::{Done, Effect, Given, PATH, PATH_OR_EXAMPLE, Takes, Tool, say},
};
use protobench_project::BENCH_NOTES;

use crate::feature::Feature;

/// What it adds to the server.
pub(crate) const FEATURE: Feature = Feature::new("mcp").tools(TOOLS);

/// What `show` is where there is no window to open.
const SHOWN_THERE: &str = "Answers a link that opens the project in the Protobench page, in a browser, \
    in 3D and running, for the person to look at and touch: give them the link, once. The page \
    follows by itself what `build` makes next, until the person changes the project there. The \
    link works for as long as this session does.";

const TOOLS: &[Tool] = &[
    Tool::new(
        "parts",
        "What can go on the bench",
        "What can go on the bench: every kind of part with its legs and \
                settings, the pins of the board, how a breadboard joins its holes, how firmware \
                is written, as an Arduino sketch or in plain C, and the examples that come with \
                Protobench. Read it once, before the first `build`.",
        Effect::Reads,
        |call| say(parts(call.place, call.args)),
    )
    .at(10)
    .takes(&[Takes::new(
        "library",
        Given::Text,
        "The repository on GitHub of a library of parts somebody published, as owner/name: \
         the answer is what is in it, at its last version. Only for one the person asked for.",
    )])
    .for_strangers(),
    Tool::new(
        "read",
        "Read a project",
        "A project as `build` takes it: its parts with their legs, its \
                wires, the source of its firmware when that is beside it, and what is joined \
                to what. Also reads the examples, which show how circuits and firmware are \
                written here.",
        Effect::Reads,
        |call| say(read(call.place, call.args)),
    )
    .at(20)
    .takes(&[PATH_OR_EXAMPLE])
    .for_strangers(),
    Tool::new(
        "build",
        "Build a circuit and its firmware",
        "Makes or replaces a project. Name the parts and what is joined \
                (`nets`), the whole circuit each time; parts with no `legs` are put on the \
                breadboard and every wire is laid for you. With `code`, compiles the firmware, \
                an Arduino sketch or plain C. \
                With no `parts`, the circuit in the file stays as it is and only what is given \
                changes: that is how to change the firmware alone. Answers where everything \
                went and what ended up joined. When something is wrong it says what, and \
                writes nothing.",
        Effect::Replaces,
        |call| say(build(call.place, call.args, call.act)),
    )
    .at(30)
    .takes(&[
        PATH,
        Takes::new(
            "name",
            Given::Text,
            "What the project is called. Left out, as it \
                        is, or as the file.",
        ),
        Takes::new(
            "board",
            Given::OneOf(&["uno", "nano", "mega", "esp32c3_supermini"]),
            "The board it is on. Left out, the one the project has, or an Uno. Told another with \
             no `parts`, the circuit in the file goes to it as it is joined, placed and wired \
             again; with `parts` that have `legs`, those holes have to be free on it.",
        ),
        Takes::new(
            "parts",
            Given::Objects,
            "Each {\"id\": \"R1\", \"kind\": \"resistor\", \
                            \"ohms\": 220}: an `id` of its own, a `kind` and its settings as \
                            `parts` lists them. A kind of a library somebody published is \
                            owner/name:kind, and the project names that library from then \
                            on. `legs`, holes in the order of its legs, only \
                            to keep it where it is. `quarters`, 0 to 3, only to ask for a \
                            side: 0 as it is seen from the front, 2 from behind. Left out, it \
                            goes on the side it reads best from. `name`, such as \"Red light\", \
                            is what the person sees it called, 40 letters at most, and \"\" \
                            takes it away; `locked`, true or false, whether it stays where it \
                            is; `notes`, a list of {\"text\": \"The long leg is +\", \
                            \"color\": \"pink\"}, what is written beside it, 8 at most. Left \
                            out, they all stay as they are. A locked part is not moved or \
                            taken away: tell it with \"locked\": false first, only if the \
                            person wants that. With no `parts`, the project keeps the circuit \
                            it has.",
        )
        .at_most(PARTS),
        Takes::new(
            "nets",
            Given::Lists,
            "What is joined: each a list of ends that are one \
                            point, such as [\"D9\", \"R1.1\"] or [\"GND\", \"D1.-\", \"S1.2\"].",
        )
        .at_most(NETS),
        Takes::new(
            "wires",
            Given::Lists,
            "Wires to keep as they are, each [from, to] or [from, \
                            to, color], as `read` gives them. Leave out to have them all laid \
                            again from `nets`.",
        )
        .at_most(WIRES),
        Takes::new(
            "code",
            Given::Text,
            "The firmware: an Arduino sketch, with setup() and \
                            loop(), or plain C for avr-gcc, with main(). Left out, the project \
                            keeps the firmware it has, or gets one that does nothing.",
        ),
        Takes::new(
            "layout",
            Given::OneOf(&["breadboard", "loose"]),
            "Where parts with no `legs` go: in a breadboard (the \
                            default), or loose on the desk with wires from leg to leg. With a Nano, which stands \
             on it, always in the breadboard.",
        ),
        Takes::new(
            "notes",
            Given::Objects,
            "Notes on the bench, for people to read: each {\"text\": \
                            \"PWM comes from here\", \"color\": \"blue\", \"to\": \"D9\"}. \
                            `text` is 280 letters at most, `color` is yellow, blue, green or \
                            pink, and `to`, a pin or a hole, is what an arrow points at. `at`, \
                            where it is on the desk in millimeters, only to keep it there. \
                            Left out, the ones there are stay; [] takes them away.",
        )
        .at_most(BENCH_NOTES),
        Takes::new("author", Given::Text, "Who made it, if they say."),
        Takes::new(
            "license",
            Given::Text,
            "An open license. Left out, the one the project has, or \
                            CERN-OHL-P-2.0.",
        ),
    ])
    .same_again()
    .for_strangers()
    .doing(["building…", "montando…"])
    .did(Done::Changed)
    .refused(["build refused:", "montagem recusada:"]),
    Tool::new(
        "show",
        "Show a project in the window",
        "Opens a project in the Protobench window, in 3D and running, for \
                the person to look at and touch. Once is enough: the window follows the file, \
                and shows every later `build` by itself.",
        Effect::Adds,
        |call| say(show(call.place, call.args)),
    )
    .at(80)
    .takes(&[PATH])
    .same_again()
    .for_strangers_as("Show a project in the page", SHOWN_THERE)
    .doing(["opening the window…", "abrindo a janela…"])
    .did(Done::Said(["opened it in the window", "abriu na janela"])),
];

#[cfg(test)]
mod tests {
    #[test]
    fn anybody_may_build_a_project() {
        use super::super::tool::tests::has;
        has("parts", true);
        has("read", true);
        has("build", true);
        has("show", true);
    }
}
