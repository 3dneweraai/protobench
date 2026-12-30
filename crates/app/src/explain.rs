//! What each thing on the desk is, what it does, and what goes on in it now.

use protobench_project::{Along, Asked, Keys, Kind, Knob, Panel, Screen, Terminal};
use protobench_view::Thing;

use crate::{
    select::row_name,
    sim::{STILL, Sim},
    text::{describe, quantity, short, tr},
};

/// The current from which a buzzer is heard, in amperes.
pub(crate) const LOUD: f64 = 0.008;
/// How many letters of the name of a part are said along with something else.
const LETTERS: usize = 18;

/// A thing, explained.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Explanation {
    pub(crate) name: String,
    /// What it is and what it does, for someone who has never seen one.
    pub(crate) about: String,
    /// What is measured there now, a name and a value each.
    pub(crate) now: Vec<(&'static str, String)>,
    /// The way current takes through it, from pin to pin.
    pub(crate) way: Option<Vec<String>>,
    /// It is only drawn: what happens in it is not simulated.
    pub(crate) drawn_only: bool,
}

/// Where a circuit is entered from something on the desk. `None` when it is not
/// on any.
pub(crate) fn entry(thing: Thing, sim: &Sim) -> Option<(Along, Option<Terminal>)> {
    match thing {
        Thing::Part(n) => Some((Along::Part(n), None)),
        Thing::Wire(n) => {
            let wire = sim.opened.project.wires.get(n)?;
            Some((Along::Wire(n), Some(wire.from)))
        }
        Thing::Leg { part, leg } => {
            let at = *sim.opened.project.parts.get(part)?.legs.get(leg)?;
            Some((Along::Strip, Some(at)))
        }
        Thing::Pin(at) | Thing::Hole(at) => {
            sim.built.net(at)?;
            Some((Along::Strip, Some(at)))
        }
        _ => None,
    }
}

fn way(thing: Thing, sim: &Sim) -> Option<Vec<String>> {
    let (at, terminal) = entry(thing, sim)?;
    let route = sim.paths.route(&sim.paths.circuit(at, terminal))?;
    let mut steps = vec![pin_name(route.from)];
    let parts = &sim.opened.project.parts;
    steps.extend(route.parts.iter().map(|n| parts[*n].id.clone()));
    steps.push(pin_name(route.to));
    Some(steps)
}

pub(crate) fn pin_name(pin: Terminal) -> String {
    match pin {
        Terminal::Ground | Terminal::GroundAlso(_) => "GND".to_owned(),
        Terminal::Five => "5V".to_owned(),
        other => other.to_string(),
    }
}

/// What a wire is for, in as few words as fit on it: the pin, and what is at
/// the other end.
pub(crate) fn tag(wire: usize, sim: &Sim) -> Option<String> {
    let from = sim.opened.project.wires.get(wire)?.from;
    let parts = &sim.opened.project.parts;
    let pin = sim.paths.pin(from);
    if let Some(pin @ (Terminal::Ground | Terminal::Five)) = pin {
        return Some(pin_name(pin));
    }
    // A resistor is on the way to something more interesting.
    let is_resistor = |n: &usize| matches!(parts[*n].kind, Kind::Resistor { .. });
    let near = sim.paths.parts_at(from);
    let main = near.iter().copied().find(|n| !is_resistor(n));
    let main = main.or_else(|| {
        let legs = near.iter().flat_map(|n| parts[*n].legs.iter().copied());
        let power = |leg| {
            sim.paths
                .pin(leg)
                .is_some_and(|p| matches!(p, Terminal::Ground | Terminal::Five))
        };
        let mut beyond = legs
            .filter(|leg| !power(*leg))
            .flat_map(|leg| sim.paths.parts_at(leg));
        beyond.find(|n| !is_resistor(n))
    });
    let near = main.or(near.first().copied());
    let name = near.map(|n| match parts[n].kind {
        Kind::Resistor { .. } => parts[n].id.clone(),
        Kind::Led { .. } => describe(parts[n].kind),
        Kind::Button => tr("button", "botão").to_owned(),
        Kind::Switch { .. } => tr("switch", "chave").to_owned(),
        Kind::LightSensor { .. } => tr("light", "luz").to_owned(),
        Kind::Buzzer | Kind::PassiveBuzzer => "buzzer".to_owned(),
        Kind::Diode => tr("diode", "diodo").to_owned(),
        Kind::Potentiometer { .. } => tr("knob", "potenciômetro").to_owned(),
        Kind::Capacitor { .. } | Kind::Electrolytic { .. } => "capacitor".to_owned(),
        Kind::Transistor => "transistor".to_owned(),
        Kind::TemperatureSensor { .. } => tr("temperature", "temperatura").to_owned(),
        Kind::DistanceSensor { .. } => tr("distance", "distância").to_owned(),
        Kind::MotionSensor { .. } => tr("motion", "movimento").to_owned(),
        Kind::RgbLed => "RGB".to_owned(),
        Kind::SevenSegment => "display".to_owned(),
        Kind::Servo => "servo".to_owned(),
        Kind::Motor => "motor".to_owned(),
        Kind::Relay => tr("relay", "relé").to_owned(),
        Kind::Lcd => "LCD".to_owned(),
        Kind::Oled => "OLED".to_owned(),
        Kind::Dht11 { .. } => "DHT11".to_owned(),
        Kind::Dht22 { .. } => "DHT22".to_owned(),
        Kind::ShiftRegister | Kind::Encoder { .. } | Kind::Keypad | Kind::Ws2812 => {
            // Which of its legs says more than its name.
            let net = sim.built.net(from);
            let legs = parts[n].legs.iter();
            let leg = legs
                .zip(parts[n].kind.legs())
                .find(|leg| sim.built.net(*leg.0) == net);
            let whole = match parts[n].kind {
                Kind::ShiftRegister => "74HC595",
                Kind::Keypad => tr("keypad", "teclado"),
                Kind::Ws2812 => tr("strip", "fita"),
                _ => "encoder",
            };
            leg.map_or(whole, |leg| leg.1).to_owned()
        }
    });
    // The name a person gave it says more than what it is.
    let own = near.and_then(|n| Some((parts[n].name.as_deref()?, parts[n].kind)));
    let name = match own {
        Some((own, Kind::ShiftRegister | Kind::Encoder { .. } | Kind::Keypad | Kind::Ws2812)) => {
            name.map(|leg| format!("{} {leg}", short(own, LETTERS)))
        }
        Some((own, _)) => Some(short(own, LETTERS)),
        None => name,
    };
    let words: Vec<String> = pin.map(pin_name).into_iter().chain(name).collect();
    (!words.is_empty()).then(|| words.join(" – "))
}

/// What a sensor feels, to be read over it on the bench.
pub(crate) fn reading(kind: Kind) -> Option<String> {
    Some(match kind {
        Kind::LightSensor { light } => format!("{:.0}%", light * 100.0),
        Kind::TemperatureSensor { celsius } => format!("{celsius:.0} °C"),
        Kind::DistanceSensor { cm } => format!("{cm:.0} cm"),
        Kind::Dht11 { celsius, humidity } => format!("{celsius:.0} °C · {humidity:.0}%"),
        Kind::Dht22 { celsius, humidity } => format!("{celsius:.1} °C · {humidity:.1}%"),
        Kind::MotionSensor { moving: true } => tr("someone there", "tem gente").to_owned(),
        Kind::Potentiometer { turn, .. } => format!("{:.0}%", turn * 100.0),
        Kind::Encoder { position } => format!("{position:+}"),
        _ => return None,
    })
}

/// Where a wire ends, in words: a hole, a pin, or a leg of a part.
fn end_name(end: Terminal, sim: &Sim) -> String {
    let parts = &sim.opened.project.parts;
    let leg = parts.iter().find_map(|part| {
        let leg = part.legs.iter().position(|leg| *leg == end)?;
        part.is_loose().then_some((part, leg))
    });
    let Some((part, leg)) = leg else {
        return end.to_string();
    };
    let called = short(part.called(), LETTERS);
    match part.kind.legs()[leg] {
        "" => format!("{called} {} {}", tr("leg", "perna"), leg + 1),
        "-" => format!("{called} −"),
        name => format!("{called} {name}"),
    }
}

