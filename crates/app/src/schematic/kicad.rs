//! The project as one of KiCad, to make a real board of it: a folder among
//! what the person downloads, or a ZIP of it from a browser. What is written
//! in it is of [`protobench_schematic::kicad`].

use protobench_schematic::kicad::{self, Export};

#[cfg(target_arch = "wasm32")]
use super::still::hand_over;
use crate::{app::App, text::tr};

/// Writes the folder of an export in another, over none that is there: the
/// second is `-2`, as somebody may have begun a board in the first. Answers
/// the file to open.
#[cfg(not(target_arch = "wasm32"))]
fn put_all(folder: &std::path::Path, export: &Export) -> std::io::Result<std::path::PathBuf> {
    use std::io::ErrorKind;
    for n in 1..1_000 {
        let own = match n {
            1 => folder.join(export.folder()),
            n => folder.join(format!("{}-{n}", export.folder())),
        };
        match std::fs::create_dir(&own) {
            Ok(()) => {
                for file in &export.files {
                    let path = own.join(&file.name);
                    // Its footprints are in a folder inside.
                    if let Some(folder) = path.parent() {
                        std::fs::create_dir_all(folder)?;
                    }
                    std::fs::write(path, &file.text)?;
                }
                let first = export.files.first().map(|file| own.join(&file.name));
                return Ok(first.unwrap_or(own));
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

impl App {
    /// Saves the project for KiCad, and says where.
    pub(crate) fn save_for_kicad(&mut self) {
        let Some(export) = kicad::export(&self.sim.opened.project) else {
            self.tell(tr(
                "There is nothing on the bench to export",
                "Não há nada na bancada para exportar",
            ));
            return;
        };
        self.keep_export(&export);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn keep_export(&mut self, export: &Export) {
        let folder = self.states.get::<super::Diagram>().folder.clone();
        let folder = folder.or_else(super::still::downloads);
        let told = match folder.map(|folder| put_all(&folder, export)) {
            Some(Ok(path)) => {
                let open = tr("Open in KiCad:", "Abra no KiCad:");
                format!("{open} {}", path.display())
            }
            Some(Err(error)) => format!("{} {error}", tr("Not saved:", "Não salvo:")),
            None => tr(
                "There is no folder to save it in",
                "Não há pasta onde salvar",
            )
            .into(),
        };
        self.tell(&told);
    }

    #[cfg(target_arch = "wasm32")]
    fn keep_export(&mut self, export: &Export) {
        let name = format!("{}.zip", export.folder());
        let given = export.zip().and_then(|zip| hand_over(&name, &zip));
        if given.is_none() {
            self.tell(tr(
                "The browser did not take the file",
                "O navegador não aceitou o arquivo",
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use protobench_project::Project;

    use super::*;

    #[test]
    fn an_export_is_a_folder_of_its_own_over_none_that_is_there() {
        let text = include_str!("../../../../examples/dimmer/dimmer.json");
        let export = kicad::export(&Project::read(text).unwrap()).unwrap();
        let folder = std::env::temp_dir().join(format!("protobench-kicad-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let first = put_all(&folder, &export).unwrap();
        // A board was begun there.
        std::fs::write(first.with_extension("kicad_pcb"), "mine").unwrap();
        let second = put_all(&folder, &export).unwrap();
        for (path, own) in [(&first, "-kicad"), (&second, "-kicad-2")] {
            assert_eq!(path.extension().unwrap(), "kicad_pro");
            let name = path.parent().unwrap().file_name().unwrap().to_str();
            assert!(name.unwrap().ends_with(own), "{name:?}");
            for file in &export.files {
                let there = std::fs::read_to_string(path.with_file_name(&file.name));
                assert_eq!(there.unwrap(), file.text);
            }
        }
        let mine = std::fs::read_to_string(first.with_extension("kicad_pcb"));
        assert_eq!(mine.unwrap(), "mine");
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(put_all(&folder, &export).is_err());
    }
}
