//! What is wrong, told to whoever builds the circuit: what it is, why it
//! matters and what to do, for someone who never read a datasheet.

use protobench_library::{Both, Words as Own};

use super::{Finding, Trouble};
use crate::{Chip, Kind, PIN_LIMIT, Part, Project, SUPPLY_LIMIT, Terminal};

/// Picks the words in the language being spoken, of the English and the
/// Portuguese.
pub type Pick = fn(&'static str, &'static str) -> &'static str;

/// A finding in words, each a whole sentence or more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Words {
    /// What is wrong.
    pub what: String,
    /// Why it matters.
    pub why: String,
    /// What to do.
    pub cure: String,
}

/// A quantity with three digits and a prefix, such as `12.9 mA`.
pub fn quantity(value: f64, unit: &str) -> String {
    let size = value.abs();
    // Less than this is what a solver leaves behind, or no meter shows.
    if size < 5e-9 || unit == "V" && size < 5e-4 {
        return format!("0 {unit}");
    }
    // The first prefix with which it does not round to a thousand.
    let prefixes = [(1e9, "n"), (1e6, "µ"), (1e3, "m"), (1.0, ""), (1e-3, "k")];
    let fits = prefixes.into_iter().find(|(scale, _)| size * scale < 999.5);
    let (scale, prefix) = fits.unwrap_or((1e-6, "M"));
    let shown = value * scale;
    let digits = match shown.abs() {
        s if s < 9.995 => 2,
        s if s < 99.95 => 1,
        _ => 0,
    };
    format!("{shown:.digits$} {prefix}{unit}")
}

/// The same without zeros that say nothing, for a value someone chose.
pub fn nominal(value: f64, unit: &str) -> String {
    let text = quantity(value, unit);
    match text.split_once(' ') {
        Some((number, unit)) if number.contains('.') => {
            let number = number.trim_end_matches('0').trim_end_matches('.');
            format!("{number} {unit}")
        }
        _ => text,
    }
}

/// Puts each value where its name is between braces.
pub fn fill(text: &str, with: &[(&str, &str)]) -> String {
    let mut told = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        told.push_str(before);
        let Some((name, after)) = after.split_once('}') else {
            rest = after;
            break;
        };
        let value = with.iter().find(|(known, _)| *known == name);
        told.push_str(value.map_or(name, |(_, value)| *value));
        rest = after;
    }
    told.push_str(rest);
    told
}

/// Names one after the other, as they are said: `R1, R2 and D1`.
pub(crate) fn listed(names: &[String], pick: Pick) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [all @ .., last] => format!("{} {} {last}", all.join(", "), pick("and", "e")),
    }
}

/// What works at 5 V stands at least that.
const FIVE: f64 = 5.0;

/// At most this many parts are named, and the rest are counted.
const NAMED: usize = 4;

impl Finding {
    /// What is wrong with `project`, in the words that `pick` chooses, each
    /// part called as `name` calls it.
    pub fn words(&self, project: &Project, pick: Pick, name: impl Fn(&Part) -> &str) -> Words {
        let parts = self.parts.iter().filter_map(|n| project.parts.get(*n));
        let mut names: Vec<String> = parts.clone().map(|part| name(part).to_owned()).collect();
        if names.len() > NAMED {
            let more = (names.len() - NAMED + 1).to_string();
            names.truncate(NAMED - 1);
            names.push(fill(pick("{n} more", "mais {n}"), &[("n", &more)]));
        }
        let pins = self.at.iter().filter(|at| is_pin(**at));
        let pins: Vec<String> = pins.map(ToString::to_string).collect();
        let about = About {
            pick,
            trouble: self.trouble,
            kind: parts.clone().next().map(|part| part.kind),
            is_one: pins.len() == 1,
            parts: listed(&names, pick),
            pins: listed(&pins, pick),
            chip: project.board.chip(),
            bus: project.board.two_wire().map(|at| at.to_string()),
            fighting: self.fighting(names, pins),
            generators: self.generators(project),
        };
        Words {
            what: about.what(),
            why: fill(
                about.why(),
                &[
                    ("ends", &self.ends(pick)),
                    ("sda", &about.bus[0]),
                    ("scl", &about.bus[1]),
                ],
            ),
            cure: about.cure(),
        }
    }

    /// Where the wire of each pin ends: `D2 at j10 and D3 at j11`.
    fn ends(&self, pick: Pick) -> String {
        let mut ends: Vec<String> = Vec::new();
        for at in &self.at {
            match ends.last_mut() {
                Some(end) if !is_pin(*at) => {
                    end.push_str(if end.contains(' ') {
                        ", "
                    } else {
                        pick(" at ", " em ")
                    });
                    end.push_str(&at.to_string());
                }
                _ => ends.push(at.to_string()),
            }
        }
        listed(&ends, pick)
    }

    /// The names of the generators it is about.
    fn generators(&self, project: &Project) -> Vec<String> {
        let Trouble::GeneratorFights { generator, other } = self.trouble else {
            return Vec::new();
        };
        let all = [Some(generator), other].into_iter().flatten();
        let all = all.filter_map(|n| project.generators.get(n));
        all.map(|one| one.id.clone()).collect()
    }

