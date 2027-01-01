//! All that a person gets of a board: what a factory takes, what KiCad opens,
//! and what to do with both.

use std::collections::BTreeMap;

use protobench_schematic::kicad::zip;

use crate::{
    board::{Board, Placed},
    gerber,
    ink::{LAYERS, SHEET},
    kicad,
    route::Side,
    shape::{At, told},
};

/// A file of a board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packed {
    /// Its name, with the folder it is in, if it is in one.
    pub name: String,
    /// What is in it.
    pub bytes: Vec<u8>,
}

fn packed(name: String, text: String) -> Packed {
    let bytes = text.into_bytes();
    Packed { name, bytes }
}

impl Board {
    /// The files a factory makes it from, by their names. `None` for a board
    /// that is not done: it would come back with a connection missing.
    pub fn gerbers(&self) -> Option<Vec<Packed>> {
        if !self.is_done() {
            return None;
        }
        let name = &self.circuit.export.name;
        let layers = LAYERS.iter().map(|layer| {
            let text = gerber::layer(self, *layer);
            packed(gerber::file_name(name, *layer), text)
        });
        let mut files: Vec<Packed> = layers.collect();
        for (is_plated, end) in [(true, "PTH"), (false, "NPTH")] {
            if let Some(text) = gerber::drill(self, is_plated) {
                files.push(packed(format!("{name}-{end}.drl"), text));
            }
        }
        Some(files)
    }

    /// All there is of it. What a factory takes is there only when it is done.
    pub fn files(&self) -> Vec<Packed> {
        let name = &self.circuit.export.name;
        let mut files = Vec::new();
        for (n, file) in ["READ-ME.txt", "LEIA-ME.txt"].into_iter().enumerate() {
            files.push(packed(file.to_owned(), self.read_me(n == 1)));
        }
        if let Some(gerbers) = self.gerbers() {
            let inside: Vec<(&str, &[u8])> = gerbers
                .iter()
                .map(|file| (&file.name[..], &file.bytes[..]))
                .collect();
            files.extend(zip(&inside).map(|bytes| Packed {
                name: format!("{name}-gerbers.zip"),
                bytes,
            }));
            files.push(packed(format!("{name}-bom-jlcpcb.csv"), self.bill(false)));
            files.push(packed(format!("{name}-bom-pcbway.csv"), self.bill(true)));
            files.push(packed(format!("{name}-placement.csv"), self.placement()));
        }
        files.push(packed("front.svg".to_owned(), self.svg(Side::Front)));
        files.push(packed("back.svg".to_owned(), self.svg(Side::Back)));
        let own = kicad::files(self).into_iter();
        files.extend(own.map(|file| packed(format!("kicad/{}", file.name), file.text)));
        files
    }

    /// What its folder is called.
    pub fn folder(&self) -> String {
        format!("{}-board", self.circuit.export.name)
    }

    /// All the files in their folder, as a ZIP.
    pub fn zip(&self) -> Option<Vec<u8>> {
        let folder = self.folder();
        let files = self.files();
        let names: Vec<String> = files
            .iter()
            .map(|file| format!("{folder}/{}", file.name))
            .collect();
        let all: Vec<(&str, &[u8])> = names
            .iter()
            .zip(&files)
            .map(|(name, file)| (&name[..], &file.bytes[..]))
            .collect();
        zip(&all)
    }

    /// The parts that are soldered, those that are the same in one line.
    fn lines(&self) -> Vec<(Vec<&Placed>, String)> {
        let mut lines: BTreeMap<(String, &str), Vec<&Placed>> = BTreeMap::new();
        for placed in &self.placed {
            lines
                .entry((bought(placed), placed.piece.footprint))
                .or_default()
                .push(placed);
        }
        let mut lines: Vec<(Vec<&Placed>, String)> = lines
            .into_iter()
            .map(|((what, _), all)| (all, what))
            .collect();
        // In the order they are on the bench.
        let first = |(all, _): &(Vec<&Placed>, String)| {
            let own = all.first().map(|placed| &placed.piece.id);
            self.placed
                .iter()
                .position(|placed| Some(&placed.piece.id) == own)
        };
        lines.sort_by_key(first);
        lines
    }

    /// The list of parts, with the columns JLCPCB reads, or the ones
    /// `PCBWay` does.
    fn bill(&self, is_pcbway: bool) -> String {
        let head: &[&str] = if is_pcbway {
            &[
                "Line#",
                "Quantity Per Part Number",
                "Reference Designator",
                "Part Number",
                "Part Description",
                "Package",
                "Type",
            ]
        } else {
            &["Comment", "Designator", "Footprint", "JLCPCB Part #"]
        };
        let mut rows = vec![head.iter().map(|cell| (*cell).to_owned()).collect()];
        for (n, (all, what)) in self.lines().into_iter().enumerate() {
            let names: Vec<&str> = all
                .iter()
                .map(|placed| &placed.piece.reference[..])
                .collect();
            let names = names.join(",");
            let footprint = all.first().map_or("", |placed| placed.piece.footprint);
            let package = footprint
                .split_once(':')
                .map_or(footprint, |(_, name)| name)
                .to_owned();
            rows.push(if is_pcbway {
                vec![
                    (n + 1).to_string(),
                    all.len().to_string(),
                    names,
                    String::new(),
                    what,
                    package,
                    "Through hole".to_owned(),
                ]
            } else {
                vec![what, names, package, String::new()]
            });
        }
        table(&rows)
    }

