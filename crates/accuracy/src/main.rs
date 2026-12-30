//! Puts together what the measures of a run found.
//!
//! `cargo run -p protobench-accuracy -- show <folder>` tells the measures written to a folder.

use std::{env, error::Error, path::Path, process::ExitCode};

use protobench_accuracy::Measure;

const USAGE: &str = "usage: protobench-accuracy show <folder of measures>";

fn main() -> ExitCode {
    match run(&env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments[..] {
        ["show", folder] => {
            let measures = Measure::read_all(Path::new(folder))?;
            if measures.is_empty() {
                return Err(format!("no measure was written to {folder}").into());
            }
            for measure in measures {
                println!("{}", measure.told());
            }
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}