    /// Everything that pushes the same row: the supply, pins and parts.
    fn fighting(&self, parts: Vec<String>, pins: Vec<String>) -> Vec<String> {
        let powers = [Terminal::Five, Terminal::Three, Terminal::Ground];
        let power = powers.iter().filter(|power| self.at.contains(power));
        let power = power.map(ToString::to_string);
        power.chain(pins).chain(parts).collect()
    }
}

fn is_pin(at: Terminal) -> bool {
    matches!(at, Terminal::Digital(_) | Terminal::Analog(_))
}

/// A pin as a sketch writes it: `2`, or `A0`.
fn in_code(pin: Terminal) -> String {
    match pin {
        Terminal::Digital(n) => n.to_string(),
        other => other.to_string(),
    }
}

/// What there is to say something of.
struct About {
    pick: Pick,
    trouble: Trouble,
    /// What the part is, or the first of them.
    kind: Option<Kind>,
    /// Whether it is about one pin.
    is_one: bool,
    parts: String,
    pins: String,
    chip: Chip,
    /// Where the board has its I²C.
    bus: [String; 2],
    fighting: Vec<String>,
    generators: Vec<String>,
}

impl About {
    fn say(&self, english: &'static str, portuguese: &'static str) -> String {
        self.with(english, portuguese, &[])
    }

    fn with(
        &self,
        english: &'static str,
        portuguese: &'static str,
        more: &[(&str, &str)],
    ) -> String {
        let mut all = vec![
            ("part", self.parts.as_str()),
            ("pins", self.pins.as_str()),
            ("sda", self.bus[0].as_str()),
            ("scl", self.bus[1].as_str()),
        ];
        all.extend_from_slice(more);
        fill((self.pick)(english, portuguese), &all)
    }

    /// The same of a current, and of the most there should be.
    fn over(
        &self,
        english: &'static str,
        portuguese: &'static str,
        most: f64,
        limit: f64,
    ) -> String {
        let (most, limit) = (quantity(most, "A"), nominal(limit, "A"));
        self.with(english, portuguese, &[("most", &most), ("limit", &limit)])
    }

