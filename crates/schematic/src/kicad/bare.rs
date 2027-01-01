//! Our parts as somebody's who drew none of them for KiCad, for tests here and
//! of the circuit board.

use std::{collections::BTreeMap, sync::LazyLock};

use protobench_library::{Library, pack, shelve, unpack};
use protobench_project::{Kind, Project};

/// The library of somebody else, with every part of ours.
static BARE: LazyLock<&'static Library> = LazyLock::new(|| {
    let ours = include_bytes!("../../../../library/protobench.library");
    let mut files: BTreeMap<String, Vec<u8>> = unpack(ours)
        .unwrap()
        .into_iter()
        .map(|(path, file)| (path.to_owned(), file.to_vec()))
        .collect();
    for (path, file) in &mut files {
        let Some(id) = path
            .strip_prefix("parts/")
            .and_then(|path| path.strip_suffix("/symbol.json"))
        else {
            continue;
        };
        let mut symbol: serde_json::Value = serde_json::from_slice(file).unwrap();
        symbol["kicad"] = serde_json::json!([{
            "library": "Protobench", "name": id, "footprint": format!("Protobench:{id}"),
        }]);
        *file = symbol.to_string().into_bytes();
    }
    // One whose rows are farther on the real one than over the gap.
    let told = files.get_mut("parts/a4988/part.json").unwrap();
    let mut part: serde_json::Value = serde_json::from_slice(told).unwrap();
    part["stands"]["rows"] = 5.into();
    *told = part.to_string().into_bytes();
    shelve("ada/parts", &pack(&files).unwrap()).unwrap().1
});

/// Every part there is, as it comes out of the box.
pub(crate) fn all() -> impl Iterator<Item = Kind> {
    BARE.parts.iter().map(Kind::of)
}

/// The same project, with its parts from there.
pub(crate) fn bare(project: &Project) -> Project {
    let mut project = project.clone();
    for part in &mut project.parts {
        let own = part.kind;
        let id = &own.package().id;
        let mut kind = all()
            .find(|kind| kind.package().id.strip_prefix("ada/parts:") == Some(id))
            .unwrap();
        for (name, at) in own.settings() {
            kind = kind.with(name, at);
        }
        for choice in &own.package().choices {
            if let Some(is) = own.chosen(&choice.name) {
                kind = kind.with_chosen(&choice.name, is);
            }
        }
        part.kind = kind;
    }
    project
}