/// Only its name, for the pointer passing over it.
pub(crate) fn name(thing: Thing, sim: &Sim) -> String {
    let project = &sim.opened.project;
    match thing {
        Thing::Part(n) => project.parts.get(n).map_or_else(String::new, |part| {
            format!("{} · {}", row_name(part), describe(part.kind))
        }),
        Thing::Wire(n) => project.wires.get(n).map_or_else(String::new, |wire| {
            format!(
                "{} {} – {}",
                tr("Wire", "Fio"),
                end_name(wire.from, sim),
                end_name(wire.to, sim)
            )
        }),
        Thing::Leg { part, leg } => {
            let end = project.parts.get(part).and_then(|part| part.legs.get(leg));
            end.map_or_else(String::new, |end| end_name(*end, sim))
        }
        Thing::Pin(Terminal::Ground | Terminal::GroundAlso(_)) => "GND".to_owned(),
        Thing::Pin(Terminal::Five) => "5V".to_owned(),
        Thing::Pin(pin) => format!("{} {pin}", tr("Pin", "Pino")),
        Thing::OtherPin(name) => name.to_owned(),
        Thing::Hole(hole) => format!("{} {hole}", tr("Hole", "Furo")),
        _ => fixed(thing).0.to_owned(),
    }
}

pub(crate) fn explain(thing: Thing, sim: &Sim) -> Explanation {
    let project = &sim.opened.project;
    let (about, now) = match thing {
        Thing::Part(n) => match project.parts.get(n) {
            Some(part) => (
                about_part(part.kind).to_owned(),
                part_now(n, part.kind, sim),
            ),
            None => Default::default(),
        },
        Thing::Wire(n) => {
            let about = tr(
                "Joins two points as if they were one. The color is for people to follow: black is \
                 ground, red is 5 V, and each signal has its own.",
                "Liga dois pontos como se fossem um só. A cor é pra gente se achar: preto é GND, \
                 vermelho é 5 V e cada sinal tem a sua.",
            );
            let end = project.wires.get(n).map(|wire| wire.from);
            let mut now = end.map(|end| net_now(end, sim)).unwrap_or_default();
            let current = quantity(sim.wire_current(n).abs(), "A");
            now.insert(0, (tr("Current", "Corrente"), current));
            (about.to_owned(), now)
        }
        Thing::Leg { part, leg } => {
            let about = tr(
                "The end of a leg, loose on the desk. Drag from it to join it with a wire to a \
                 pin or to another leg. It takes as many wires as you like.",
                "A ponta de uma perna, solta na mesa. Puxe daqui pra ligar um fio até um pino ou \
                 outra perna. Cabem quantos fios quiser.",
            );
            let end = project.parts.get(part).and_then(|part| part.legs.get(leg));
            let now = end.map(|end| net_now(*end, sim)).unwrap_or_default();
            (about.to_owned(), now)
        }
        Thing::Pin(pin) => (about_pin(pin), net_now(pin, sim)),
        Thing::OtherPin(name) => (about_other_pin(name).to_owned(), Vec::new()),
        Thing::Hole(hole) => (about_hole(hole), net_now(hole, sim)),
        Thing::BoardLed | Thing::Tiny(0) => {
            let part = sim.built.board_led;
            let bench = &sim.built.bench;
            let current = bench.part_current(part).map_or(0.0, |i| i.0);
            let now = vec![(tr("Current", "Corrente"), quantity(current, "A"))];
            (fixed(thing).1.to_owned(), now)
        }
        Thing::Chip => {
            let now = vec![(
                tr("Running for", "Rodando há"),
                format!("{:.2} s", sim.seconds()),
            )];
            (fixed(thing).1.to_owned(), now)
        }
        _ => (fixed(thing).1.to_owned(), Vec::new()),
    };
    Explanation {
        name: name(thing, sim),
        about,
        now,
        way: way(thing, sim),
        drawn_only: matches!(
            thing,
            Thing::OtherPin(_)
                | Thing::Usb
                | Thing::PowerJack
                | Thing::Crystal
                | Thing::Capacitor { .. }
                | Thing::Regulator
                | Thing::UsbChip
                | Thing::Tiny(1..)
                | Thing::Screw(_)
                | Thing::Programming
                | Thing::Reset
                | Thing::PowerLed
                | Thing::SerialLed { .. }
                | Thing::Fuse
                | Thing::Diode
                | Thing::PowerSwitch
        ),
    }
}

/// The start of what is told of a part, for before it is on the bench: its
/// first sentence, and the ones after it while that is little.
pub(crate) fn briefly(kind: Kind) -> &'static str {
    const ENOUGH: usize = 60;
    let about = about_part(kind);
    let ends = about.match_indices(". ").map(|(at, _)| at + 1);
    let end = ends.into_iter().find(|end| *end >= ENOUGH);
    &about[..end.unwrap_or(about.len())]
}