    fn what(&self) -> String {
        match self.trouble {
            Trouble::Short => self.say(
                "5V is joined straight to GND: a short circuit.",
                "O 5V está ligado direto no GND: um curto-circuito.",
            ),
            Trouble::LowShort { to } => self.with(
                "3V3 is joined straight to {to}.",
                "O 3V3 está ligado direto no {to}.",
                &[("to", &to.to_string())],
            ),
            Trouble::ShortsWhenClosed { most: None } => self.say(
                "When {part} closes, it joins 5V straight to GND: a short circuit.",
                "Quando {part} fecha, liga o 5V direto no GND: um curto-circuito.",
            ),
            Trouble::ShortsWhenClosed { most: Some(most) } => self.over(
                "{part} took {most}: a short circuit through it, from 5V straight to GND.",
                "Passaram {most} por {part}: um curto-circuito, do 5V direto pro GND.",
                most,
                SUPPLY_LIMIT,
            ),
            Trouble::NoResistor { most: None } => self.say(
                "{part} has no resistor on its way.",
                "{part} está sem resistor no caminho.",
            ),
            Trouble::NoResistor { most: Some(most) } => self.over(
                "{part} took {most} with no resistor on its way, and burns above {limit}.",
                "Passaram {most} por {part}, sem resistor no caminho, e acima de {limit} ele queima.",
                most,
                self.kind.and_then(Kind::limit).unwrap_or_default(),
            ),
            Trouble::Backwards => self.backwards(),
            Trouble::Fight => self.fight(),
            Trouble::GeneratorFights { .. } => {
                let mut all = self.generators.clone();
                // Where two of them meet is not one more that drives it.
                if all.len() == 1 {
                    all.extend_from_slice(&self.fighting);
                }
                self.with(
                    "{all} drive the same point, and push against each other.",
                    "{all} mandam no mesmo ponto, e um empurra contra o outro.",
                    &[("all", &listed(&all, self.pick))],
                )
            }
            Trouble::DrivenStraight { most: None, .. } => self.say(
                "{part} takes its power straight from pin {pins}.",
                "{part} puxa a energia direto do pino {pins}.",
            ),
            Trouble::DrivenStraight {
                most: Some(most), ..
            } => self.over(
                "{part} takes its power straight from pin {pins}, which gave {most} and burns \
                 above {limit}.",
                "{part} puxa a energia direto do pino {pins}, que deu {most} e queima acima de \
                 {limit}.",
                most,
                PIN_LIMIT,
            ),
            Trouble::PinOver { most, .. } => self.over(
                "Pin {pins} gave {most}, and a pin of the chip gives {limit} at most.",
                "O pino {pins} deu {most}, e um pino do chip dá no máximo {limit}.",
                most,
                PIN_LIMIT,
            ),
            Trouble::ChipOver { most } => self.over(
                "The pins gave {most} all together, and the chip gives {limit} at most.",
                "Os pinos deram {most} somados, e o chip dá no máximo {limit}.",
                most,
                self.chip.gives(),
            ),
            Trouble::PartOver {
                most,
                limit: Some(limit),
            } if self.feeds() => self.over(
                "{part} gave {most}, and gives {limit} at most: it turns itself off.",
                "{part} deu {most}, e dá no máximo {limit}: ela se desliga.",
                most,
                limit,
            ),
            Trouble::PartOver {
                most,
                limit: Some(limit),
            } => self.over(
                "{part} took {most}, and burns above {limit}.",
                "Passaram {most} por {part}, que queima acima de {limit}.",
                most,
                limit,
            ),
            Trouble::TooManyVolts { most, limit } => {
                let (most, limit) = (quantity(most, "V"), nominal(limit, "V"));
                let all = [("most", &*most), ("limit", &*limit)];
                if self.pins.is_empty() {
                    self.with(
                        "{part} is fed with {most}, and stands {limit} at most.",
                        "{part} está recebendo {most}, e aguenta no máximo {limit}.",
                        &all,
                    )
                } else {
                    self.with(
                        "Pin {pins} is at {most}, and a pin of the chip stands {limit} at most.",
                        "O pino {pins} está com {most}, e um pino do chip aguenta no máximo \
                         {limit}.",
                        &all,
                    )
                }
            }
            Trouble::NoCommonGround => self.say(
                "The - of {part} is not joined to the GND of the board.",
                "O - de {part} não está ligado no GND da placa.",
            ),
            Trouble::CrossedCoils => self.say(
                "The wires of {part} are mixed up: a coil has each of its ends on another pair of \
                 its driver.",
                "Os fios de {part} estão misturados: uma bobina está com cada ponta num par \
                 diferente do driver.",
            ),
            Trouble::PartOver { most, limit: None } => self.over(
                "{part} took {most}, and the board gives {limit} at most: a short circuit \
                 through it.",
                "Passaram {most} por {part}, e a placa dá no máximo {limit}: um curto-circuito \
                 por ali.",
                most,
                SUPPLY_LIMIT,
            ),
            Trouble::Burnt {
                most: Some(most), ..
            } => self.over(
                "{part} burned: {most} went through it, and it stands {limit}.",
                "{part} queimou: passaram {most}, e o limite é {limit}.",
                most,
                self.kind.and_then(Kind::limit).unwrap_or_default(),
            ),
            Trouble::Burnt {
                reversed: Some(volts),
                ..
            } => self.with(
                "{part} burst: it was held at {volts} the wrong way around.",
                "{part} estourou: ficou com {volts} ao contrário.",
                &[("volts", &quantity(volts, "V"))],
            ),
            Trouble::Burnt { .. } => self.say("{part} burned.", "{part} queimou."),
            Trouble::Sags { most } => self.over(
                "What is on 5V takes {most} in all, and the USB port gives {limit} at most.",
                "O que está no 5V puxa {most} no total, e a porta USB dá no máximo {limit}.",
                most,
                SUPPLY_LIMIT,
            ),
            Trouble::LowSags { most, limit } => self.over(
                "What is on 3V3 takes {most} in all, and the board gives {limit} there at most.",
                "O que está no 3V3 puxa {most} no total, e ali a placa dá no máximo {limit}.",
                most,
                limit,
            ),
            _ => self.unjoined(),
        }
    }

    /// What there is to say of what does nothing, or is not joined.
    fn unjoined(&self) -> String {
        match self.trouble {
            Trouble::LooseLegs { legs } => self.loose(legs),
            Trouble::Unjoined => self.say(
                "{part} is not joined to anything yet.",
                "{part} ainda não tem nenhuma ligação.",
            ),
            Trouble::Bypassed => self.say(
                "All the legs of {part} are joined to each other.",
                "Todas as pernas de {part} estão ligadas entre si.",
            ),
            Trouble::NoPull { .. } => self.say(
                "While {part} is open nothing holds pin {pins}: what it reads is left to chance.",
                "Com {part} aberto, nada segura o pino {pins}: o que ele lê fica por conta do acaso.",
            ),
            Trouble::Floating { .. } => self.say(
                "The program reads pin {pins}, and nothing holds it: what it reads is left to \
                 chance.",
                "O programa lê o pino {pins}, e nada segura esse pino: o que ele lê fica por \
                 conta do acaso.",
            ),
            Trouble::Untouched if self.is_one => self.say(
                "The program does nothing with pin {pins}, and there is something on it: {part}.",
                "O programa não faz nada com o pino {pins}, e tem algo ligado nele: {part}.",
            ),
            Trouble::Untouched => self.say(
                "The program does nothing with the pins {pins}, and there is something on them: \
                 {part}.",
                "O programa não faz nada com os pinos {pins}, e tem algo ligado neles: {part}.",
            ),
            Trouble::NothingOn if self.is_one => self.say(
                "The program uses pin {pins}, and nothing is on it.",
                "O programa usa o pino {pins}, e não tem nada ligado nele.",
            ),
            Trouble::NothingOn => self.say(
                "The program uses the pins {pins}, and nothing is on them.",
                "O programa usa os pinos {pins}, e não tem nada ligado neles.",
            ),
            Trouble::WireToNothing if self.is_one => self.say(
                "The wire of pin {pins} ends where there is nothing else.",
                "O fio do pino {pins} termina onde não tem mais nada.",
            ),
            Trouble::WireToNothing => self.say(
                "The wires of the pins {pins} end where there is nothing else.",
                "Os fios dos pinos {pins} terminam onde não tem mais nada.",
            ),
            Trouble::OffBus { is_swapped: true } => self.say(
                "{part} has SDA and SCL swapped.",
                "{part} está com SDA e SCL trocados.",
            ),
            Trouble::OffBus { is_swapped: false } => self.say(
                "SDA and SCL of {part} are not on {sda} and {scl}.",
                "O SDA e o SCL de {part} não estão no {sda} e no {scl}.",
            ),
            Trouble::UnfedRail { plus: true } => self.say(
                "Nothing takes 5V to the red rail, and there is something on it: {part}.",
                "Nada leva o 5V até o trilho vermelho, e tem algo ligado nele: {part}.",
            ),
            // The rest is told before this is asked.
            _ => self.say(
                "Nothing takes the blue rail to GND, and there is something on it: {part}.",
                "Nada leva o trilho azul até o GND, e tem algo ligado nele: {part}.",
            ),
        }
    }

