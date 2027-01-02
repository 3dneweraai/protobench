//! Each step of the chain, told to whoever built the circuit.

use protobench_library::Words;

use super::{Answer, Check, Proof, State, Step, Wish};
use crate::{
    Deed, Kind, Part, Pick, Project, Talk, Terminal,
    findings::words::{fill, listed},
    nominal, quantity,
};

/// A step in words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Told {
    /// What was found.
    pub what: String,
    /// What was measured, or read from the chip, that tells.
    pub proof: Option<String>,
    /// What to do, when it did not pass.
    pub cure: Option<String>,
}

impl Wish {
    /// What is expected, in one sentence.
    pub fn words(&self, project: &Project, pick: Pick, name: impl Fn(&Part) -> &str) -> String {
        let called = |part: usize| project.parts.get(part).map_or("", &name);
        let deed = self.deed.name(pick);
        let part = called(self.part);
        match self.when {
            Some(when) => fill(
                pick("{part} {deed} with {when}.", "{part} {deed} com {when}."),
                &[("part", part), ("deed", deed), ("when", called(when))],
            ),
            None => format!("{part} {deed}."),
        }
    }
}

impl Answer {
    /// How it ended, in one sentence.
    pub fn words(&self, pick: Pick) -> &'static str {
        match self.stop().map(|step| step.state) {
            None | Some(State::Passed) => pick(
                "Everything it needs is there, and it works.",
                "Tem tudo de que precisa, e funciona.",
            ),
            Some(State::Broken) => pick("This is where it stops.", "É aqui que para."),
            Some(State::Untried) => pick(
                "So far all is well: what is missing is trying it.",
                "Até aqui tudo certo: falta testar.",
            ),
        }
    }
}

impl Proof {
    /// It as it is written beside a step.
    pub fn words(&self) -> String {
        match self {
            Self::Volts(volts) => quantity(*volts, "V"),
            Self::Amps(amps) => quantity(*amps, "A"),
            Self::Hertz(hertz) => quantity(*hertz, "Hz"),
            Self::Seconds(seconds) => quantity(*seconds, "s"),
            Self::Direction { pin, is_output } => {
                let (port, bit) = match pin {
                    Terminal::Digital(n @ 0..8) => ('D', *n),
                    Terminal::Digital(n) => ('B', n.saturating_sub(8)),
                    Terminal::Analog(n @ 0..6) => ('C', *n),
                    _ => return pin.to_string(),
                };
                format!("DD{port}{bit} = {}", u8::from(*is_output))
            }
            Self::Count(count) => count.to_string(),
            Self::Share(share) => format!("{:.0}%", share * 100.0),
            Self::Degrees(degrees) => format!("{degrees:.0}°"),
            Self::Text(text) => format!("“{text}”"),
        }
    }
}