fn about_part(kind: Kind) -> &'static str {
    match kind {
        Kind::Resistor { .. } => tr(
            "Holds the current back, and turns what it takes into heat. The higher its value, the \
             less current goes through. Before an LED, it keeps the LED from burning. It works \
             the same both ways around.",
            "Segura a corrente, e o que ele segura vira calor. Quanto maior o valor, menos \
             corrente passa. Antes de um LED, é ele que impede o LED de queimar. Funciona igual \
             dos dois lados.",
        ),
        Kind::Led { .. } => tr(
            "Shines when current goes through, and lets it through one way only: in by the longer \
             leg, out by the shorter one. Once lit, it barely limits the current by itself, so it \
             always goes with a resistor.",
            "Acende quando passa corrente, e só deixa passar num sentido: entra pela perna mais \
             comprida e sai pela mais curta. Aceso, ele quase não limita a corrente sozinho, por \
             isso sempre vai com um resistor.",
        ),
        Kind::Button => tr(
            "Joins its two sides while it is held, and parts them when let go. Hold it here to \
             press it.",
            "Liga os dois lados enquanto está apertado, e separa quando solta. Segure aqui na \
             tela pra apertar.",
        ),
        Kind::Diode => tr(
            "Lets current through one way only: in by the plain side, out by the side with the \
             band. It takes about 0.7 V for itself.",
            "Só deixa a corrente passar num sentido: entra pelo lado liso e sai pelo lado da \
             faixa. Ele fica com uns 0,7 V pra ele.",
        ),
        Kind::Switch { .. } => tr(
            "Joins its two sides or parts them, and stays as you leave it. Click it to flip it.",
            "Liga ou separa os dois lados, e fica do jeito que você deixar. Clique nela pra virar.",
        ),
        Kind::LightSensor { .. } => tr(
            "Resists a lot in the dark, 100 kΩ, and little in strong light, 1 kΩ. Move the light \
             above and watch the current.",
            "Resiste muito no escuro, 100 kΩ, e pouco com luz forte, 1 kΩ. Mude a luz aqui em cima \
             e veja a corrente.",
        ),
        Kind::Buzzer => tr(
            "Beeps while it has power: you hear it, and see the sound go out of it. The \
             loudspeaker at the top turns the sound off. The plus goes to the positive side.",
            "Apita enquanto tem energia: dá pra ouvir, e pra ver o som saindo dele. O \
             alto-falante lá em cima desliga o som. O + vai no lado positivo.",
        ),
        Kind::PassiveBuzzer => tr(
            "A coil and a plate, with nothing to make it beep by itself: the plate goes one way \
             when the voltage goes up and back when it comes down, and how often that happens \
             is the note. 440 times a second is the A that orchestras tune to; twice that is \
             the same note an octave up. A steady voltage only heats it. Its coil is 16 Ω, too \
             little for a pin by itself: a resistor of 100 Ω in line keeps the pin safe, and \
             makes it quieter.",
            "Uma bobina e uma plaquinha, sem nada que faça apitar sozinho: a plaquinha vai pra \
             um lado quando a tensão sobe e volta quando desce, e quantas vezes isso acontece \
             por segundo é a nota. 440 vezes por segundo é o lá que as orquestras usam pra \
             afinar; o dobro é a mesma nota uma oitava acima. Tensão parada só esquenta. A \
             bobina tem 16 Ω, pouco demais pra um pino sozinho: um resistor de 100 Ω em série \
             protege o pino, e deixa o som mais baixo.",
        ),
        Kind::Potentiometer { .. } => tr(
            "A resistor with a third leg that slides along it. With its ends on 5 V and GND, the \
             middle gives any voltage in between: an analog pin reads how far it is turned.",
            "Um resistor com uma terceira perna que desliza nele. Com as pontas no 5 V e no GND, a \
             do meio dá qualquer tensão entre os dois: um pino analógico lê o quanto girou.",
        ),
        Kind::Capacitor { .. } => tr(
            "Stores a little energy and gives it back in an instant. Beside a chip, between 5 V \
             and GND, it takes fast noise out of the supply. It has no right way around.",
            "Guarda um pouquinho de energia e devolve na hora. Perto de um chip, entre o 5 V e o \
             GND, tira o ruído rápido da energia. Não tem lado certo.",
        ),
        Kind::Electrolytic { .. } => tr(
            "Stores more energy than a ceramic one: it holds the supply when a motor starts, or \
             makes a light fade. The stripe is the negative: the wrong way around it bursts.",
            "Guarda mais energia que o cerâmico: segura a tensão quando um motor liga, ou faz uma \
             luz apagar devagar. A faixa é o negativo: ao contrário, ele estoura.",
        ),
        Kind::Transistor => tr(
            "A tap for current. A little into the base (B) lets a lot through from the collector \
             (C) to the emitter (E): a pin that gives 40 mA can run a motor. A resistor goes on \
             the base.",
            "Uma torneira de corrente. Um pouquinho na base (B) libera muito do coletor (C) pro \
             emissor (E): um pino que dá 40 mA consegue tocar um motor. Vai um resistor na base.",
        ),
        Kind::TemperatureSensor { .. } => tr(
            "Its resistance falls as it gets warmer: 10 kΩ at 25 °C. With a resistor of 10 kΩ it \
             makes a voltage an analog pin reads. Change the temperature above.",
            "A resistência cai conforme esquenta: 10 kΩ a 25 °C. Com um resistor de 10 kΩ, vira \
             uma tensão que um pino analógico lê. Mude a temperatura ali em cima.",
        ),
        Kind::DistanceSensor { .. } => tr(
            "Shouts too high for us to hear and times the echo. The program gives TRIG a pulse of \
             10 µs, and ECHO stays high 58 µs for each centimeter.",
            "Grita num som que a gente não ouve e cronometra o eco. O programa dá um pulso de \
             10 µs no TRIG, e o ECHO fica ligado 58 µs pra cada centímetro.",
        ),
        Kind::Keypad => tr(
            "Sixteen keys on eight wires. There is no chip in it: a wire for each row, R1 to \
             R4 from the top, one for each column, C1 to C4 from the left, and a key held down \
             joins its row to its column. A program pulls one row low at a time, with the \
             others let go, and looks at the columns, each held up by its pin's own pull-up: \
             the one that comes down says which key. Three keys held at the corners of a \
             rectangle read as four: the fourth row reaches its column through the other \
             three. Hold a key down on the bench to press it.",
            "Dezesseis teclas em oito fios. Não tem chip dentro: um fio pra cada linha, R1 a R4 \
             de cima pra baixo, um pra cada coluna, C1 a C4 da esquerda pra direita, e uma \
             tecla apertada liga a linha dela à coluna dela. O programa puxa uma linha por vez \
             pra zero, soltando as outras, e olha as colunas, cada uma segura em cima pelo \
             pull-up do próprio pino: a que desce diz qual é a tecla. Três teclas apertadas nos \
             cantos de um retângulo aparecem como quatro: a linha da quarta chega à coluna dela \
             pelas outras três. Segure uma tecla na bancada pra apertar.",
        ),
        Kind::Encoder { .. } => tr(
            "A knob with no end: it turns forever, and clicks into place 20 times a turn. It \
             does not say where it is, only that it moved, and which way. Inside, two contacts \
             close to GND one after the other: on CLK first when it goes clockwise, on DT first \
             the other way. So a program waits for CLK to fall and looks at DT: still up, it \
             went clockwise. The module pulls both up to + with 10 kΩ. Pressing the knob joins \
             SW to GND: read it with the pin's own pull-up. Turn it a click at a time above, and \
             hold it on the bench to press it.",
            "Um botão sem fim: gira pra sempre, e dá 20 cliques por volta. Ele não diz onde \
             está, só que se mexeu, e pra que lado. Dentro, dois contatos fecham pro GND um \
             depois do outro: primeiro o CLK quando gira no sentido do relógio, primeiro o DT no \
             outro sentido. Então o programa espera o CLK cair e olha o DT: se ainda está em \
             cima, girou no sentido do relógio. O módulo puxa os dois pro + com 10 kΩ. Apertar o \
             botão liga o SW ao GND: leia com o pull-up do próprio pino. Gire um clique de cada \
             vez ali em cima, e segure nele na bancada pra apertar.",
        ),
        Kind::Dht11 { .. } => tr(
            "Measures how warm and how damp the air is, and tells it on one wire. The program \
             holds DATA low for 18 ms and lets it go; the sensor answers with 40 bits, a long \
             pulse for a 1 and a short one for a 0: the humidity, the temperature, and their \
             sum, to check. DATA needs a resistor of 10 kΩ to 5 V. It wants a second after power \
             comes, and a second between questions. It tells whole numbers, from 0 to 50 °C and \
             from 20 to 90%. Change the air above.",
            "Mede a temperatura e a umidade do ar, e conta tudo por um fio só. O programa segura \
             o DATA em zero por 18 ms e solta; o sensor responde com 40 bits, pulso longo pra 1 e \
             curto pra 0: a umidade, a temperatura e a soma das duas, pra conferir. O DATA \
             precisa de um resistor de 10 kΩ pro 5 V. Ele quer um segundo depois de ligar, e um \
             segundo entre uma pergunta e outra. Informa números inteiros, de 0 a 50 °C e de 20 \
             a 90%. Mude o ar ali em cima.",
        ),
        Kind::Dht22 { .. } => tr(
            "The finer brother of the DHT11: tenths of a degree from -40 to 80 °C, and of a \
             percent from 0 to 100%. It talks on one wire the same way, but the program holds \
             DATA low for 1 ms only, and the answer is other numbers: two bytes for the \
             humidity times ten, two for the temperature times ten, and their sum. DATA needs a \
             resistor of 10 kΩ to 5 V. It measures every 2 s: asked sooner, it says the same \
             again. Change the air above.",
            "O irmão mais fino do DHT11: décimos de grau de -40 a 80 °C, e de por cento de 0 a \
             100%. Conversa por um fio do mesmo jeito, mas o programa segura o DATA em zero só \
             por 1 ms, e a resposta são outros números: dois bytes pra umidade vezes dez, dois \
             pra temperatura vezes dez, e a soma. O DATA precisa de um resistor de 10 kΩ pro \
             5 V. Ele mede a cada 2 s: perguntado antes disso, repete o que já disse. Mude o ar \
             ali em cima.",
        ),
        Kind::MotionSensor { .. } => tr(
            "Sees the heat of whoever passes. Its output goes up as something moves, and stays \
             so for a couple of seconds.",
            "Enxerga o calor de quem passa. A saída liga quando algo se mexe e fica assim por uns \
             dois segundos.",
        ),
        Kind::RgbLed => tr(
            "Three LEDs in one: red, green and blue. Mixing how strong each is makes any color. \
             The second leg is the negative of all; each of the others needs its resistor.",
            "Três LEDs num só: vermelho, verde e azul. Misturando a força de cada um sai qualquer \
             cor. A segunda perna é o negativo de todos; cada uma das outras precisa do seu \
             resistor.",
        ),
        Kind::SevenSegment => tr(
            "Seven LEDs in the shape of a digit, and one for the point. Each segment has a leg, \
             and the two in the middle are the negative of all.",
            "Sete LEDs no formato de um número, e mais um pro ponto. Cada segmento tem uma perna, \
             e as duas do meio são o negativo de todos.",
        ),
        Kind::Servo => tr(
            "A motor that goes to an angle and stays. It listens for a pulse every 20 ms: 0.5 ms \
             long means 0°, and 2.5 ms means 180°.",
            "Um motor que vai até um ângulo e fica lá. Ele espera um pulso a cada 20 ms: de \
             0,5 ms é 0°, e de 2,5 ms é 180°.",
        ),
        Kind::Motor => tr(
            "Turns while it has power, and backwards with its wires swapped. It takes much more \
             than a pin can give, most of all to start: use a transistor, and a diode across it.",
            "Gira enquanto tem energia, e ao contrário se trocar os fios. Puxa muito mais do que \
             um pino aguenta, mais ainda pra arrancar: use um transistor, e um diodo junto dele.",
        ),
        Kind::Relay => tr(
            "A switch moved by a magnet. With 5 V between S1 and S2 it clicks: COM leaves NC and \
             joins NO. It turns on things of another circuit, even of the wall socket. Its coil \
             takes 70 mA, so it needs a transistor.",
            "Uma chave movida por um ímã. Com 5 V entre S1 e S2 ele faz clique: o COM larga o NC e \
             encosta no NO. Liga coisas de outro circuito, até da tomada. A bobina puxa 70 mA, \
             então precisa de um transistor.",
        ),
        Kind::Lcd => tr(
            "Two lines of 16 characters, each made of 5 × 8 dots. The small board on its back \
             hears I²C at address 0x27, so two wires are enough: SDA on A4 and SCL on A5. It \
             brings its own resistors that pull the two wires up to 5 V. The program first sets \
             it up, which takes a few waits, and then writes.",
            "Duas linhas de 16 caracteres, cada um feito de 5 × 8 pontos. A plaquinha atrás dele \
             escuta I²C no endereço 0x27, então bastam dois fios: SDA no A4 e SCL no A5. Ele já \
             traz os resistores que puxam os dois fios pro 5 V. O programa primeiro configura o \
             display, com algumas esperas, e depois escreve.",
        ),
        Kind::Ws2812 => tr(
            "Eight lights that can each be any color, the ones sold as NeoPixel. Each has a \
             red, a green and a blue LED and a chip of its own, a WS2812B, and one wire tells \
             all of them. A bit is the wire high and then low, 1.25 millionths of a second in \
             all: high for 0.4 it is a 0, high for 0.8 it is a 1. Each light keeps the first 24 \
             bits that come, 8 for green, 8 for red and 8 for blue, and passes the rest on to \
             the next. The wire low for 50 millionths of a second shows what was sent. That is \
             too fast for a program that takes its time: the bits go out with every tick of the \
             clock counted. A light takes 1 mA dark and up to 60 mA white.",
            "Oito luzes que podem ter cada uma a cor que quiser, as que vendem como NeoPixel. \
             Cada uma tem um LED vermelho, um verde e um azul e um chip próprio, um WS2812B, e \
             um fio só fala com todas. Um bit é o fio em cima e depois embaixo, 1,25 \
             milionésimo de segundo ao todo: 0,4 em cima é 0, 0,8 em cima é 1. Cada luz guarda \
             os primeiros 24 bits que chegam, 8 do verde, 8 do vermelho e 8 do azul, e passa o \
             resto pra próxima. O fio embaixo por 50 milionésimos de segundo mostra o que foi \
             mandado. É rápido demais pra um programa sem pressa: os bits saem com cada batida \
             do relógio contada. Uma luz gasta 1 mA apagada e até 60 mA no branco.",
        ),
        Kind::Oled => tr(
            "128 by 64 dots that shine by themselves, with no light behind them: a dot that is \
             dark takes nothing. Its chip, an SSD1306, hears I²C at address 0x3C, so two wires \
             are enough: SDA on A4 and SCL on A5. The module brings the resistors that pull the \
             two wires up to 5 V. The program first wakes it with a list of commands, and then \
             sends the picture a byte at a time: a byte is eight dots, one above the other. It \
             keeps no letters: the program draws each one.",
            "128 por 64 pontos que brilham sozinhos, sem luz atrás: ponto apagado não gasta \
             nada. O chip dele, um SSD1306, escuta I²C no endereço 0x3C, então bastam dois fios: \
             SDA no A4 e SCL no A5. O módulo já traz os resistores que puxam os dois fios pro \
             5 V. O programa primeiro acorda o display com uma lista de comandos, e depois manda \
             o desenho um byte por vez: um byte são oito pontos, um em cima do outro. Ele não \
             guarda letras: é o programa que desenha cada uma.",
        ),
        Kind::ShiftRegister => tr(
            "Makes eight outputs out of three pins. Each time SHCP goes up, the bit on DS goes in \
             and the others move one along; when STCP goes up, the eight come out on Q0 to Q7, \
             all at once. The program can send them by SPI: DS on pin 11, SHCP on 13 and STCP on \
             any pin. MR goes to 5 V and OE to GND, or nothing shows. Q7S hands the bits on to a \
             second chip. An output gives up to 35 mA, and all of them together 70 mA: each LED \
             needs its resistor.",
            "Faz oito saídas com três pinos. A cada subida do SHCP, o bit que está no DS entra e \
             os outros andam uma casa; quando o STCP sobe, os oito aparecem de uma vez em Q0 a \
             Q7. O programa pode mandar os bits por SPI: DS no pino 11, SHCP no 13 e STCP em \
             qualquer pino. O MR vai no 5 V e o OE no GND, senão não aparece nada. O Q7S passa os \
             bits pra um segundo chip. Cada saída dá até 35 mA, e todas juntas 70 mA: cada LED \
             precisa do seu resistor.",
        ),
    }
}

