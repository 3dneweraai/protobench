//! What is wrong, in words for who has the table in front of them: what to
//! look at, and where it should be.

use protobench_project::{Kind, Part, Pick, Project, Terminal};

use crate::{Failure, Fault, Left, Refusal};

fn fill(text: &str, with: &[(&str, &str)]) -> String {
    let put =
        |text: String, (name, value): &(&str, &str)| text.replace(&format!("{{{name}}}"), value);
    with.iter().fold(text.to_owned(), put)
}

/// Names one after the other, as they are said: `R1, R2 and D1`.
fn listed(names: &[String], pick: Pick) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [all @ .., last] => format!("{} {} {last}", all.join(", "), pick("and", "e")),
    }
}

/// A leg as a person tells it from the others.
fn leg_of(kind: Kind, leg: usize, pick: Pick) -> String {
    match (kind, leg) {
        (Kind::Led { .. }, 0) => pick("The long leg", "A perna comprida").to_owned(),
        (Kind::Led { .. }, _) => pick("The short leg", "A perna curta").to_owned(),
        (Kind::Diode, 0) => pick("The leg with no band", "A perna sem a faixa").to_owned(),
        (Kind::Diode, _) => pick("The leg by the band", "A perna do lado da faixa").to_owned(),
        _ => match kind.legs().get(leg) {
            Some(name) if !name.is_empty() => {
                pick("The {leg} leg", "A perna {leg}").replace("{leg}", name)
            }
            _ => pick("A leg", "Uma perna").to_owned(),
        },
    }
}

impl Fault {
    /// What to look at, in the words that `pick` chooses, each part called as
    /// `name` calls it.
    pub fn words(&self, project: &Project, pick: Pick, name: impl Fn(&Part) -> &str) -> String {
        let say =
            |english, portuguese, with: &[(&str, &str)]| fill(pick(english, portuguese), with);
        let part = self.part().and_then(|part| project.parts.get(part));
        let wire = self.wire().and_then(|wire| project.wires.get(wire));
        let called = part.map(&name).unwrap_or_default();
        let kind = part.map(|part| part.kind);
        let place = |leg: usize| {
            let at = part.and_then(|part| part.legs.get(leg));
            at.map(Terminal::to_string).unwrap_or_default()
        };
        let (from, to) = wire.map_or_else(Default::default, |wire| {
            (wire.from.to_string(), wire.to.to_string())
        });
        match self {
            Self::Backwards { .. } => match kind {
                Some(Kind::Led { .. }) => say(
                    "{part} is the wrong way round: its long leg goes in {at}.",
                    "{part} está ao contrário: a perna comprida vai em {at}.",
                    &[("part", called), ("at", &place(0))],
                ),
                Some(Kind::Diode) => say(
                    "{part} is the wrong way round: the leg by the band goes in {at}.",
                    "{part} está ao contrário: a perna do lado da faixa vai em {at}.",
                    &[("part", called), ("at", &place(1))],
                ),
                _ => say(
                    "{part} is the wrong way round: turn it by half a turn, with its first leg in \
                     {at}.",
                    "{part} está ao contrário: gire meia volta, com a primeira perna em {at}.",
                    &[("part", called), ("at", &place(0))],
                ),
            },
            Self::Leg { leg, to, .. } => {
                let which = kind.map(|kind| leg_of(kind, *leg, pick));
                say(
                    "{leg} of {part} goes in {at}, and seems to be in {there}.",
                    "{leg} de {part} vai em {at}, e parece estar em {there}.",
                    &[
                        ("leg", &which.unwrap_or_default()),
                        ("part", called),
                        ("at", &place(*leg)),
                        ("there", &to.to_string()),
                    ],
                )
            }
            Self::NoWire { .. } => say(
                "The wire from {from} to {to} is missing, or does not touch.",
                "O fio de {from} para {to} está faltando, ou com mau contato.",
                &[("from", &from), ("to", &to)],
            ),
            Self::End {
                is_to, to: there, ..
            } => {
                let (other, at) = if *is_to { (&from, &to) } else { (&to, &from) };
                say(
                    "The wire that comes from {other} goes in {at}, and seems to be in {there}.",
                    "O fio que vem de {other} vai em {at}, e parece estar em {there}.",
                    &[("other", other), ("at", at), ("there", &there.to_string())],
                )
            }
            Self::Missing { .. } => {
                let legs = part.map(|part| part.legs.iter().map(Terminal::to_string).collect());
                let legs: Vec<String> = legs.unwrap_or_default();
                say(
                    "{part} is missing, burnt, or does not touch: its legs go in {legs}.",
                    "{part} está faltando, queimado ou com mau contato: as pernas vão em {legs}.",
                    &[("part", called), ("legs", &listed(&legs, pick))],
                )
            }
            Self::Bridge { one, other } => say(
                "{one} and {other} are joined, and should not be: see that no bare legs touch.",
                "{one} e {other} estão ligados, e não deviam: veja se há pernas se encostando.",
                &[("one", &one.to_string()), ("other", &other.to_string())],
            ),
        }
    }
}

impl Refusal {
    /// Why there is no test, and what to do.
    pub fn words(&self, project: &Project, pick: Pick, name: impl Fn(&Part) -> &str) -> String {
        match self {
            Self::Short => pick(
                "The project joins 5V straight to GND. Undo that before it goes to a real board.",
                "O projeto liga o 5V direto no GND. Desfaça isso antes de ir para uma placa de \
                 verdade.",
            )
            .to_owned(),
            Self::Cable(parts) => {
                let parts = parts.iter().filter_map(|n| project.parts.get(*n));
                let parts: Vec<String> = parts.map(|part| name(part).to_owned()).collect();
                let text = pick(
                    "Pins 0 and 1 carry the talk with the board, and there is something on them. \
                     Move it to other pins to test the wiring.",
                    "Os pinos 0 e 1 levam a conversa com a placa, e há algo neles. Passe para \
                     outros pinos para testar a montagem.",
                );
                if parts.is_empty() {
                    text.to_owned()
                } else {
                    format!("{text} ({})", listed(&parts, pick))
                }
            }
            Self::Unsound(why) => why.clone(),
        }
    }
}

impl Left {
    /// Why a pin is only half tested.
    pub fn words(self, pick: Pick) -> &'static str {
        match self {
            Self::Five => pick(
                "5V gets to it with no resistor on the way: held low, it would take too much.",
                "O 5V chega nele sem um resistor no caminho: em nível baixo, passaria corrente \
                 demais.",
            ),
            Self::Pushed => pick(
                "A part drives it: held low, the two would push against each other.",
                "Um componente comanda este pino: em nível baixo, um brigaria com o outro.",
            ),
        }
    }
}

impl Failure {
    /// What stopped the test, and what to do.
    pub fn words(self, pick: Pick) -> &'static str {
        match self {
            Self::Lost => pick(
                "The board was unplugged. Plug it in and test again.",
                "A placa foi desconectada. Plugue e teste de novo.",
            ),
            Self::Silent => pick(
                "The board stopped answering. If its light is off or something is hot, unplug it \
                 now and look for a short. If not, test again.",
                "A placa parou de responder. Se a luz dela apagou ou algo está quente, desplugue \
                 agora e procure um curto. Se não, teste de novo.",
            ),
            Self::Garbled => pick(
                "What the board says comes garbled. See that nothing is on pins 0 and 1, and that \
                 the cable is firm.",
                "O que a placa diz chega embaralhado. Veja se não há nada nos pinos 0 e 1 e se o \
                 cabo está firme.",
            ),
        }
    }
}