    /// Where each part is: the middle of its pads, with `y` up, as the Gerbers
    /// have it.
    fn placement(&self) -> String {
        let head = ["Designator", "Mid X", "Mid Y", "Rotation", "Layer"];
        let mut rows = vec![head.map(ToOwned::to_owned).to_vec()];
        for placed in &self.placed {
            let pads = placed.footprint.pads.iter().map(|pad| placed.on(pad.at));
            let area = pads
                .map(|at| crate::shape::Area::between(at, at))
                .reduce(crate::shape::Area::with);
            let middle = area
                .map_or(At::default(), crate::shape::Area::middle)
                .plus(SHEET);
            rows.push(vec![
                placed.piece.reference.clone(),
                format!("{}mm", told(middle.x)),
                format!("{}mm", told(-middle.y)),
                (u32::from(placed.spot.quarters) * 90).to_string(),
                "Top".to_owned(),
            ]);
        }
        table(&rows)
    }

    /// What to do with all of it, in English or in Portuguese.
    fn read_me(&self, is_portuguese: bool) -> String {
        let say = |english: &str, portuguese: &str| {
            if is_portuguese { portuguese } else { english }.to_owned()
        };
        let name = &self.circuit.export.name;
        let (wide, high) = self.size();
        let mut all = vec![format!("{} - {wide:.1} x {high:.1} mm", self.name)];
        if self.is_done() {
            all.push(say(
                &format!(
                    "TO ORDER IT: send {name}-gerbers.zip as it is to a factory of boards. Two \
                     layers, 1.6 mm, 1 oz of copper; the rest may stay as the factory has it. \
                     Look at the picture the factory shows before you pay."
                ),
                &format!(
                    "PARA PEDIR: envie {name}-gerbers.zip como está a uma fábrica de placas. Duas \
                     camadas, 1,6 mm, cobre de 1 oz; o resto pode ficar como a fábrica sugere. \
                     Confira a imagem que a fábrica mostra antes de pagar."
                ),
            ));
            all.push(say(
                "TO SOLDER IT: every part goes through the board and is soldered by hand. The pins \
                 that go in the Arduino are pin headers of 10, 8, 8 and 6 pins, put from below and \
                 soldered above. The -bom and -placement files are only for whoever pays the \
                 factory to solder.",
                "PARA SOLDAR: toda peça atravessa a placa e é soldada à mão. Os pinos que entram no \
                 Arduino são barras de 10, 8, 8 e 6 pinos, postas por baixo e soldadas por cima. \
                 Os arquivos -bom e -placement são só para quem paga a fábrica para soldar.",
            ));
        } else {
            all.push(say(
                "THIS BOARD IS NOT DONE, and there is nothing here to send to a factory. Open \
                 kicad/ in KiCad, where the parts are in place, and draw what is missing:",
                "ESTA PLACA NÃO ESTÁ PRONTA, e aqui não há nada para enviar a uma fábrica. Abra \
                 kicad/ no KiCad, onde as peças já estão, e desenhe o que falta:",
            ));
            for open in &self.open {
                let ((from, pad), (to, other)) = (&open.from, &open.to);
                all.push(say(
                    &format!("  - {from} pad {pad} to {to} pad {other} ({})", open.net),
                    &format!("  - {from} pino {pad} a {to} pino {other} ({})", open.net),
                ));
            }
        }
        for note in &self.notes {
            let [english, portuguese] = note.words();
            all.push(say(english, portuguese));
        }
        all.push(say(
            "BEFORE YOU ORDER: hold each part, and each module, against front.svg printed at its \
             real size. Modules of the same name come with their pins in another order.",
            "ANTES DE PEDIR: compare cada peça e cada módulo com o front.svg impresso no tamanho \
             real. Módulos do mesmo nome vêm com os pinos em outra ordem.",
        ));
        all.push("https://protobench.3dneweraai.com".to_owned());
        all.join("\r\n\r\n") + "\r\n"
    }
}

/// What is bought for a place of a board.
fn bought(placed: &Placed) -> String {
    let own = &placed.piece;
    let (library, name) = own.footprint.split_once(':').unwrap_or_default();
    if own.reference == "A1" {
        return "Pin headers 2.54 mm: 1x10, 1x8, 1x8, 1x6".to_owned();
    }
    if library == "Protobench" {
        return format!(
            "Socket 2.54 mm 1x{} for: {}",
            placed.footprint.pads.len(),
            own.description
        );
    }
    if library.starts_with("Connector_PinHeader") {
        let pins = placed.footprint.pads.len();
        return format!("Pin header 2.54 mm 1x{pins} for: {}", own.description);
    }
    if library.starts_with("TerminalBlock") {
        return "Screw terminal 5.00 mm 1x2".to_owned();
    }
    let what = if own.description.is_empty() {
        name
    } else {
        &own.description
    };
    if own.value.is_empty() {
        what.to_owned()
    } else {
        format!("{} - {what}", own.value)
    }
}

/// Rows of cells, as other programs read them.
fn table(rows: &[Vec<String>]) -> String {
    let cell = |cell: &String| format!("\"{}\"", cell.replace('"', "\"\""));
    let row = |row: &Vec<String>| row.iter().map(cell).collect::<Vec<_>>().join(",") + "\r\n";
    rows.iter().map(row).collect()
}