/// A line of a display, as words: between marks, so that the room it leaves at
/// the start shows, and with a box for each character the program drew itself,
/// which no font here has.
pub(crate) fn written(line: &str) -> String {
    format!("“{}”", line.trim_end().replace('\u{fffd}', "▯"))
}

/// The current and the voltage of a part as a meter shows them: one with no
/// sides to it has no sign either, whichever way round it sits.
pub(crate) fn metered(kind: Kind, current: f64, volts: f64) -> (f64, f64) {
    let is_the_same_both_ways = matches!(
        kind,
        Kind::Resistor { .. }
            | Kind::Potentiometer { .. }
            | Kind::Button
            | Kind::Keypad
            | Kind::PassiveBuzzer
            | Kind::Switch { .. }
            | Kind::LightSensor { .. }
            | Kind::TemperatureSensor { .. }
    );
    if is_the_same_both_ways {
        (current.abs(), volts.abs())
    } else {
        (current, volts)
    }
}

fn part_now(n: usize, kind: Kind, sim: &Sim) -> Vec<(&'static str, String)> {
    // As a meter reads them: a pin that flickers shows its average.
    let current = sim.current(n);
    let volts = sim.voltage(n);
    let currents = sim.currents(n);
    let moves = sim.built.moves(n);
    let amps = |at: usize| quantity(currents.get(at).copied().unwrap_or(0.0), "A");
    let yes = |is, on, off| if is { on } else { off };
    let mut now = match kind {
        Kind::Led { .. } => vec![(
            tr("State", "Estado"),
            yes(current > 1e-4, tr("lit", "aceso"), tr("off", "apagado")).to_owned(),
        )],
        Kind::Button => vec![(
            tr("State", "Estado"),
            yes(
                sim.is_held(n),
                tr("pressed", "apertado"),
                tr("released", "solto"),
            )
            .to_owned(),
        )],
        Kind::Switch { closed } => vec![(
            tr("State", "Estado"),
            yes(closed, tr("on", "ligada"), tr("off", "desligada")).to_owned(),
        )],
        Kind::Buzzer => vec![(
            tr("State", "Estado"),
            yes(
                current > LOUD,
                tr("beeping", "apitando"),
                tr("quiet", "quieto"),
            )
            .to_owned(),
        )],
        Kind::PassiveBuzzer => vec![(
            tr("Note", "Nota"),
            match sim.voice(n) {
                Some(voice) => format!("{:.0} Hz", voice.hertz),
                None => tr("quiet", "quieto").to_owned(),
            },
        )],
        Kind::Relay => vec![(
            tr("State", "Estado"),
            yes(
                moves.is_pulled,
                tr("pulled: COM on NO", "acionado: COM no NO"),
                tr("at rest: COM on NC", "solto: COM no NC"),
            )
            .to_owned(),
        )],
        Kind::Servo => vec![(tr("Angle", "Ângulo"), format!("{:.0}°", moves.angle))],
        Kind::Lcd => {
            let screen = sim.built.screen(n);
            let [first, second] = screen.map(Screen::lines).unwrap_or_default();
            let is_lit = screen.is_some_and(Screen::is_lit);
            vec![
                (tr("First line", "Primeira linha"), written(&first)),
                (tr("Second line", "Segunda linha"), written(&second)),
                (
                    tr("Light", "Luz de fundo"),
                    yes(is_lit, tr("on", "acesa"), tr("off", "apagada")).to_owned(),
                ),
            ]
        }
        Kind::Keypad => {
            let keys = sim.built.keys(n).unwrap_or_default();
            let names = |keys: Keys| {
                let all: Vec<String> = keys.held().map(|k| Keys::NAMES[k].to_string()).collect();
                all.join(" ")
            };
            let held = names(keys);
            let mut now = vec![(
                tr("Keys held", "Teclas apertadas"),
                if held.is_empty() {
                    tr("none", "nenhuma").to_owned()
                } else {
                    held
                },
            )];
            if keys.read() != keys {
                now.push((tr("A program reads", "O programa lê"), names(keys.read())));
            }
            now
        }
        Kind::Encoder { position } => {
            let knob = sim.built.knob(n);
            let at = knob.map_or(i64::from(position), Knob::click);
            let is_turning = knob.is_some_and(Knob::is_turning);
            let [a, b] = knob.map_or([false; 2], Knob::contacts);
            let wire = |closed| yes(closed, tr("low", "em baixo"), tr("high", "em cima"));
            vec![
                (
                    tr("Click", "Clique"),
                    if is_turning {
                        format!("{at:+} → {position:+}")
                    } else {
                        format!("{at:+}")
                    },
                ),
                ("CLK", wire(a).to_owned()),
                ("DT", wire(b).to_owned()),
                (
                    tr("Button", "Botão"),
                    yes(
                        sim.is_held(n),
                        tr("pressed", "apertado"),
                        tr("released", "solto"),
                    )
                    .to_owned(),
                ),
            ]
        }
        Kind::Dht11 { .. } | Kind::Dht22 { .. } => {
            let (celsius, percent) = kind.tells().unwrap_or_default();
            let tells = if matches!(kind, Kind::Dht11 { .. }) {
                format!("{celsius:.0} °C, {percent:.0}%")
            } else {
                format!("{celsius:.1} °C, {percent:.1}%")
            };
            let asked = sim.built.asked(n);
            let answered = asked.map_or(0, Asked::answered);
            let refused = asked.map_or(0, |a| a.too_short() + a.too_soon());
            let mut now = vec![
                (tr("It tells", "Ele informa"), tells),
                (tr("Answers given", "Respostas dadas"), answered.to_string()),
            ];
            if refused > 0 {
                let why = tr("Asked wrong", "Perguntas erradas");
                now.push((why, refused.to_string()));
            }
            now
        }
        Kind::Ws2812 => {
            let Some(pixels) = sim.built.pixels(n) else {
                return Vec::new();
            };
            let colors = pixels.colors();
            let lit = colors.iter().filter(|color| **color != [0; 3]).count();
            let mut now = vec![
                (
                    tr("Lights on", "Luzes acesas"),
                    format!("{lit} {} {}", tr("of", "de"), colors.len()),
                ),
                (
                    tr("Told to show", "Mandaram mostrar"),
                    format!("{} ×", pixels.shows()),
                ),
            ];
            if let Some(high) = pixels.stray() {
                #[allow(clippy::cast_precision_loss)]
                let us = high.as_ps() as f64 / 1e6;
                let what = format!("{} ({us:.2} µs)", pixels.strays());
                now.push((tr("Pulses off time", "Pulsos fora do tempo"), what));
            }
            let names = [
                ["Light 1", "Luz 1"],
                ["Light 2", "Luz 2"],
                ["Light 3", "Luz 3"],
                ["Light 4", "Luz 4"],
                ["Light 5", "Luz 5"],
                ["Light 6", "Luz 6"],
                ["Light 7", "Luz 7"],
                ["Light 8", "Luz 8"],
            ];
            for ([english, portuguese], [red, green, blue]) in names.into_iter().zip(colors) {
                let color = format!("#{red:02x}{green:02x}{blue:02x}");
                now.push((tr(english, portuguese), color));
            }
            now
        }
        Kind::Oled => {
            let panel = sim.built.panel(n);
            let is_on = panel.is_some_and(Panel::is_on);
            let count = panel.map_or(0, Panel::count);
            let level = panel.map_or(0.0, Panel::brightness);
            vec![
                (
                    tr("Glass", "Tela"),
                    yes(is_on, tr("on", "ligada"), tr("off", "desligada")).to_owned(),
                ),
                (
                    tr("Dots lit", "Pontos acesos"),
                    format!("{count} {} 8192", tr("of", "de")),
                ),
                (tr("Brightness", "Brilho"), format!("{:.0}%", level * 100.0)),
            ]
        }
        Kind::Transistor => vec![
            (tr("Into the base", "Na base"), amps(1)),
            (tr("Collector", "Coletor"), amps(0)),
            (tr("From C to E", "De C a E"), quantity(volts, "V")),
        ],
        Kind::ShiftRegister => {
            let legs = &sim.opened.project.parts[n].legs;
            let is_high = |name: &str| {
                let leg = kind.legs().iter().position(|leg| *leg == name);
                let net = leg.and_then(|leg| sim.built.net(legs[leg]));
                let volts = net.and_then(|net| sim.built.bench.voltage(net));
                volts.is_some_and(|v| v.0 > halfway(sim, legs))
            };
            let bits = |from: u8, to: u8| -> String {
                let bit = |n: u8| if is_high(&format!("Q{n}")) { '1' } else { '0' };
                (from..=to).rev().map(bit).collect()
            };
            let outputs = if is_high("OE") {
                tr("let go by OE", "soltas pelo OE").to_owned()
            } else {
                format!("{} {}", bits(4, 7), bits(0, 3))
            };
            // What it takes for itself, and what it hands on to its outputs.
            return vec![
                (tr("Outputs Q7 to Q0", "Saídas Q7 a Q0"), outputs),
                (
                    tr("From the supply", "Da alimentação"),
                    quantity(current, "A"),
                ),
                (tr("Supply", "Alimentação"), quantity(volts, "V")),
            ];
        }
        Kind::RgbLed => vec![
            (tr("Red", "Vermelho"), amps(0)),
            (tr("Green", "Verde"), amps(1)),
            (tr("Blue", "Azul"), amps(2)),
        ],
        Kind::Resistor { .. }
        | Kind::Diode
        | Kind::LightSensor { .. }
        | Kind::Potentiometer { .. }
        | Kind::TemperatureSensor { .. }
        | Kind::DistanceSensor { .. }
        | Kind::MotionSensor { .. }
        | Kind::SevenSegment
        | Kind::Motor => Vec::new(),
        Kind::Capacitor { farads } | Kind::Electrolytic { farads } => {
            let taken = current * volts.signum();
            let state = if taken > STILL {
                tr("filling", "enchendo")
            } else if taken < -STILL {
                tr("giving back", "devolvendo")
            } else {
                tr("at rest", "parado")
            };
            vec![
                (tr("State", "Estado"), state.to_owned()),
                (
                    tr("Energy stored", "Energia guardada"),
                    quantity(farads * volts * volts / 2.0, "J"),
                ),
            ]
        }
    };
    if matches!(kind, Kind::Transistor | Kind::RgbLed) {
        return now;
    }
    let (current, volts) = metered(kind, current, volts);
    now.push((tr("Current", "Corrente"), quantity(current, "A")));
    now.push((tr("Across it", "Entre as pernas"), quantity(volts, "V")));
    now.push((tr("Power", "Potência"), quantity(volts * current, "W")));
    now
}