    /// Whether what it is about feeds the others.
    fn feeds(&self) -> bool {
        self.kind
            .is_some_and(|kind| kind.package().feeds().is_some())
    }

    /// What a part says of itself, or else what is said of most.
    fn own(
        &self,
        of: impl Fn(&'static Own) -> Option<&'static Both>,
        english: &'static str,
        portuguese: &'static str,
    ) -> String {
        match self.kind.and_then(|kind| of(&kind.package().words)) {
            Some([english, portuguese]) => self.say(english, portuguese),
            None => self.say(english, portuguese),
        }
    }

    fn backwards(&self) -> String {
        self.own(
            |words| words.backwards.as_ref(),
            "{part} is the wrong way around, and does not light.",
            "{part} está ao contrário, e não acende.",
        )
    }

    fn fight(&self) -> String {
        if self.fighting.len() < 2 {
            return self.say(
                "Two outputs of {part} are joined, and push against each other.",
                "Duas saídas de {part} estão ligadas entre si, e uma empurra contra a outra.",
            );
        }
        let all = listed(&self.fighting, self.pick);
        self.with(
            "{all} are outputs joined to each other, and push against each other.",
            "{all} são saídas ligadas entre si, e uma empurra contra a outra.",
            &[("all", &all)],
        )
    }

    /// Which legs are joined to nothing, by their names when they have any.
    fn loose(&self, legs: u64) -> String {
        let names = self.kind.map_or(&[][..], Kind::legs).iter().enumerate();
        let loose = names.filter(|(leg, _)| legs >> leg & 1 == 1);
        let mut names: Vec<String> = loose.map(|(_, name)| (*name).to_owned()).collect();
        names.retain(|name| !name.is_empty());
        // A digit has the same negative on two legs.
        names.dedup();
        let is_one = names.len() == 1;
        let all = listed(&names, self.pick);
        let all = [("legs", all.as_str())];
        match (is_one, names.is_empty()) {
            (_, true) => self.say(
                "One leg of {part} is joined to nothing.",
                "Uma perna de {part} não está ligada em nada.",
            ),
            (true, false) => self.with(
                "The leg {legs} of {part} is joined to nothing.",
                "A perna {legs} de {part} não está ligada em nada.",
                &all,
            ),
            (false, false) => self.with(
                "The legs {legs} of {part} are joined to nothing.",
                "As pernas {legs} de {part} não estão ligadas em nada.",
                &all,
            ),
        }
    }

    fn why(&self) -> &'static str {
        let (english, portuguese) = match self.trouble {
            Trouble::Short => (
                "All the current the board can give goes through those wires, and nothing is left \
                 for the rest. On a real table something burns, or the computer turns the USB \
                 port off.",
                "Toda a corrente que a placa consegue dar passa por esses fios, e não sobra nada \
                 pro resto. Na mesa de verdade alguma coisa queima, ou o computador desliga a \
                 porta USB.",
            ),
            Trouble::LowShort { to: Terminal::Five } => (
                "5 V goes into what makes the 3.3 V of the board, and into all that is on it: a \
                 chip made for 3.3 V burns with that.",
                "Os 5 V entram no que faz os 3,3 V da placa e em tudo o que está nele: um chip \
                 feito pra 3,3 V queima com isso.",
            ),
            Trouble::LowShort { .. } => (
                "All that the 3.3 V of the board can give goes through those wires, and nothing \
                 is left for what is on it. On a real table the regulator that makes it gets hot, \
                 and may burn.",
                "Tudo o que o 3,3 V da placa consegue dar passa por esses fios, e não sobra nada \
                 pro que está nele. Na mesa de verdade o regulador que o produz esquenta e pode \
                 queimar.",
            ),
            Trouble::ShortsWhenClosed { .. } => (
                "A closed contact holds nothing back: all the current the board can give goes \
                 through it.",
                "Um contato fechado não segura nada: passa por ele toda a corrente que a placa \
                 consegue dar.",
            ),
            Trouble::NoResistor { .. } => (
                "An LED does not hold its own current back. Once it is on it takes all there is, \
                 and burns, or burns the pin that feeds it.",
                "Um LED não segura a própria corrente. Depois que acende, puxa tudo que tiver, e \
                 queima, ou queima o pino que o alimenta.",
            ),
            Trouble::Backwards => return self.why_backwards(),
            Trouble::Fight => (
                "When one is high and the other is low, nothing holds back the current between \
                 them, and one of them burns.",
                "Quando uma está em nível alto e a outra em nível baixo, nada segura a corrente \
                 entre elas, e uma das duas queima.",
            ),
            Trouble::GeneratorFights { .. } => (
                "When one is high and the other is low, only the output resistance of the \
                 generator holds back the current between them, and the voltage there is \
                 neither of the two.",
                "Quando um está em nível alto e o outro em nível baixo, só a resistência de saída \
                 do gerador segura a corrente entre eles, e a tensão ali não é a de nenhum dos \
                 dois.",
            ),
            Trouble::DrivenStraight { .. } => (
                "A pin of the chip gives 40 mA at most. Motors, servos and relays take much more, \
                 most of all when they start, and the pin burns.",
                "Um pino do chip dá no máximo 40 mA. Motor, servo e relé puxam bem mais que isso, \
                 principalmente na partida, e o pino queima.",
            ),
            Trouble::PinOver { .. } => (
                "Above that the pin burns, and often the chip with it.",
                "Acima disso o pino queima, e muitas vezes o chip vai junto.",
            ),
            Trouble::ChipOver { .. } => (
                "Each pin is within its own limit, but all that current comes into the chip by the \
                 same leg, and heats it until it burns.",
                "Cada pino está dentro do próprio limite, mas essa corrente toda entra no chip \
                 pela mesma perna, e ele esquenta até queimar.",
            ),
            Trouble::TooManyVolts { limit, .. } if limit < FIVE => (
                "It works at 3.3 V and stands little more than that: 5 V burns it, and does it at \
                 once.",
                "Isso trabalha em 3,3 V e aguenta pouco mais: 5 V queimam, e na hora.",
            ),
            Trouble::TooManyVolts { .. } => (
                "What works at 5 V burns with more than that, and does it at once: there is no \
                 time to pull the wire out.",
                "O que trabalha em 5 V queima com mais que isso, e na hora: não dá tempo de tirar \
                 o fio.",
            ),
            Trouble::NoCommonGround => (
                "Its volts are from its own -, and those of a pin are from the GND of the board. \
                 With the two apart nothing holds one to the other, and what they share hears \
                 nothing right. On this bench it gives nothing until they are joined.",
                "A tensão dela conta do próprio -, e a de um pino conta do GND da placa. Com os \
                 dois separados, nada prende uma na outra, e o que elas dividem não entende nada \
                 direito. Nesta bancada ela não dá nada até os dois estarem juntos.",
            ),
            Trouble::CrossedCoils => (
                "The driver gives each pair of its legs a current of its own, first one way and \
                 then the other. With a coil between two pairs the field goes back and forth in \
                 place of around, and the motor hums and does not turn.",
                "O driver dá a cada par de pernas uma corrente só dele, ora num sentido, ora no \
                 outro. Com uma bobina entre dois pares, o campo vai e volta em vez de girar, e o \
                 motor zumbe e não sai do lugar.",
            ),
            Trouble::PartOver { limit: Some(_), .. } if self.feeds() => (
                "It turns itself off so as not to burn, and tries again after a while, over and \
                 over.",
                "Ela se desliga pra não queimar, e tenta de novo depois de um tempo, sem parar.",
            ),
            Trouble::PartOver { limit: Some(_), .. } => (
                "More current than a part takes heats it until it burns.",
                "Corrente demais esquenta a peça até ela queimar.",
            ),
            Trouble::PartOver { limit: None, .. } => (
                "It holds back too little of the current. On a real table the USB port turns off, \
                 or something burns.",
                "Ela segura muito pouco da corrente. Na mesa de verdade a porta USB desliga, ou \
                 alguma coisa queima.",
            ),
            Trouble::Burnt { .. } => (
                "Nothing goes through it any more, and what is in line with it stops too. Another \
                 one burns the same way, until what burned it is corrected.",
                "Não passa mais nada por essa peça, e o que está no mesmo caminho para junto. \
                 Outra no lugar queima do mesmo jeito, até você corrigir o que fez queimar.",
            ),
            Trouble::Sags { .. } => (
                "The voltage drops for everything at once: lights go dim, and the board starts \
                 over by itself.",
                "A tensão cai pra tudo ao mesmo tempo: as luzes enfraquecem e a placa reinicia \
                 sozinha.",
            ),
            Trouble::LowSags { .. } => (
                "A small regulator makes the 3.3 V of the board. Asked for more, it gets hot and \
                 the voltage drops: what is on it stops, or measures wrong.",
                "Um regulador pequeno faz os 3,3 V da placa. Se pedirem mais, ele esquenta e a \
                 tensão cai: o que está nele para, ou mede errado.",
            ),
            Trouble::LooseLegs { .. } => (
                "Current only flows around a closed circuit. With that leg loose, the part does \
                 nothing, or not what it should.",
                "A corrente só circula num circuito fechado. Com essa perna solta, a peça não faz \
                 nada, ou não faz o que devia.",
            ),
            Trouble::Unjoined => (
                "A part only does something once a wire, or another part, is on the row of each of \
                 its legs.",
                "Uma peça só faz alguma coisa quando cada perna dela tem um fio, ou outra peça, na \
                 mesma fileira.",
            ),
            Trouble::Bypassed => (
                "The current takes the wire and none of it goes through the part: it is as if it \
                 were not there.",
                "A corrente vai pelo fio e nada passa pela peça: é como se ela não estivesse ali.",
            ),
            Trouble::NoPull { .. } | Trouble::Floating { .. } => (
                "A pin that nothing holds picks up the noise around it, and goes high and low by \
                 itself: the program sees what nobody did.",
                "Um pino que nada segura capta o ruído em volta, e sobe e desce sozinho: o \
                 programa vê o que ninguém fez.",
            ),
            Trouble::Untouched => (
                "What is on a pin only works when the program sets that pin, or reads it. The \
                 number in the program may be another.",
                "O que está num pino só funciona quando o programa liga ou lê aquele pino. O \
                 número no programa pode ser outro.",
            ),
            Trouble::NothingOn => (
                "It sets, or reads, a pin that goes nowhere. The wire may be missing, or be on the \
                 pin beside it.",
                "Ele liga, ou lê, um pino que não vai a lugar nenhum. O fio pode estar faltando, \
                 ou estar no pino do lado.",
            ),
            Trouble::WireToNothing => (
                "The program uses the pin, and no part has a leg in the row its wire goes to: \
                 {ends}. The part may have been taken away, or be in the row beside.",
                "O programa usa o pino, e nenhuma peça tem perna na fileira onde o fio dele \
                 chega: {ends}. A peça pode ter sido tirada, ou estar na fileira do lado.",
            ),
            Trouble::OffBus { .. } => (
                "The board talks to a display like this by two pins only: {sda} is SDA, \
                 and {scl} is SCL.",
                "A placa só conversa com um display desses por dois pinos: o {sda} é o SDA, \
                 e o {scl} é o SCL.",
            ),
            Trouble::UnfedRail { .. } => (
                "The holes of a rail are joined to each other and to nothing else, and the rails at \
                 the top are not joined to those at the bottom.",
                "Os furos de um trilho só estão ligados entre si, e os trilhos de cima não estão \
                 ligados aos de baixo.",
            ),
        };
        (self.pick)(english, portuguese)
    }