/// What a part says of itself.
fn own(
    kind: Option<Kind>,
    of: impl Fn(&'static Words) -> Option<&'static [String; 2]>,
) -> Option<(&'static str, &'static str)> {
    let [english, portuguese] = of(&kind?.package().words)?;
    Some((english.as_str(), portuguese.as_str()))
}

fn is_contact(kind: Option<Kind>) -> bool {
    kind.is_some_and(|kind| kind.package().is_contact())
}

/// The English and the Portuguese of something.
type Both = (&'static str, &'static str);

/// Whether it opens by the voltage of a gate, and not by what a base takes.
fn by_gate(kind: Option<Kind>) -> bool {
    kind.is_some_and(|kind| kind.package().gate().is_some())
}

impl Step {
    /// What was found, in the words that `pick` chooses, each part called as
    /// `name` calls it.
    pub fn words(&self, project: &Project, pick: Pick, name: impl Fn(&Part) -> &str) -> Told {
        let parts: Vec<&Part> = self
            .parts
            .iter()
            .filter_map(|part| project.parts.get(*part))
            .collect();
        let kind = parts.first().map(|part| part.kind);
        let names: Vec<String> = parts.iter().map(|part| name(part).to_owned()).collect();
        let part = names.first().cloned().unwrap_or_default();
        let others = listed(names.get(1..).unwrap_or_default(), pick);
        let leg = match self.check {
            Check::OneOnPin(some) => {
                let names = kind.map(Kind::legs).unwrap_or_default();
                let some: Vec<&str> = some.iter().filter_map(|n| names.get(*n).copied()).collect();
                some.join(pick(" or ", " ou "))
            }
            _ => self.leg_name(kind, pick),
        };
        let at = self
            .at
            .first()
            .map_or_else(String::new, Terminal::to_string);
        let last = self.at.last().map_or_else(String::new, Terminal::to_string);
        let stray = self
            .stray
            .map_or(String::new(), |stray| stray.pin.to_string());
        let hole = self.stray.and_then(|stray| stray.hole);
        let hole = hole.map_or(String::new(), |hole| hole.to_string());
        let least = match self.check {
            Check::Carries { least } => nominal(least, "A"),
            Check::Powered { least } => nominal(least, "V"),
            _ => String::new(),
        };
        let [sda, scl] = project.board.two_wire().map(|at| at.to_string());
        let analog = project.board.last_analog().to_string();
        let with = [
            ("sda", sda.as_str()),
            ("scl", scl.as_str()),
            ("analog", analog.as_str()),
            ("part", part.as_str()),
            ("others", others.as_str()),
            ("leg", leg.as_str()),
            ("pin", at.as_str()),
            ("last", last.as_str()),
            ("stray", stray.as_str()),
            ("hole", hole.as_str()),
            ("least", least.as_str()),
        ];
        let say = |(english, portuguese): Both| fill(pick(english, portuguese), &with);

        if self.state == State::Passed {
            return Told {
                what: say(self.passed(kind, !others.is_empty())),
                proof: self.proof.as_ref().map(Proof::words),
                cure: None,
            };
        }
        // What the checker knows of it is told in its words.
        let known = self.finding.as_ref();
        if let Some(words) = known.map(|finding| finding.words(project, pick, &name)) {
            return Told {
                what: words.what,
                proof: self.proof.as_ref().map(Proof::words),
                cure: Some(words.cure),
            };
        }
        let mut what = say(self.broken(kind));
        let hint = match self.stray {
            Some(stray) if stray.hole.is_some() => Some((
                "The program uses {stray}, which goes to {hole}, where nothing else is.",
                "O programa usa o {stray}, que vai até {hole}, onde não tem mais nada.",
            )),
            Some(_) => Some((
                "The program uses {stray}, and nothing is on it.",
                "O programa usa o {stray}, e não tem nada ligado nele.",
            )),
            None => None,
        };
        if let Some(hint) = hint {
            what = format!("{what} {}", say(hint));
        }
        Told {
            what,
            proof: self.proof.as_ref().map(Proof::words),
            cure: Some(say(self.cure(kind))),
        }
    }

    /// What the leg it is about is called: by its name, or by where it is.
    fn leg_name(&self, kind: Option<Kind>, pick: Pick) -> String {
        let names = kind.map(Kind::legs).unwrap_or_default();
        let name = self.leg.and_then(|leg| names.get(leg)).copied();
        match (name, self.at.last()) {
            (Some(name), _) if !name.is_empty() => name.to_owned(),
            (_, Some(Terminal::Loose(_)) | None) => pick("one leg", "uma perna").to_owned(),
            (_, Some(at)) => {
                let leg = at.to_string();
                fill(pick("the leg in {at}", "a perna em {at}"), &[("at", &leg)])
            }
        }
    }

    fn passed(&self, kind: Option<Kind>, has_others: bool) -> Both {
        match self.check {
            Check::Supply => ("5V and GND are apart.", "O 5V e o GND estão separados."),
            Check::Whole => ("{part} did not burn.", "{part} não queimou."),
            Check::Joined => (
                "The legs of {part} are joined to something.",
                "As pernas de {part} estão ligadas em alguma coisa.",
            ),
            Check::Faces => (
                "{part} is the right way around.",
                "{part} está do lado certo.",
            ),
            Check::Fed if has_others => (
                "{pin} feeds {part} ({leg}), through {others}.",
                "O {pin} alimenta {part} ({leg}), passando por {others}.",
            ),
            Check::Fed => (
                "{pin} feeds {part} ({leg}).",
                "O {pin} alimenta {part} ({leg}).",
            ),
            Check::Returns if has_others => (
                "From {part} ({leg}) it goes on to {pin}, through {others}.",
                "De {part} ({leg}) segue até o {pin}, passando por {others}.",
            ),
            Check::Returns => (
                "From {part} ({leg}) it goes on to {pin}.",
                "De {part} ({leg}) segue até o {pin}.",
            ),
            Check::Powered { .. } => (
                "{part} gets the voltage it works from.",
                "{part} recebe a tensão de que precisa.",
            ),
            Check::OnPin | Check::OneOnPin(_) => (
                "{part} ({leg}) is on pin {pin}.",
                "{part} ({leg}) está no pino {pin}.",
            ),
            Check::Crossed => (
                "Each leg of {part} is on its own pin.",
                "Cada perna de {part} está no seu pino.",
            ),
            Check::OnBus => (
                "{part} is on the two pins of I²C.",
                "{part} está nos dois pinos do I²C.",
            ),
            Check::Output => (
                "The program made {pin} an output.",
                "O programa fez do {pin} uma saída.",
            ),
            Check::High if self.leg.is_some() => (
                "{part} ({leg}) went high.",
                "{part} ({leg}) foi pro nível alto.",
            ),
            Check::High => ("{pin} went high.", "O {pin} foi pro nível alto."),
            Check::Low if self.leg.is_some() => (
                "{part} ({leg}) went low.",
                "{part} ({leg}) foi pro nível baixo.",
            ),
            Check::Low => ("{pin} went low.", "O {pin} foi pro nível baixo."),
            Check::Closes => ("{part} closed.", "{part} fechou."),
            Check::Opens if by_gate(kind) => (
                "{part} opened: its gate went far enough over its source.",
                "{part} abriu passagem: a porta subiu o bastante acima da fonte.",
            ),
            Check::Opens => (
                "{part} opened: its base was fed.",
                "{part} abriu passagem: a base recebeu corrente.",
            ),
            Check::Carries { .. } => (
                "Enough current goes through {part}.",
                "Passa corrente suficiente por {part}.",
            ),
            Check::Within => (
                "{part} takes no more than it stands.",
                "{part} não puxa mais do que aguenta.",
            ),
            Check::Visible => (
                "{part} goes on and off, and it can be seen.",
                "{part} acende e apaga, e dá pra ver.",
            ),
            Check::Told(Talk::Bits) => (
                "The program sends data to {part} on {pin}.",
                "O programa manda dados pra {part} pelo {pin}.",
            ),
            Check::Told(Talk::Place) => (
                "{pin} sends {part} pulses that say where to go.",
                "O {pin} manda pra {part} pulsos que dizem aonde ir.",
            ),
            Check::Told(Talk::Trigger | Talk::Question) => (
                "The program asks {part} for an answer on {pin}.",
                "O programa pede uma resposta a {part} pelo {pin}.",
            ),
            Check::Answers => ("{part} answers.", "{part} responde."),
            Check::Divides { .. } => (
                "What {part} feels changes the voltage on {pin}.",
                "O que {part} sente muda a tensão no {pin}.",
            ),
            Check::Measures => (
                "{pin} can measure a voltage.",
                "O {pin} consegue medir uma tensão.",
            ),
            Check::Reads => ("The program reads {pin}.", "O programa lê o {pin}."),
            Check::Held => (
                "Something holds {pin} while nobody else does.",
                "Alguma coisa segura o {pin} quando mais ninguém segura.",
            ),
            Check::Tried => ("{part} was used.", "{part} foi usado."),
            Check::Changes => ("{pin} changed with it.", "O {pin} mudou junto."),
            Check::Does(deed) => match (deed, own(kind, |words| words.does_it.as_ref())) {
                (_, Some(own)) => own,
                (Deed::Lights, _) => (
                    "This many of its lights are on.",
                    "Tantas luzes dela estão acesas.",
                ),
                (Deed::Sounds, _) => ("{part} makes a note.", "{part} faz uma nota."),
                (Deed::Turns, _) => ("{part} turns.", "{part} gira."),
                (Deed::Pulls, _) => ("{part} switched over.", "{part} armou."),
                (Deed::Shows, _) => (
                    "Something is written on {part}.",
                    "Tem algo escrito em {part}.",
                ),
                (Deed::Charges, _) => ("{part} holds a charge.", "{part} está carregado."),
                (Deed::Outputs, _) => (
                    "This many outputs of {part} went high.",
                    "Tantas saídas de {part} foram pro nível alto.",
                ),
                (Deed::Blinks | Deed::IsHeard | Deed::LetsThrough, _) => {
                    ("{part} does it.", "{part} faz isso.")
                }
            },
            Check::Reacts => (
                "{part} does something else with {others}.",
                "{part} muda com {others}.",
            ),
        }
    }

    fn broken(&self, kind: Option<Kind>) -> Both {
        match self.check {
            Check::Supply => (
                "5V is joined straight to GND.",
                "O 5V está ligado direto no GND.",
            ),
            Check::Whole => (
                "{part} burned, and lets nothing through any more.",
                "{part} queimou, e não deixa passar mais nada.",
            ),
            Check::Joined => (
                "A leg of {part} is joined to nothing.",
                "Uma perna de {part} não está ligada em nada.",
            ),
            Check::Faces => (
                "{part} is the wrong way around: its + is on the side of GND.",
                "{part} está ao contrário: o + está do lado do GND.",
            ),
            Check::Fed => (
                "Nothing feeds {part} ({leg}): no pin and no 5V reaches it.",
                "Nada alimenta {part} ({leg}): nenhum pino nem o 5V chega ali.",
            ),
            Check::Returns if is_contact(kind) => (
                "The other side of {part} ({leg}) goes nowhere: the pin sees no change when it \
                 closes.",
                "O outro lado de {part} ({leg}) não vai a lugar nenhum: o pino não vê diferença \
                 quando ele fecha.",
            ),
            Check::Returns => (
                "The current has no way back to GND from {part} ({leg}).",
                "A corrente não tem por onde voltar pro GND a partir de {part} ({leg}).",
            ),
            Check::Powered { .. } => (
                "{part} works from {least}, and gets less.",
                "{part} precisa de {least}, e recebe menos.",
            ),
            Check::OnPin => (
                "{part} ({leg}) is not on any pin of the board.",
                "{part} ({leg}) não está em nenhum pino da placa.",
            ),
            Check::OneOnPin(_) => (
                "No pin of the board is on {leg} of {part}.",
                "Nenhum pino da placa está em {leg} de {part}.",
            ),
            Check::Crossed => (
                "TRIG and ECHO of {part} are swapped: the program asks on {last}, where it \
                 answers.",
                "O TRIG e o ECHO de {part} estão trocados: o programa pergunta pelo {last}, onde \
                 ele responde.",
            ),
            Check::OnBus => (
                "{part} is not on the two pins of I²C.",
                "{part} não está nos dois pinos do I²C.",
            ),
            Check::Output => (
                "The program never made {pin} an output.",
                "O programa nunca fez do {pin} uma saída.",
            ),
            Check::High if self.leg.is_some() => (
                "{part} ({leg}) stays low.",
                "{part} ({leg}) fica no nível baixo.",
            ),
            Check::High => (
                "The program did not set {pin} high.",
                "O programa não pôs o {pin} no nível alto.",
            ),
            Check::Low if self.leg.is_some() => (
                "{part} ({leg}) stays high.",
                "{part} ({leg}) fica no nível alto.",
            ),
            Check::Low => (
                "The program did not set {pin} low, where the current would go.",
                "O programa não pôs o {pin} no nível baixo, por onde a corrente sairia.",
            ),
            Check::Closes if self.state == State::Untried => (
                "{part} is on the way, and it is open.",
                "{part} está no caminho, e está aberto.",
            ),
            Check::Closes => (
                "The contact of {part} on the way does not close.",
                "O contato de {part} que está no caminho não fecha.",
            ),
            Check::Opens if by_gate(kind) => (
                "{part} does not open: its gate does not get high enough over its source.",
                "{part} não abre passagem: a porta não sobe o bastante acima da fonte.",
            ),
            Check::Opens => (
                "{part} does not open: nothing goes into its base.",
                "{part} não abre passagem: não entra corrente na base.",
            ),
            Check::Carries { .. } => (
                "{part} needs {least}, and less than that goes through it.",
                "{part} precisa de {least}, e passa menos que isso.",
            ),
            Check::Within => (
                "More goes through {part} than it stands.",
                "Passa por {part} mais do que ele aguenta.",
            ),
            Check::Visible if self.proof.is_some() => (
                "{part} goes on and off too fast to be seen.",
                "{part} acende e apaga rápido demais pra dar pra ver.",
            ),
            Check::Visible => (
                "{part} stays lit, and never goes out.",
                "{part} fica aceso, e não apaga nunca.",
            ),
            Check::Told(Talk::Bits) => (
                "The program sends nothing to {part}: {pin} does not move.",
                "O programa não manda nada pra {part}: o {pin} não se mexe.",
            ),
            Check::Told(Talk::Place) => (
                "{pin} does not send {part} the pulses it follows, of 0.5 to 2.5 ms.",
                "O {pin} não manda pra {part} os pulsos que ele segue, de 0,5 a 2,5 ms.",
            ),
            Check::Told(Talk::Trigger) => (
                "The program does not ask {part}: that is a pulse of 10 µs on {pin}.",
                "O programa não pergunta nada a {part}: isso é um pulso de 10 µs no {pin}.",
            ),
            Check::Told(Talk::Question) => (
                "The program did not ask {part} as it wants to be asked, on {pin}.",
                "O programa não perguntou a {part} do jeito que ele entende, no {pin}.",
            ),
            Check::Answers => ("{part} does not answer.", "{part} não responde."),
            Check::Divides { to_ground: true } => (
                "Nothing takes {pin} to GND, so what it reads does not change with {part}.",
                "Nada leva o {pin} até o GND, então o que ele lê não muda com {part}.",
            ),
            Check::Divides { to_ground: false } => (
                "Nothing takes {pin} to 5V, so what it reads does not change with {part}.",
                "Nada leva o {pin} até o 5V, então o que ele lê não muda com {part}.",
            ),
            Check::Measures => (
                "{pin} only tells high from low, and does not measure.",
                "O {pin} só sabe se está alto ou baixo, e não mede.",
            ),
            Check::Reads => (
                "The program does not read {pin}.",
                "O programa não lê o {pin}.",
            ),
            Check::Held => (
                "Nothing holds {pin} high while nobody talks.",
                "Nada segura o {pin} no nível alto enquanto ninguém fala.",
            ),
            Check::Tried => own(kind, |words| words.untried.as_ref())
                .unwrap_or(("Nobody pressed {part}.", "Ninguém apertou {part}.")),
            Check::Changes => (
                "The pin reads the same with {part} closed or open.",
                "O pino lê a mesma coisa com {part} fechado ou aberto.",
            ),
            Check::Does(deed) => match deed {
                Deed::Lights | Deed::Blinks => (
                    "The program told {part} to stay dark.",
                    "O programa mandou {part} ficar apagada.",
                ),
                Deed::Sounds if self.proof.is_some() => (
                    "What {part} gets goes up and down at a pace that is not heard.",
                    "O que chega em {part} sobe e desce num ritmo que não se ouve.",
                ),
                Deed::Sounds => (
                    "What {part} gets does not go up and down, and makes no note.",
                    "O que chega em {part} não sobe nem desce, e não faz nota.",
                ),
                Deed::Pulls => (
                    "{part} gets too little to switch over: it takes 3.5 V.",
                    "{part} recebe pouco pra armar: precisa de 3,5 V.",
                ),
                Deed::Shows => (
                    "The program talks on the bus, and nothing was written on {part}.",
                    "O programa fala no barramento, e nada foi escrito em {part}.",
                ),
                Deed::Outputs => (
                    "All that was sent to {part} was zeros: no output went high.",
                    "Só foram mandados zeros pra {part}: nenhuma saída foi pro nível alto.",
                ),
                Deed::Charges => ("{part} stays empty.", "{part} continua vazio."),
                // What goes where it is told, and is somewhere else.
                Deed::Turns if matches!(self.proof, Some(Proof::Degrees(_))) => (
                    "{part} did not take the steps the program told it to.",
                    "{part} não deu os passos que o programa mandou.",
                ),
                Deed::Turns | Deed::IsHeard | Deed::LetsThrough => {
                    ("{part} does not do it.", "{part} não faz isso.")
                }
            },
            Check::Reacts if self.state == State::Untried => (
                "{others} was too brief to tell whether {part} changes with it.",
                "{others} durou pouco pra saber se {part} muda junto.",
            ),
            Check::Reacts => (
                "{part} does the same with {others} closed or open.",
                "{part} faz a mesma coisa com {others} fechado ou aberto.",
            ),
        }
    }

    fn cure(&self, kind: Option<Kind>) -> Both {
        match self.check {
            Check::Supply => (
                "Take away the wire that joins them.",
                "Tire o fio que liga os dois.",
            ),
            Check::Whole => (
                "Correct what burned it, and put another in its place.",
                "Corrija o que fez queimar e coloque outra peça no lugar.",
            ),
            Check::Joined => (
                "Take a wire from it to where it goes.",
                "Leve um fio dela até onde ela vai.",
            ),
            Check::Faces => (
                "Turn it around, or swap its two wires.",
                "Vire a peça, ou troque os dois fios dela.",
            ),
            Check::Fed | Check::Output | Check::Reads if self.stray.is_some() => (
                "Move the wire, or change the number of the pin in the program.",
                "Mude o fio de lugar, ou troque o número do pino no programa.",
            ),
            Check::Fed => (
                "Take a wire to the same row of that leg, from a pin or from 5V.",
                "Leve um fio de um pino, ou do 5V, até a mesma fileira dessa perna.",
            ),
            Check::Returns => (
                "Take a wire from the same row of that leg to GND.",
                "Leve um fio da mesma fileira dessa perna até o GND.",
            ),
            Check::Powered { .. } => (
                "Take its VCC to 5V and its GND to GND, each by its own wire.",
                "Leve o VCC dele pro 5V e o GND pro GND, cada um com o seu fio.",
            ),
            Check::OnPin => (
                "Take a wire from the same row of that leg to a pin of the board.",
                "Leve um fio da mesma fileira dessa perna até um pino da placa.",
            ),
            Check::OneOnPin(_) => (
                "Take a wire from {leg}, whichever the program uses, to a pin of the board.",
                "Leve um fio de {leg}, o que o programa usar, até um pino da placa.",
            ),
            Check::Crossed => (
                "Swap the two wires, or the two numbers in the program.",
                "Troque os dois fios, ou os dois números no programa.",
            ),
            Check::OnBus => (
                "Take SDA to {sda} and SCL to {scl}.",
                "Leve o SDA pro {sda} e o SCL pro {scl}.",
            ),
            Check::Output => (
                "Add pinMode with OUTPUT for that pin, in setup().",
                "Ponha um pinMode com OUTPUT pra esse pino, no setup().",
            ),
            Check::High if self.leg.is_some() => (
                "Take that leg to 5V, or set what drives it high.",
                "Leve essa perna pro 5V, ou ponha no nível alto o que manda nela.",
            ),
            Check::Low if self.leg.is_some() => (
                "Take that leg to GND, or set what drives it low.",
                "Leve essa perna pro GND, ou ponha no nível baixo o que manda nela.",
            ),
            Check::High | Check::Low => (
                "See whether the program gets to the line that sets it, and whether what it waits \
                 for happened.",
                "Veja se o programa chega na linha que muda esse pino, e se o que ele espera \
                 aconteceu.",
            ),
            Check::Closes if self.state == State::Untried => (
                "Close it with everything running, and look again.",
                "Feche com tudo rodando, e olhe de novo.",
            ),
            Check::Closes => (
                "Use its other contact, or change when the coil is fed.",
                "Use o outro contato, ou mude quando a bobina recebe corrente.",
            ),
            Check::Opens if by_gate(kind) => (
                "Take the pin straight to its gate, G, and its source, S, to GND. If it is so \
                 already, it asks for more volts than the pin gives: use one of logic level.",
                "Leve o pino direto até a porta, G, e a fonte, S, até o GND. Se já está assim, \
                 ele pede mais volts do que o pino dá: use um de nível lógico.",
            ),
            Check::Opens => (
                "Take the pin to its base, B, by a resistor of 1 kΩ, and its emitter, E, to GND.",
                "Leve o pino até a base, B, por um resistor de 1 kΩ, e o emissor, E, até o GND.",
            ),
            Check::Carries { .. } => (
                "Use a smaller resistor on its way, and see whether other parts in line take the \
                 voltage.",
                "Use um resistor menor no caminho, e veja se outras peças em série ficam com a \
                 tensão.",
            ),
            Check::Within => (
                "Put a resistor on its way, or a transistor to feed it.",
                "Ponha um resistor no caminho, ou um transistor pra alimentar.",
            ),
            Check::Visible if self.proof.is_some() => (
                "Wait longer between on and off: delay(500) is half a second.",
                "Espere mais entre ligar e desligar: delay(500) é meio segundo.",
            ),
            Check::Visible => (
                "Set the pin low too, and wait there as well.",
                "Ponha o pino no nível baixo também, e espere ali também.",
            ),
            Check::Told(Talk::Place) => (
                "Use the Servo library, with attach() on that pin and then write().",
                "Use a biblioteca Servo, com attach() nesse pino e depois write().",
            ),
            Check::Told(Talk::Trigger) => (
                "Set TRIG high for 10 µs, and then low, before each measure.",
                "Ponha o TRIG no nível alto por 10 µs, e depois no baixo, antes de cada medida.",
            ),
            Check::Told(Talk::Question) => (
                "Use the DHT library with the kind and the pin of this one, and wait a second \
                 after power comes.",
                "Use a biblioteca DHT com o tipo e o pino deste, e espere um segundo depois de \
                 ligar.",
            ),
            Check::Told(Talk::Bits) => (
                "See whether the program starts it and sends to it: begin(), and then show() or \
                 print().",
                "Veja se o programa inicia a peça e manda algo pra ela: begin(), e depois show() \
                 ou print().",
            ),
            Check::Answers => (
                "See whether it has power, and time enough between two questions.",
                "Veja se ele tem energia, e tempo bastante entre duas perguntas.",
            ),
            Check::Divides { to_ground: true } => (
                "Put a resistor of 10 kΩ from that pin to GND.",
                "Ponha um resistor de 10 kΩ desse pino até o GND.",
            ),
            Check::Divides { to_ground: false } | Check::Held => (
                "Put a resistor of 10 kΩ from that pin to 5V.",
                "Ponha um resistor de 10 kΩ desse pino até o 5V.",
            ),
            Check::Measures => (
                "Take it to a pin from A0 to {analog}, and use analogRead.",
                "Leve pra um pino de A0 a {analog}, e use analogRead.",
            ),
            Check::Reads => (
                "Use digitalRead, or analogRead, with the number of that pin.",
                "Use digitalRead, ou analogRead, com o número desse pino.",
            ),
            Check::Tried => own(kind, |words| words.try_it.as_ref()).unwrap_or((
                "Press it with everything running, and look again.",
                "Aperte com tudo rodando, e olhe de novo.",
            )),
            Check::Changes => (
                "With INPUT_PULLUP its other side goes to GND; with a resistor to GND, it goes to \
                 5V.",
                "Com INPUT_PULLUP o outro lado vai no GND; com um resistor pro GND, ele vai no \
                 5V.",
            ),
            Check::Does(deed) => match (deed, own(kind, |words| words.write_it.as_ref())) {
                (_, Some(own)) => own,
                (Deed::Shows, _) => (
                    "See that the program starts it, and writes on it.",
                    "Veja se o programa inicia a peça, e escreve nela.",
                ),
                (Deed::Sounds, _) => (
                    "Use tone() with that pin and a note, such as 440.",
                    "Use tone() com esse pino e uma nota, como 440.",
                ),
                (Deed::Pulls, _) => (
                    "Feed its coil from 5V, with a transistor to turn it on.",
                    "Alimente a bobina pelo 5V, com um transistor pra ligar.",
                ),
                _ => (
                    "See what the program sends it.",
                    "Veja o que o programa manda pra ela.",
                ),
            },
            Check::Reacts if self.state == State::Untried => (
                "Hold it for a few seconds, and look again.",
                "Segure por alguns segundos, e olhe de novo.",
            ),
            Check::Reacts => (
                "See what the program does when it reads that pin.",
                "Veja o que o programa faz quando lê aquele pino.",
            ),
        }
    }
}