/// Halfway between the ground and the supply of a shift register: a pin of
/// it above that is high.
fn halfway(sim: &Sim, legs: &[Terminal]) -> f64 {
    let at = |leg: usize| {
        let net = legs.get(leg).and_then(|leg| sim.built.net(*leg));
        net.and_then(|net| sim.built.bench.voltage(net))
            .map_or(0.0, |v| v.0)
    };
    // GND is its pin 8, and VCC its pin 16.
    f64::midpoint(at(7), at(15))
}

/// The voltage at a terminal, and the parts it reaches.
fn net_now(terminal: Terminal, sim: &Sim) -> Vec<(&'static str, String)> {
    let net = sim.built.net(terminal);
    let volts = net.and_then(|net| sim.built.bench.voltage(net));
    let volts = match (net, volts) {
        (None, _) => tr("nothing plugged in", "nada ligado").to_owned(),
        (_, None) => tr("floating: nothing holds it", "solto: nada segura").to_owned(),
        (_, Some(volts)) => quantity(volts.0, "V"),
    };
    let mut now = vec![(tr("Voltage", "Tensão"), volts)];
    let Some(net) = net else {
        return now;
    };
    let reaches = |leg: &Terminal| sim.built.net(*leg) == Some(net);
    let project = &sim.opened.project;
    let parts = project.parts.iter().filter(|p| p.legs.iter().any(reaches));
    let mut names: Vec<String> = parts.map(|p| p.id.clone()).collect();
    let ends = project.wires.iter().flat_map(|w| [w.from, w.to]);
    let mut pins: Vec<Terminal> = ends
        .filter(|end| {
            !matches!(
                end,
                Terminal::Hole { .. } | Terminal::Rail { .. } | Terminal::Loose(_)
            )
        })
        .filter(|end| *end != terminal && reaches(end))
        .collect();
    pins.sort_unstable();
    pins.dedup();
    names.extend(pins.iter().map(ToString::to_string));
    if !names.is_empty() {
        now.push((tr("Reaches", "Chega em"), names.join(", ")));
    }
    now
}

