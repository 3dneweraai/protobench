use protobench_contracts::{Span, Time};
use protobench_project::{Kind, Project, Terminal, build};
use std::hash::{DefaultHasher, Hash, Hasher};

fn hash(bytes: &[u8]) -> u64 { let mut h = DefaultHasher::new(); bytes.hash(&mut h); h.finish() }
fn read(path: &str) -> String { std::fs::read_to_string(format!("{}/../../examples/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap() }

fn line(out: &mut String, name: &str, built: &protobench_project::Built, parts: usize) {
    let mut state = Vec::new();
    built.bench.snapshot(&mut state).unwrap();
    let mut told = String::new();
    for part in 0..parts {
        let bits: Vec<u64> = built.currents(part).iter().map(|i| i.to_bits()).collect();
        let moves = built.moves(part);
        told += &format!("{bits:?} {} {} {:?} {} {} {};", built.current(part).to_bits(), built.worst(part).to_bits(), built.branch_charges(part), moves.angle.to_bits(), moves.speed().to_bits(), moves.is_pulled);
    }
    *out += &format!("{name} {} {:x} {:x}\n", state.len(), hash(&state), hash(told.as_bytes()));
}

#[test]
fn dump() {
    let mut out = String::new();
    let from = std::time::Instant::now();
    for name in ["blink","chaser","crossing","dimmer","fan","filter","loose","melody","nightlight","parking","plotter","rainbow","safe","stored","talk","thermometer","volume","weather"] {
        let Ok(text) = std::panic::catch_unwind(|| read(&format!("{name}/{name}.json"))) else { continue };
        let project = Project::read(&text).unwrap();
        let hex = std::panic::catch_unwind(|| read(&format!("{name}/{name}.hex"))).unwrap_or_else(|_| read("blink/blink.hex"));
        let mut built = build(&project, &protobench_engine_avr::parse_hex(&hex).unwrap()).unwrap();
        for n in 1..=6 {
            built.run_until(Time::ZERO + Span::from_ms(n * 60)).unwrap();
            line(&mut out, &format!("{name} {n}"), &built, project.parts.len());
        }
    }
    println!("SPENT examples {:?}", from.elapsed());
    let from = std::time::Instant::now();
    let blink = protobench_engine_avr::parse_hex(&read("blink/blink.hex")).unwrap();
    let weather = protobench_engine_avr::parse_hex(&read("weather/weather.hex")).unwrap();
    let all = r#"[["resistor",{"ohms":470.0},{"ohms":1000.0}],["led",{"color":"red"},{}],["led",{"color":"yellow"},{}],["led",{"color":"green"},{}],["led",{"color":"blue"},{}],["led",{"color":"white"},{}],["button",{},{}],["diode",{},{}],["switch",{"closed":false},{"closed":true}],["switch",{"closed":true},{"closed":false}],["light_sensor",{"light":0.3},{"light":0.91}],["buzzer",{},{}],["potentiometer",{"ohms":10000.0,"turn":0.37},{"ohms":10000.0,"turn":0.0}],["capacitor",{"farads":1e-7},{"farads":1e-7}],["electrolytic",{"farads":1e-5},{"farads":1e-5}],["transistor",{},{}],["temperature_sensor",{"celsius":21.7},{"celsius":-20.3}],["distance_sensor",{"cm":33.0},{"cm":120.0}],["motion_sensor",{"moving":false},{"moving":true}],["rgb_led",{},{}],["seven_segment",{},{}],["servo",{},{}],["motor",{},{}],["relay",{},{}],["lcd",{},{}],["shift_register",{},{}],["oled",{},{}],["dht11",{"celsius":24.0,"humidity":40.0},{"celsius":30.0,"humidity":60.0}],["dht22",{"celsius":24.0,"humidity":40.0},{"celsius":30.0,"humidity":60.0}],["encoder",{"position":0},{"position":7}],["keypad",{},{}],["ws2812",{},{}],["passive_buzzer",{},{}]]"#;
    let all: Vec<(String, serde_json::Map<String, serde_json::Value>, serde_json::Map<String, serde_json::Value>)> = serde_json::from_str(all).unwrap();
    let to = [Some("5V"), Some("GND"), Some("D13"), Some("D3"), None, Some("A4"), Some("A5"), Some("GND"), Some("5V")];
    let mut dice: u64 = 7;
    for (id, one, other) in all {
        let kind = |of: &serde_json::Map<String, serde_json::Value>| -> Kind { let mut of = of.clone(); of.insert("kind".into(), id.clone().into()); serde_json::from_value(of.into()).unwrap() };
        let (one, other) = (kind(&one), if other.is_empty() { kind(&one) } else { kind(&other) });
        for n in 0..14 {
            let legs = one.legs().len();
            let mut project = Project::empty("one", "one.hex");
            let own = project.loose(legs);
            for leg in 0..legs {
                dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                let name = if n == 0 { ["5V", "GND"].get(leg).copied() } else if n == 1 { ["GND", "5V"].get(leg).copied() } else if n == 2 { match one.legs()[leg] { "VCC" => Some("5V"), "GND" => Some("GND"), "SDA" => Some("A4"), "SCL" => Some("A5"), _ => Some("D3") } } else { to[(dice >> 33) as usize % 9] };
                if let Some(at) = name { project.add_wire(Terminal::parse(at).unwrap(), own[leg]); }
            }
            project.add_part(one, own);
            let mut built = match build(&project, if n % 2 == 0 { &weather } else { &blink }) { Ok(built) => built, Err(wrong) => { out += &format!("{one:?} {n} {wrong}\n"); continue } };
            let ran = built.run_until(Time::ZERO + Span::from_ms(9));
            line(&mut out, &format!("{one:?} {n} a {ran:?}"), &built, 1);
            let did = format!("{:?} {:?} {:?}", built.set(0, other).is_ok(), if matches!(id.as_str(), "button" | "encoder") { built.press(0, true).is_ok() } else { true }, if id == "keypad" { built.press_key(0, 5, true).is_ok() } else { true });
            let ran = built.run_until(Time::ZERO + Span::from_ms(60));
            line(&mut out, &format!("{one:?} {n} b {did} {ran:?} {}", built.is_held(0)), &built, 1);
        }
    }
    println!("SPENT kinds {:?}", from.elapsed());
    std::fs::write(std::env::var("DUMP").unwrap() + "/run", out).unwrap();
}