    fn why_backwards(&self) -> &'static str {
        let own = self
            .kind
            .and_then(|kind| kind.package().words.why_backwards.as_ref());
        let [english, portuguese] = own.map_or(
            [
                "Current goes through an LED one way only: in by its +, the longer leg, and out by \
                 its -.",
                "A corrente só passa num LED em um sentido: entra pelo +, a perna mais comprida, e \
                 sai pelo -.",
            ],
            |own| [own[0].as_str(), own[1].as_str()],
        );
        (self.pick)(english, portuguese)
    }

    fn cure(&self) -> String {
        match self.trouble {
            Trouble::Short | Trouble::LowShort { .. } => self.say(
                "Take away one of the wires between them.",
                "Tire um dos fios entre os dois.",
            ),
            Trouble::ShortsWhenClosed { .. } => self.say(
                "Take one side of it to a pin, and only the other to 5V or to GND.",
                "Leve um lado dele pra um pino, e só o outro pro 5V ou pro GND.",
            ),
            Trouble::NoResistor { .. } => self.own(
                |words| words.resist_it.as_ref(),
                "Put a 220 Ω resistor in line with it, on either side.",
                "Ponha um resistor de 220 Ω no caminho dele, de um lado ou do outro.",
            ),
            Trouble::Backwards => self.own(
                |words| words.turn_it.as_ref(),
                "Turn it around: the longer leg goes to the side of 5V, or of the pin.",
                "Vire a peça: a perna mais comprida vai pro lado do 5V, ou do pino.",
            ),
            Trouble::Fight => self.say(
                "Take away the wire that joins them: each output has a row of its own.",
                "Tire o fio que junta as duas: cada saída tem a própria fileira.",
            ),
            Trouble::GeneratorFights { .. } => self.say(
                "Turn the generator off, or put it on a point nothing else drives. With 1 kΩ of \
                 output resistance it gives way to a pin.",
                "Desligue o gerador, ou coloque ele num ponto em que nada mais manda. Com 1 kΩ de \
                 resistência de saída ele cede pro pino.",
            ),
            Trouble::DrivenStraight { .. } => self.own(
                |words| words.feed_it.as_ref(),
                "Let a transistor feed it: the pin goes to its base by a 1 kΩ resistor, and the \
                 part goes between 5V and its collector.",
                "Deixe um transistor alimentar a peça: o pino vai na base dele por um resistor de \
                 1 kΩ, e a peça fica entre o 5V e o coletor.",
            ),
            Trouble::PinOver { .. } => self.say(
                "Use a larger resistor, or a transistor for what takes more.",
                "Use um resistor maior, ou um transistor pro que puxa mais que isso.",
            ),
            Trouble::ChipOver { .. } => self.say(
                "Turn fewer things on at once, use larger resistors, or let transistors feed them.",
                "Ligue menos coisas ao mesmo tempo, use resistores maiores, ou alimente por \
                 transistores.",
            ),
            Trouble::TooManyVolts { limit, .. } if limit < FIVE && self.pins.is_empty() => self
                .say(
                    "Feed it from the 3V3 of the board.",
                    "Alimente isso pelo 3V3 da placa.",
                ),
            Trouble::TooManyVolts { limit, .. } if limit < FIVE => self.say(
                "Feed what is on that pin from 3V3, if it works with that. If it does not, put \
                 1 kΩ between it and the pin, and 2 kΩ from the pin to GND: of 5 V, 3.3 V are \
                 left.",
                "Alimente o que está nesse pino pelo 3V3, se ele trabalhar com isso. Se não, ponha \
                 1 kΩ entre ele e o pino, e 2 kΩ do pino pro GND: dos 5 V sobram 3,3 V.",
            ),
            Trouble::TooManyVolts { .. } => self.say(
                "Take the + of the supply away from there: it goes only to what takes that \
                 voltage, and this goes to the 5V of the board.",
                "Tire o + da fonte dali: ele vai só no que aguenta essa tensão, e isso aqui vai \
                 no 5V da placa.",
            ),
            Trouble::NoCommonGround => self.say(
                "Take a wire from the - of {part} to a GND of the board.",
                "Leve um fio do - de {part} até um GND da placa.",
            ),
            Trouble::CrossedCoils => self.say(
                "Take the two ends of one coil to 1A and 1B, and those of the other to 2A and 2B.",
                "Leve as duas pontas de uma bobina em 1A e 1B, e as da outra em 2A e 2B.",
            ),
            Trouble::PartOver { .. } if self.feeds() => self.say(
                "Look for what takes that much on its +, or for a + joined to a -.",
                "Procure o que puxa tudo isso no + dela, ou um + junto de um -.",
            ),
            Trouble::PartOver { .. } => self.say(
                "Put a resistor on its way, or a larger one.",
                "Ponha um resistor no caminho, ou um maior.",
            ),
            Trouble::Burnt { .. } => self.own(
                |words| words.replace_it.as_ref(),
                "Put a resistor on its way, or a larger one, and then another part in its place.",
                "Ponha um resistor no caminho, ou um maior, e depois coloque outra peça no lugar.",
            ),
            Trouble::Sags { .. } => self.say(
                "Give the motors and the strips of lights a supply of their own, with its GND \
                 joined to the one of the board.",
                "Dê aos motores e às fitas de luz uma fonte só deles, com o GND dela ligado no da \
                 placa.",
            ),
            Trouble::LowSags { .. } => self.say(
                "Put a regulator of 3.3 V between 5V and what takes the most, with its GND joined \
                 to the one of the board.",
                "Ponha um regulador de 3,3 V entre o 5V e o que puxa mais, com o GND dele ligado \
                 no da placa.",
            ),
            _ => self.cure_unjoined(),
        }
    }

    /// What to do about what does nothing, or is not joined.
    fn cure_unjoined(&self) -> String {
        match self.trouble {
            Trouble::LooseLegs { .. } => self.say(
                "Put a wire, or another part, on the same row as that leg.",
                "Ponha um fio, ou outra peça, na mesma fileira dessa perna.",
            ),
            Trouble::Unjoined => self.say(
                "Take a wire from each leg to where it goes.",
                "Leve um fio de cada perna até onde ela vai.",
            ),
            Trouble::Bypassed => self.say(
                "Put its legs on rows that nothing joins.",
                "Ponha as pernas dela em fileiras que nada ligue entre si.",
            ),
            Trouble::NoPull {
                pin,
                to_ground: true,
            } => self.with(
                "Write pinMode({code}, INPUT_PULLUP) in the program, or put a 10 kΩ resistor from \
                 the pin to 5V.",
                "Escreva pinMode({code}, INPUT_PULLUP) no programa, ou ponha um resistor de 10 kΩ \
                 do pino pro 5V.",
                &[("code", &in_code(pin))],
            ),
            Trouble::NoPull { .. } => self.say(
                "Put a 10 kΩ resistor from the pin to GND.",
                "Ponha um resistor de 10 kΩ do pino pro GND.",
            ),
            Trouble::Floating { pin } => self.with(
                "Put a 10 kΩ resistor from the pin to 5V or to GND, or write \
                 pinMode({code}, INPUT_PULLUP) in the program.",
                "Ponha um resistor de 10 kΩ do pino pro 5V ou pro GND, ou escreva \
                 pinMode({code}, INPUT_PULLUP) no programa.",
                &[("code", &in_code(pin))],
            ),
            Trouble::Untouched => self.say(
                "Move the wire to the pin the program uses, or change the number in the program.",
                "Mude o fio pro pino que o programa usa, ou troque o número no programa.",
            ),
            Trouble::NothingOn => self.say(
                "Take a wire from the pin to what it is for, or leave it, if nothing is missing.",
                "Leve um fio do pino até a peça dele, ou deixe assim, se não falta nada.",
            ),
            Trouble::WireToNothing => self.say(
                "Put the part back in that row, or take the wire to where the part is. If nothing \
                 is missing, the wire can go.",
                "Ponha a peça de volta nessa fileira, ou leve o fio até onde ela está. Se não falta \
                 nada, o fio pode sair.",
            ),
            Trouble::OffBus { .. } => self.say(
                "Take SDA to {sda}, and SCL to {scl}.",
                "Leve o SDA pro {sda}, e o SCL pro {scl}.",
            ),
            Trouble::UnfedRail { plus: true } => self.say(
                "Take a wire from the 5V of the board to that rail.",
                "Leve um fio do 5V da placa até esse trilho.",
            ),
            _ => self.say(
                "Take a wire from a GND of the board to that rail.",
                "Leve um fio de um GND da placa até esse trilho.",
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_go_where_their_names_are_and_what_a_person_wrote_is_left_alone() {
        let with = [("part", "a {pin}"), ("pin", "D2")];
        assert_eq!(fill("{part} is on {pin}.", &with), "a {pin} is on D2.");
        assert_eq!(fill("no {name}, no {", &with), "no name, no ");
    }

    #[test]
    fn names_are_listed_as_they_are_said() {
        let english: Pick = |english, _| english;
        let names = |all: &[&str]| -> Vec<String> { all.iter().map(ToString::to_string).collect() };
        assert_eq!(listed(&names(&[]), english), "");
        assert_eq!(listed(&names(&["R1"]), english), "R1");
        assert_eq!(
            listed(&names(&["R1", "R2", "D1"]), english),
            "R1, R2 and D1"
        );
    }

    #[test]
    fn whatever_is_wrong_is_said_whole_in_both_languages() {
        let (pin, most) = (Terminal::Analog(0), Some(0.107));
        let troubles = [
            Trouble::Short,
            Trouble::LowShort {
                to: Terminal::Ground,
            },
            Trouble::LowShort { to: Terminal::Five },
            Trouble::ShortsWhenClosed { most: None },
            Trouble::ShortsWhenClosed { most },
            Trouble::NoResistor { most: None },
            Trouble::NoResistor { most },
            Trouble::Backwards,
            Trouble::Fight,
            Trouble::DrivenStraight { pin, most: None },
            Trouble::DrivenStraight { pin, most },
            Trouble::PinOver { pin, most: 0.107 },
            Trouble::ChipOver { most: 0.25 },
            Trouble::PartOver {
                most: 0.107,
                limit: Some(0.03),
            },
            Trouble::PartOver {
                most: 0.7,
                limit: None,
            },
            Trouble::Burnt {
                most,
                reversed: None,
            },
            Trouble::Burnt {
                most: None,
                reversed: Some(5.0),
            },
            Trouble::Burnt {
                most: None,
                reversed: None,
            },
            Trouble::Sags { most: 0.7 },
            Trouble::LowSags {
                most: 0.08,
                limit: 0.05,
            },
            Trouble::LooseLegs { legs: 0b11 },
            Trouble::LooseLegs { legs: 0b01 },
            Trouble::Unjoined,
            Trouble::Bypassed,
            Trouble::NoPull {
                pin,
                to_ground: true,
            },
            Trouble::NoPull {
                pin,
                to_ground: false,
            },
            Trouble::Floating { pin },
            Trouble::Untouched,
            Trouble::TooManyVolts {
                most: 12.0,
                limit: 5.5,
            },
            Trouble::TooManyVolts {
                most: 5.0,
                limit: 3.6,
            },
            Trouble::NoCommonGround,
            Trouble::CrossedCoils,
            Trouble::NothingOn,
            Trouble::WireToNothing,
            Trouble::OffBus { is_swapped: true },
            Trouble::OffBus { is_swapped: false },
            Trouble::UnfedRail { plus: true },
            Trouble::UnfedRail { plus: false },
            Trouble::GeneratorFights {
                generator: 0,
                other: None,
            },
        ];
        let english: Pick = |english, _| english;
        let portuguese: Pick = |_, portuguese| portuguese;
        let mut project = Project::empty("Test", "test.hex");
        for (n, kind) in crate::kind::every().into_iter().enumerate() {
            project.parts = vec![Part {
                id: format!("X{n}"),
                kind,
                legs: Vec::new(),
                stand: None,
                turn: 0,
                name: None,
                locked: false,
                notes: Vec::new(),
            }];
            for trouble in troubles {
                let finding = Finding {
                    trouble,
                    severity: super::super::Severity::Breaks,
                    parts: vec![0],
                    wires: Vec::new(),
                    at: vec![pin],
                };
                let [said, dito] =
                    [english, portuguese].map(|pick| finding.words(&project, pick, Part::called));
                assert_ne!(said, dito);
                for told in [
                    said.what, said.why, said.cure, dito.what, dito.why, dito.cure,
                ] {
                    assert!(told.ends_with('.'), "{told}");
                    assert!(!told.contains(['{', '}']), "{told}");
                    assert!(!told.contains("  "), "{told}");
                }
            }
        }
    }
}