fn about_pin(pin: Terminal) -> String {
    let general = tr(
        "A pin the program controls. As an output it gives 5 V or 0 V, up to about 20 mA. As an \
         input it tells whether what is on it is high or low.",
        "Um pino que o programa controla. Como saída, dá 5 V ou 0 V, até uns 20 mA. Como \
         entrada, diz se o que está ligado nele está em nível alto ou baixo.",
    );
    let special = match pin {
        Terminal::Ground | Terminal::GroundAlso(_) => {
            return tr(
                "The 0 V everything is measured from. Current comes out of 5 V or of a pin, goes \
                 through the circuit and returns here: without this path, nothing works.",
                "O 0 V, de onde tudo é medido. A corrente sai do 5 V ou de um pino, passa pelo \
                 circuito e volta por aqui: sem esse caminho, nada funciona.",
            )
            .to_owned();
        }
        Terminal::Five => {
            return tr(
                "5 V all the time, to power what you plug in. Joined straight to GND, it is a \
                 short circuit.",
                "5 V o tempo todo, pra alimentar o que você ligar. Ligado direto no GND, é um \
                 curto-circuito.",
            )
            .to_owned();
        }
        Terminal::Analog(n) => {
            let bus = tr(
                " This one is also part of the I²C bus, for sensors and displays.",
                " Este também faz parte do barramento I²C, de sensores e displays.",
            );
            let analog = tr(
                "Measures a voltage from 0 to 5 V, as a number from 0 to 1023: a knob, a light \
                 sensor. It also works as a digital pin.",
                "Mede uma tensão de 0 a 5 V, como um número de 0 a 1023: um potenciômetro, um \
                 sensor de luz. Também funciona como pino digital.",
            );
            return format!("{analog}{}", if n >= 4 { bus } else { "" });
        }
        Terminal::Digital(0 | 1) => tr(
            " This one is also the serial port, which talks to the computer: best left free.",
            " Este também é a porta serial, que conversa com o computador: melhor deixar livre.",
        ),
        Terminal::Digital(2) => tr(
            " This one can also interrupt the program the moment something changes.",
            " Este também pode interromper o programa na hora em que algo muda.",
        ),
        Terminal::Digital(3) => tr(
            " This one can also interrupt the program, and dim an LED by switching very fast \
             (PWM).",
            " Este também pode interromper o programa, e regular o brilho de um LED ligando e \
             desligando muito rápido (PWM).",
        ),
        Terminal::Digital(5 | 6 | 9) => tr(
            " This one can also dim an LED or set the speed of a motor, by switching very fast \
             (PWM).",
            " Este também regula o brilho de um LED ou a velocidade de um motor, ligando e \
             desligando muito rápido (PWM).",
        ),
        Terminal::Digital(10 | 11) => tr(
            " This one also does PWM, and is part of the SPI bus, for memory cards and screens.",
            " Este também faz PWM, e faz parte do barramento SPI, de cartões de memória e telas.",
        ),
        Terminal::Digital(12) => tr(
            " This one is also part of the SPI bus, for memory cards and screens.",
            " Este também faz parte do barramento SPI, de cartões de memória e telas.",
        ),
        Terminal::Digital(13) => tr(
            " This one also has the board's own LED on it, marked L.",
            " Neste também está o LED da própria placa, marcado com L.",
        ),
        _ => "",
    };
    format!("{general}{special}")
}

fn about_other_pin(name: &str) -> &'static str {
    match name {
        "VIN" => tr(
            "What comes in through the power jack, before the regulator. It can also be where \
             power comes in, 7 to 12 V.",
            "O que entra pelo conector de energia, antes do regulador. Também pode ser por onde a \
             energia entra, de 7 a 12 V.",
        ),
        "3V3" => tr(
            "3.3 V, for parts that 5 V would damage. It gives little current, about 50 mA.",
            "3,3 V, pra peças que o 5 V estragaria. Dá pouca corrente, uns 50 mA.",
        ),
        "RST" => tr(
            "Joined to GND, it restarts the program, as the button does.",
            "Ligado no GND, reinicia o programa, igual ao botão.",
        ),
        "IOREF" => tr(
            "Tells a board stacked on top which voltage the pins work at: 5 V here.",
            "Diz a uma placa encaixada em cima em que tensão os pinos trabalham: aqui, 5 V.",
        ),
        "AREF" => tr(
            "The voltage that counts as the highest for the analog pins, when 5 V is too much.",
            "A tensão que vale como máximo pros pinos analógicos, quando 5 V é demais.",
        ),
        "SDA" => tr(
            "The data line of the I²C bus, for sensors and displays. It is the same as A4.",
            "A linha de dados do barramento I²C, de sensores e displays. É o mesmo que o A4.",
        ),
        "SCL" => tr(
            "The clock line of the I²C bus, for sensors and displays. It is the same as A5.",
            "A linha de relógio do barramento I²C, de sensores e displays. É o mesmo que o A5.",
        ),
        _ => tr(
            "Goes nowhere: it is kept for later boards.",
            "Não vai a lugar nenhum: é reservado pra placas futuras.",
        ),
    }
}

