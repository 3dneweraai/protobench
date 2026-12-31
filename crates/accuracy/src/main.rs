//! Puts together what the measures of a run found, publishes it, and holds the
//! next run to it. `scripts/accuracy.sh` does all of it.

use std::{env, error::Error, path::Path, process::ExitCode};

use protobench_accuracy::{
    Measure,
    report::{REPORT, Report},
};

const USAGE: &str = "usage: protobench-accuracy show <measures>
       protobench-accuracy publish <measures> <folder> <commit> <date> [<address of the log>]
       protobench-accuracy judge <folder published> <folder of the new run>";

fn main() -> ExitCode {
    match run(&env::args().skip(1).collect::<Vec<_>>()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// Whether all is well, or why it could not tell.
fn run(arguments: &[String]) -> Result<bool, Box<dyn Error>> {
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments[..] {
        ["show", folder] => {
            for measure in measures(folder)? {
                println!("{}", measure.told());
            }
            Ok(true)
        }
        ["publish", folder, into, commit, date, ref log @ ..] if log.len() < 2 => {
            let report = Report {
                commit: commit.into(),
                date: date.into(),
                run: log.first().map(|&log| log.into()),
                measures: measures(folder)?,
            };
            report.publish(Path::new(into))?;
            Ok(true)
        }
        ["judge", published, new] => {
            let read = |folder| Report::read(&Path::new(folder).join(REPORT));
            let new = read(new)?.ok_or("the new run left no report")?;
            let Some(published) = read(published)? else {
                println!("Nothing is published yet: this run would be the first.");
                return Ok(true);
            };
            let verdict = published.judge(&new);
            print!("{verdict}");
            Ok(verdict.worse.is_empty())
        }
        _ => Err(USAGE.into()),
    }
}

fn measures(folder: &str) -> Result<Vec<Measure>, Box<dyn Error>> {
    let measures = Measure::read_all(Path::new(folder))?;
    if measures.is_empty() {
        return Err(format!("no measure was written to {folder}").into());
    }
    Ok(measures)
}
