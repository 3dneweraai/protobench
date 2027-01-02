//! `network`: the Wi-Fi around the bench of a project.

use protobench_project::{Project, Served, Wireless};
use serde_json::Value;

use crate::mcp::tool::{Call, Done, Effect, Given, PATH, Takes, Tool, say};

/// How many pages a call puts or takes away at most, on a server open to all.
const MOST: usize = 16;

/// What an assistant can ask of it.
pub(super) const TOOLS: &[Tool] = &[Tool::new(
    "network",
    "Set the Wi-Fi around a board",
    "Sets the Wi-Fi around the bench of a project whose board has a radio, such as an ESP32, and \
     writes the project: the name and the password the program asks for, and what the web \
     server on it answers. All names lead to that server, so a program that asks \
     http://api.example.com/weather for something gets the page /weather from here; it is also \
     an MQTT broker, on 1883, and tells the time. Nothing goes to the Internet, and there is no \
     HTTPS. `run` then tells who joined, what was asked and published, and opens the pages the \
     program serves. With none of these, tells how it is set.",
    Effect::Replaces,
    |call| say(network(call)),
)
.at(75)
.takes(&[
    PATH,
    Takes::new(
        "name",
        Given::Text,
        "The name of the network, as the program has it. \"Protobench\" unless told otherwise.",
    ),
    Takes::new(
        "password",
        Given::Text,
        "Its password, as the program has it, of 8 to 63 characters; \"\" for an open one. Never \
         a real one: who opens the project reads it.",
    ),
    Takes::new(
        "pages",
        Given::Objects,
        "What the server answers: {\"path\": \"/weather\", \"content\": \"{\\\"celsius\\\": \
         21}\"}, with \"status\" when it is not 200. One at the path of another takes its place.",
    )
    .at_most(MOST),
    Takes::new(
        "remove",
        Given::Texts,
        "The path of each page to take away, such as [\"/weather\"].",
    )
    .at_most(MOST),
])
.for_strangers()
.doing(["setting the Wi-Fi…", "ajustando o Wi-Fi…"])
.did(Done::Said([
    "set the Wi-Fi of the bench",
    "ajustou o Wi-Fi da bancada",
]))];

/// The project with its network as it was asked for.
fn changed(was: &Project, args: &Value) -> Result<Project, String> {
    let Some(before) = was.wireless() else {
        let board = was.board.called()[0];
        return Err(format!(
            "the {board} has no radio, so there is no network around it"
        ));
    };
    let mut now = before.clone();
    if let Some(name) = args["name"].as_str() {
        name.clone_into(&mut now.name);
    }
    if let Some(password) = args["password"].as_str() {
        now.password = (!password.is_empty()).then(|| password.to_owned());
    }
    for path in args["remove"].as_array().into_iter().flatten() {
        let known = now.pages.iter().position(|page| path == &*page.path);
        now.pages.remove(known.ok_or_else(|| {
            let all: Vec<&str> = before.pages.iter().map(|page| &*page.path).collect();
            format!("there is no page at {path}: there is [{}]", all.join(", "))
        })?);
    }
    for told in args["pages"].as_array().into_iter().flatten() {
        let page: Served = serde_json::from_value(told.clone()).map_err(|why| {
            format!("{told}: {why}: a page is {{\"path\": \"/\", \"content\": \"\"}}")
        })?;
        match now.pages.iter_mut().find(|known| known.path == page.path) {
            Some(known) => *known = page,
            None => now.pages.push(page),
        }
    }
    let mut project = was.clone();
    if now != before {
        // One that is as usual has nothing to say.
        project.network = (now != Wireless::default()).then_some(now);
    }
    project.check()?;
    Ok(project)
}

