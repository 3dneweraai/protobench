//! What is published has words for all of it, in both languages.

use std::{collections::BTreeSet, fs, path::PathBuf};

use protobench_accuracy::report::{REPORT, Report};
use serde_json::Value;

fn published(name: &str) -> PathBuf {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/accuracy");
    PathBuf::from(folder).join(name)
}

fn catalogue() -> Value {
    serde_json::from_str(&fs::read_to_string(published("catalogue.json")).unwrap()).unwrap()
}

/// Every measure the catalogue has words for.
fn measures(catalogue: &Value) -> Vec<&Value> {
    let groups = catalogue["groups"].as_array().unwrap();
    groups
        .iter()
        .flat_map(|group| group["measures"].as_array().unwrap())
        .collect()
}

/// A text in English and in Portuguese, and not the same one twice, but for a
/// name.
fn is_told(pair: &Value) -> bool {
    let texts = pair.as_array().map(Vec::as_slice);
    let Some([Value::String(english), Value::String(portuguese)]) = texts else {
        return false;
    };
    let is_name = !english.contains(' ');
    !english.is_empty() && !portuguese.is_empty() && (is_name || english != portuguese)
}

#[test]
fn every_text_is_in_both_languages() {
    let catalogue = catalogue();
    for group in catalogue["groups"].as_array().unwrap() {
        assert!(
            is_told(&group["title"]) && is_told(&group["about"]),
            "{group}"
        );
    }
    let mut ids = BTreeSet::new();
    for measure in measures(&catalogue) {
        assert!(
            is_told(&measure["title"]) && is_told(&measure["about"]),
            "{measure}"
        );
        let known = measure.get("known").and_then(Value::as_array);
        assert!(known.into_iter().flatten().all(is_told), "{measure}");
        assert!(
            ids.insert(measure["id"].as_str().unwrap()),
            "twice: {measure}"
        );
    }
    let missing = catalogue["missing"].as_array().unwrap();
    assert!(!missing.is_empty() && missing.iter().all(is_told));
}

/// With nothing published yet there is nothing to look at.
#[test]
fn what_is_published_has_words_for_all_of_it() {
    let Some(report) = Report::read(&published(REPORT)).unwrap() else {
        return;
    };
    let catalogue = catalogue();
    let ids: Vec<&str> = measures(&catalogue)
        .iter()
        .map(|measure| measure["id"].as_str().unwrap())
        .collect();
    let cases = catalogue["cases"].as_object().unwrap();
    for measure in &report.measures {
        assert!(
            ids.contains(&measure.id.as_str()),
            "no words for {}",
            measure.id
        );
        for case in &measure.cases {
            // An instruction is called the same everywhere.
            let is_code = case.name.starts_with(|c: char| c.is_ascii_uppercase())
                && measure.id.starts_with("instructions");
            let is_told = cases.contains_key(&case.name);
            assert!(
                is_told || is_code,
                "no words for {}, {}",
                measure.id,
                case.name
            );
        }
    }
}
