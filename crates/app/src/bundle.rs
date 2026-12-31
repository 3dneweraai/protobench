//! A project with its program in one text, for a page to open from an
//! address: what a hosted `protobench mcp` answers at the link `show` gives.
//!
//! ```json
//! { "format": 1, "project": { ... }, "hex": ":100000...", "code": "int main..." }
//! ```
//!
//! `project` is the project file as it is, `hex` the Intel HEX of its
//! firmware, and `code` the C it was compiled from, when there is one. `run`,
//! which is there when a run was saved with the project, is all that was done
//! to the bench since the power came: a [`Replay`], with a version of its own.
//! A Protobench that knows nothing of it opens the project all the same. The
//! project is then as it was when the power came.

use protobench_project::{Project, Replay};
use serde_json::Value;

use crate::Opened;

/// The version of this text. One that is newer is not opened.
const FORMAT: u64 = 1;

/// A project that came in one text.
#[derive(Debug, Clone)]
pub struct Bundle {
    /// The project and its program.
    pub opened: Opened,
    /// What the program was compiled from, when that came with it.
    pub code: Option<String>,
    /// The run that was saved with it, or why there is no doing that one again.
    pub run: Result<Option<Replay>, String>,
}

impl Bundle {
    /// Reads the text a link answers.
    pub fn read(text: &str) -> Result<Self, String> {
        let told: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        match told["format"].as_u64() {
            Some(format) if format <= FORMAT => {}
            Some(format) => {
                return Err(format!(
                    "this is format {format}, newer than this Protobench reads"
                ));
            }
            None => return Err("this is not a project of Protobench".to_owned()),
        }
        let hex = told["hex"].as_str().ok_or("the project has no firmware")?;
        let project = serde_json::to_string(&told["project"]).map_err(|e| e.to_string())?;
        let opened = Opened::read(&project, |_| Ok(hex.to_owned()))?;
        let run = told.get("run");
        Ok(Self {
            run: run
                .map(|run| Replay::read(run, &opened.project))
                .transpose(),
            opened,
            code: told["code"].as_str().map(str::to_owned),
        })
    }

    /// The text of a run: the project as it was when the power came, its
    /// program, what that was made from, and all that was done.
    pub(crate) fn write_run(
        project: &Project,
        program: &[u16],
        code: Option<&str>,
        run: &Replay,
    ) -> Result<String, String> {
        let project = project.write().map_err(|e| e.to_string())?;
        let hex = protobench_publish::write_hex(program);
        let text = Self::write(&project, &hex, code)?;
        let mut told: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        told["run"] = run.write();
        Ok(told.to_string())
    }

    /// The text of a project file, its firmware and the source of it.
    pub(crate) fn write(project: &str, hex: &str, code: Option<&str>) -> Result<String, String> {
        let project: Value = serde_json::from_str(project).map_err(|e| e.to_string())?;
        let mut told = serde_json::json!({"format": FORMAT, "project": project, "hex": hex});
        if let Some(code) = code {
            told["code"] = Value::from(code);
        }
        Ok(told.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::Bundle;
    use crate::EXAMPLES;

    #[test]
    fn what_is_written_is_read_back() {
        let [.., blink] = &EXAMPLES;
        let text = Bundle::write(blink.project, blink.hex, Some("int main(void) {}")).unwrap();
        let bundle = Bundle::read(&text).unwrap();
        assert_eq!(bundle.opened.project.firmware, blink.firmware);
        assert!(bundle.opened.program.len() > 10);
        assert_eq!(bundle.code.as_deref(), Some("int main(void) {}"));
        assert!(bundle.opened.build().is_ok());
        // With no source, there is none.
        let text = Bundle::write(blink.project, blink.hex, None).unwrap();
        assert_eq!(Bundle::read(&text).unwrap().code, None);
    }

    #[test]
    fn what_is_no_bundle_is_refused() {
        let [.., blink] = &EXAMPLES;
        // A project file alone is not one: it has no program.
        assert!(Bundle::read(blink.project).is_err());
        let text = Bundle::write(blink.project, blink.hex, None).unwrap();
        let mut newer: serde_json::Value = serde_json::from_str(&text).unwrap();
        newer["format"] = 2.into();
        let refused = Bundle::read(&newer.to_string()).unwrap_err();
        assert!(refused.contains("newer than this"), "{refused}");
        let broken = Bundle::write(blink.project, ":nonsense", None).unwrap();
        assert!(Bundle::read(&broken).is_err());
        assert!(Bundle::read("[]").is_err());
    }
}