fn network(call: &mut Call) -> Result<String, String> {
    let args = call.args;
    let done = call.rewrite(|was| changed(was, args))?;
    let now = serde_json::to_string(&done.now.wireless()).map_err(|why| why.to_string())?;
    Ok(format!("{}The network: {now}\n", done.said))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use protobench_project::program_of_image;
    use protobench_publish::write_hex;
    use serde_json::json;

    use super::*;
    use crate::mcp::tests::call;

    /// An ESP32-C3 on file, with a program that joins a network, asks a page
    /// of it, talks to a broker and serves a page.
    fn on_file(name: &str) -> String {
        let folder = format!("protobench-test-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("bench.json");
        let project = include_str!("../../../project/tests/esp32c3.json");
        let mut project = Project::read(project).unwrap();
        project.firmware = "bench.hex".into();
        std::fs::write(&path, project.write().unwrap()).unwrap();
        let program = include_bytes!("../../../engine-esp/programs/serving.bin");
        let program = write_hex(&program_of_image(program));
        std::fs::write(path.with_extension("hex"), program).unwrap();
        path.to_string_lossy().into_owned()
    }

    fn well(tool: &str, args: &Value) -> String {
        let (told, wrong) = call(tool, args);
        assert!(!wrong, "{told}");
        told
    }

    #[test]
    fn anybody_may_set_the_network_of_a_bench() {
        crate::mcp::tool::tests::has("network", true);
    }

    #[test]
    fn an_assistant_joins_a_program_to_a_network_and_hears_what_it_does() {
        let path = on_file("network");
        let run = |steps: Value| well("run", &json!({"path": path, "steps": steps}));
        // The program has another network in it.
        let told = run(json!([{"ms": 2_000}]));
        let what = "looks for a network called \"home\"";
        assert!(told.contains(what), "{told}");
        // And a password.
        well("network", &json!({"path": path, "name": "home"}));
        let told = run(json!([{"ms": 2_000}]));
        assert!(told.contains("a program that has a password"), "{told}");

        let page = json!({"path": "/level", "content": "20"});
        let args = json!({"path": path, "password": "a good password", "pages": [page]});
        let told = well("network", &args);
        assert!(told.contains("a good password"), "{told}");
        let told = run(json!([
            {"ms": 5_000},
            {"publish": "home/level", "content": "200"},
            {"open": "/on"},
            {"ms": 300},
            {"open": "/dim", "content": "level=7"},
            {"ms": 300}
        ]));
        for what in [
            "the board joined \"home\", and is at 192.168.1.100",
            "the board asked GET http://api.example.com/level, and got 200",
            "MQTT: the bench published \"200\" on home/level",
            "MQTT: board published \"on\" on home/light",
            "opened GET http://192.168.1.100/on: 303, sent on to /",
            "The light is <b>on</b>",
            "opened POST http://192.168.1.100/dim: 200",
            "level 200",
            "level 7",
        ] {
            assert!(told.contains(what), "no {what:?} in {told}");
        }

        // The page is there no more.
        let told = well("network", &json!({"path": path, "remove": ["/level"]}));
        assert!(!told.contains("/level"), "{told}");
        let told = run(json!([{"ms": 5_000}]));
        assert!(
            told.contains("and got 404. No page is at that path"),
            "{told}"
        );
    }

    #[test]
    fn what_no_network_does_is_said_and_nothing_is_written() {
        let path = on_file("network-wrong");
        let before = std::fs::read_to_string(&path).unwrap();
        for (args, why) in [
            (json!({"password": "short"}), "8 to 63"),
            (json!({"remove": ["/no"]}), "there is no page"),
            (json!({"pages": [{"path": "/a"}]}), "content"),
            (
                json!({"pages": [{"path": "a", "content": ""}]}),
                "begins with /",
            ),
        ] {
            let mut args = args;
            args["path"] = json!(path);
            let (told, wrong) = call("network", &args);
            assert!(wrong && told.contains(why), "{args}: {told}");
        }
        for (step, why) in [
            (json!({"open": "led"}), "begins with /"),
            (json!({"open": "/", "ms": 5}), "one thing"),
            (json!({"publish": "a/#"}), "no + or #"),
            (json!({"publish": "a", "says": "x"}), "has `says`"),
            (json!({"wifi": "off"}), "`wifi` is true"),
        ] {
            let args = json!({"path": path, "steps": [step, {"ms": 1}]});
            let (told, wrong) = call("run", &args);
            assert!(wrong && told.contains(why), "{step}: {told}");
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);

        // An Uno has no radio.
        let uno = Path::new(&path).with_file_name("uno.json");
        let project = Project::empty("Test", "uno.hex");
        std::fs::write(&uno, project.write().unwrap()).unwrap();
        let (told, wrong) = call("network", &json!({"path": uno, "name": "home"}));
        assert!(wrong && told.contains("has no radio"), "{told}");
    }
}