fn about_hole(hole: Terminal) -> String {
    match hole {
        Terminal::Rail { plus, .. } => {
            let use_for = if plus {
                tr(
                    "The red line is for the positive side, such as 5 V.",
                    "A linha vermelha é pro positivo, como o 5 V.",
                )
            } else {
                tr("The blue line is for GND.", "A linha azul é pro GND.")
            };
            let joined = tr(
                "All the holes along this line are joined inside, from end to end, to spread power \
                 over the breadboard.",
                "Todos os furos desta linha são ligados por dentro, de ponta a ponta, pra levar a \
                 energia pela protoboard.",
            );
            format!("{joined} {use_for}")
        }
        Terminal::Hole { row, column } => {
            let (first, last) = if row < 5 { ('a', 'e') } else { ('f', 'j') };
            let joined = tr(
                "are joined inside. What goes into one is connected to whatever is in the others. \
                 The gap in the middle parts the two sides.",
                "são ligados por dentro. O que entra num deles fica conectado ao que estiver nos \
                 outros. O vão do meio separa os dois lados.",
            );
            let holes = tr("Holes", "Os furos");
            let to = tr("to", "a");
            format!("{holes} {first}{column} {to} {last}{column} {joined}")
        }
        _ => String::new(),
    }
}

/// The name and the explanation of what is always on the desk.
fn fixed(thing: Thing) -> (&'static str, &'static str) {
    match thing {
        Thing::Chip => (
            tr("ATmega328P microcontroller", "Microcontrolador ATmega328P"),
            tr(
                "The brain. It runs your program, about 16 million steps a second, reading and \
                 driving the pins. It holds 32 KB of program and 2 KB of memory. Here it runs the \
                 same compiled program a real one would.",
                "O cérebro. Roda o seu programa, uns 16 milhões de passos por segundo, lendo e \
                 acionando os pinos. Guarda 32 KB de programa e 2 KB de memória. Aqui ele roda o \
                 mesmo programa compilado que rodaria num de verdade.",
            ),
        ),
        Thing::Breadboard => (
            tr("Breadboard", "Protoboard"),
            tr(
                "For building circuits with no soldering: parts and wires just plug in. Click on a \
                 hole to see which others it is joined to.",
                "Pra montar circuito sem solda: é só encaixar peças e fios. Clique num furo pra \
                 ver com quais outros ele é ligado.",
            ),
        ),
        Thing::Board => (
            tr("Board", "Placa"),
            tr(
                "Holds the microcontroller and what it needs to work: power, a clock, USB, and \
                 pins to plug things into. The lines are the copper that joins them.",
                "Reúne o microcontrolador e o que ele precisa pra funcionar: energia, relógio, USB \
                 e pinos pra ligar coisas. Os traços são o cobre que liga tudo.",
            ),
        ),
        Thing::Usb => (
            "USB",
            tr(
                "Joins the board to a computer: it powers the board and brings in new programs.",
                "Liga a placa no computador: alimenta a placa e recebe programas novos.",
            ),
        ),
        Thing::PowerJack => (
            tr("Power jack", "Conector de energia"),
            tr(
                "Powers the board from an adapter of 7 to 12 V, when there is no USB.",
                "Alimenta a placa com uma fonte de 7 a 12 V, quando não há USB.",
            ),
        ),
        Thing::Crystal => (
            tr("Crystal", "Cristal"),
            tr(
                "Vibrates 16 million times a second, always at the same pace: it is the beat the \
                 board works to, and what makes its timing exact.",
                "Vibra 16 milhões de vezes por segundo, sempre no mesmo ritmo: é a batida que a \
                 placa segue, e o que deixa a contagem de tempo exata.",
            ),
        ),
        Thing::Capacitor { input: true } => (
            tr("Input capacitor, 47 µF", "Capacitor de entrada, 47 µF"),
            tr(
                "Stores a little energy from the power jack and gives it back in an instant, so \
                 the regulator gets a steady voltage. The dark side of its top is the negative.",
                "Guarda um pouco da energia que vem do conector e devolve na hora, pro regulador \
                 receber uma tensão firme. O lado escuro em cima é o negativo.",
            ),
        ),
        Thing::Capacitor { input: false } => (
            tr("Output capacitor, 47 µF", "Capacitor de saída, 47 µF"),
            tr(
                "Holds the 5 V steady when something draws more current all of a sudden, such as \
                 a motor starting. The dark side of its top is the negative.",
                "Segura o 5 V firme quando algo puxa mais corrente de repente, tipo um motor \
                 ligando. O lado escuro em cima é o negativo.",
            ),
        ),
        Thing::Regulator => (
            tr("Voltage regulator", "Regulador de tensão"),
            tr(
                "Brings what comes in through the power jack down to a steady 5 V. What is left \
                 over becomes heat.",
                "Baixa o que entra pelo conector de energia pra 5 V firmes. O que sobra vira calor.",
            ),
        ),
        Thing::UsbChip => (
            tr("USB chip", "Chip do USB"),
            tr(
                "Translates between the computer's USB and the serial port of the microcontroller.",
                "Traduz entre o USB do computador e a porta serial do microcontrolador.",
            ),
        ),
        Thing::Tiny(n) => tiny(n),
        Thing::Screw(_) => (
            tr("Screw hole", "Furo de parafuso"),
            tr(
                "Fixes the board to a box or a base with a 3 mm screw. No copper comes near it.",
                "Prende a placa numa caixa ou base com um parafuso de 3 mm. Nenhum cobre passa \
                 perto dele.",
            ),
        ),
        Thing::Programming => (
            tr("Programming pins (ICSP)", "Pinos de gravação (ICSP)"),
            tr(
                "Write a program straight into the chip, with no USB. They are also the SPI bus.",
                "Gravam um programa direto no chip, sem passar pelo USB. São também o barramento \
                 SPI.",
            ),
        ),
        Thing::Reset => (
            tr("Reset button", "Botão de reset"),
            tr(
                "Restarts the program from the beginning. Here, use the round arrow at the top.",
                "Recomeça o programa do início. Aqui, use a seta redonda lá em cima.",
            ),
        ),
        Thing::BoardLed => (
            tr("LED L, on pin 13", "LED L, no pino 13"),
            tr(
                "The board's own LED: it lights when the program raises pin 13, so you can test \
                 something with nothing plugged in.",
                "O LED da própria placa: acende quando o programa liga o pino 13, e dá pra testar \
                 algo sem ligar nada.",
            ),
        ),
        Thing::PowerLed => (
            tr("LED ON", "LED ON"),
            tr(
                "Lit while the board has power.",
                "Fica aceso enquanto a placa tem energia.",
            ),
        ),
        Thing::SerialLed { sends: true } => (
            tr("LED TX", "LED TX"),
            tr(
                "Blinks as the board sends data to the computer, over USB.",
                "Pisca quando a placa manda dados pro computador, pelo USB.",
            ),
        ),
        Thing::SerialLed { sends: false } => (
            tr("LED RX", "LED RX"),
            tr(
                "Blinks as data comes from the computer, such as a new program.",
                "Pisca quando chegam dados do computador, tipo um programa novo.",
            ),
        ),
        Thing::Fuse => (
            tr("USB fuse", "Fusível do USB"),
            tr(
                "Cuts the power when something draws more than the computer can give, about \
                 500 mA, and works again once it cools. It protects the USB port.",
                "Corta a energia quando algo puxa mais do que o computador aguenta dar, uns \
                 500 mA, e volta sozinho quando esfria. Protege a porta USB.",
            ),
        ),
        Thing::Diode => (
            tr("Diode", "Diodo"),
            tr(
                "Lets current in from the power jack one way only: an adapter with its poles \
                 swapped does no harm.",
                "Só deixa a corrente do conector de energia entrar num sentido: uma fonte com os \
                 polos trocados não estraga nada.",
            ),
        ),
        Thing::PowerSwitch => (
            tr("Power selector", "Seletor de energia"),
            tr(
                "Picks where the board gets its power: from the jack when something is plugged in \
                 there, from the USB when not.",
                "Escolhe de onde vem a energia: do conector quando há uma fonte ligada nele, do \
                 USB quando não há.",
            ),
        ),
        Thing::Part(_)
        | Thing::Leg { .. }
        | Thing::Wire(_)
        | Thing::Pin(_)
        | Thing::OtherPin(_)
        | Thing::Hole(_) => ("", ""),
    }
}

/// Each of the tiny resistors and capacitors, in the order the board has them.
fn tiny(n: usize) -> (&'static str, &'static str) {
    match n {
        0 => (
            tr("Resistor of LED L, 1 kΩ", "Resistor do LED L, 1 kΩ"),
            tr(
                "Limits the current of the LED on pin 13. Without it, that LED would burn.",
                "Limita a corrente do LED do pino 13. Sem ele, esse LED queimaria.",
            ),
        ),
        1 => (
            tr("Resistor of LED TX, 1 kΩ", "Resistor do LED TX, 1 kΩ"),
            tr(
                "Limits the current of the LED that shows data leaving.",
                "Limita a corrente do LED que mostra os dados saindo.",
            ),
        ),
        2 => (
            tr("Resistor of LED RX, 1 kΩ", "Resistor do LED RX, 1 kΩ"),
            tr(
                "Limits the current of the LED that shows data arriving.",
                "Limita a corrente do LED que mostra os dados chegando.",
            ),
        ),
        3 => (
            tr("Chip capacitor, 100 nF", "Capacitor do chip, 100 nF"),
            tr(
                "A tiny reserve right beside the microcontroller. Each time the chip switches it \
                 needs a gulp of current, and takes it from here, too fast for it to come from \
                 far.",
                "Uma reserva minúscula colada no microcontrolador. Cada vez que o chip chaveia, \
                 ele precisa de um gole de corrente, e pega daqui, rápido demais pra vir de longe.",
            ),
        ),
        4 => (
            tr("Reset resistor, 10 kΩ", "Resistor do reset, 10 kΩ"),
            tr(
                "Keeps the reset pin at 5 V, so the chip does not restart by itself. The button \
                 wins over it and pulls the pin to GND.",
                "Mantém o pino de reset em 5 V, pro chip não reiniciar sozinho. O botão vence ele \
                 e puxa o pino pro GND.",
            ),
        ),
        5 => (
            tr("Resistor of LED ON, 1 kΩ", "Resistor do LED ON, 1 kΩ"),
            tr(
                "Limits the current of the LED that shows the board has power.",
                "Limita a corrente do LED que mostra que a placa tem energia.",
            ),
        ),
        6 => (
            tr("5 V capacitor, 100 nF", "Capacitor do 5 V, 100 nF"),
            tr(
                "Takes the fast noise out of the 5 V, which the large capacitors are too slow for.",
                "Tira o ruído rápido do 5 V, pro qual os capacitores grandes são lentos demais.",
            ),
        ),
        _ => (
            tr("Crystal capacitor, 22 pF", "Capacitor do cristal, 22 pF"),
            tr(
                "There are two, one on each leg of the crystal. They help it start to vibrate and \
                 keep it on the right pace.",
                "São dois, um em cada perna do cristal. Ajudam ele a começar a vibrar e a ficar no \
                 ritmo certo.",
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use protobench_contracts::Span;

    use super::*;
    use crate::Opened;

    fn terminal(name: &str) -> Terminal {
        Terminal::parse(name).unwrap()
    }

    #[test]
    fn everything_has_a_name_and_an_explanation() {
        let sim = Sim::new(Opened::blink().unwrap()).unwrap();
        let mut things = vec![
            Thing::Breadboard,
            Thing::Board,
            Thing::Usb,
            Thing::PowerJack,
            Thing::Chip,
            Thing::Crystal,
            Thing::Capacitor { input: true },
            Thing::Capacitor { input: false },
            Thing::Regulator,
            Thing::UsbChip,
            Thing::Screw(0),
            Thing::Programming,
            Thing::Reset,
            Thing::BoardLed,
            Thing::PowerLed,
            Thing::SerialLed { sends: true },
            Thing::SerialLed { sends: false },
            Thing::Fuse,
            Thing::Diode,
            Thing::PowerSwitch,
        ];
        things.extend((0..9).map(Thing::Tiny));
        things.extend((0..sim.opened.project.parts.len()).map(Thing::Part));
        things.extend((0..sim.opened.project.wires.len()).map(Thing::Wire));
        let pins = (0..14).map(Terminal::Digital);
        let pins = pins.chain((0..6).map(Terminal::Analog));
        things.extend(
            pins.chain([Terminal::Ground, Terminal::Five])
                .map(Thing::Pin),
        );
        let others = ["SCL", "SDA", "AREF", "NC", "IOREF", "RST", "3V3", "VIN"];
        things.extend(others.map(Thing::OtherPin));
        things.extend(["a1", "j30", "T+3", "B-9"].map(|h| Thing::Hole(terminal(h))));
        for thing in things {
            let explained = explain(thing, &sim);
            assert!(!explained.name.is_empty(), "{thing:?}");
            assert!(explained.about.len() > 20, "{thing:?}");
        }
    }

    #[test]
    fn what_is_told_of_a_part_before_it_is_there_points_at_nothing_on_the_bench() {
        for kind in crate::library::kinds() {
            let told = briefly(kind);
            assert!(told.ends_with('.') && told.len() > 40, "{told}");
            assert!(told.chars().count() < 360, "{told}");
            for there in [
                " above",
                "em cima e",
                "ali em cima",
                "Hold it here",
                "Segure aqui",
            ] {
                assert!(!told.contains(there), "{told}");
            }
        }
    }

    #[test]
    fn it_says_what_goes_on_right_now() {
        let mut sim = Sim::new(Opened::blink().unwrap()).unwrap();
        sim.run_for(Span::from_ms(100));
        let value = |thing, at: usize| explain(thing, &sim).now[at].1.clone();
        assert_eq!(value(Thing::Part(1), 0), tr("lit", "aceso"));
        // The anode's column: the LED and its resistor.
        assert_eq!(value(Thing::Hole(terminal("a12")), 1), "R1, D1");
        assert_eq!(value(Thing::Hole(terminal("a12")), 0), "1.75 V");
        assert_eq!(value(Thing::Pin(terminal("D2")), 1), "S1");
        assert_eq!(value(Thing::Hole(terminal("a8")), 1), "R1, D8");
        let empty = value(Thing::Hole(terminal("a1")), 0);
        assert_eq!(empty, tr("nothing plugged in", "nada ligado"));
    }

    #[test]
    fn it_says_what_a_shift_register_shows() {
        let chaser = crate::EXAMPLES
            .iter()
            .find(|e| e.firmware == "chaser.hex")
            .unwrap();
        let project = protobench_project::Project::read(chaser.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut sim = Sim::new(Opened { project, program }).unwrap();
        let chip = Thing::Part(0);
        assert!(explain(chip, &sim).name.starts_with("U1"));
        // The light is on the third LED from 160 ms to 240 ms.
        sim.run_for(Span::from_ms(180));
        sim.run_for(Span::from_ms(40));
        let now = explain(chip, &sim).now;
        assert_eq!(now[0].1, "0000 0100");
        // The 6.65 mA of the LED, and the 50 µA it takes for itself.
        assert_eq!(now[1].1, "6.70 mA");
        assert_eq!(now[2].1, "5.00 V");
        // A wire says which leg of the chip it goes to.
        let wires = &sim.opened.project.wires;
        let tags: Vec<String> = (0..wires.len()).filter_map(|n| tag(n, &sim)).collect();
        assert_eq!(
            tags[..5],
            ["D11 – DS", "D13 – SHCP", "D10 – STCP", "Q0", "Q1"]
        );
    }
}
