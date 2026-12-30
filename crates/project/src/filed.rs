//! A project as it is in a file.
//!
//! The notes of the bench are inside a part there, the first one, under a name
//! of their own: a Protobench from before there were notes opens no project
//! with a field it does not know, and skips one of a part. It opens a project
//! with notes, and only does not show them.

use serde::{Deserialize, Serialize};

use crate::{License, Note, Part, Project, Wire};

fn yes() -> bool {
    true
}

/// A part as it is in a file.
#[derive(Serialize, Deserialize)]
struct FiledPart {
    #[serde(flatten)]
    part: Part,
    /// The notes that are on no part: the first of them keeps them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    bench_notes: Vec<Note>,
}

/// A project as it is in a file.
#[derive(Serialize, Deserialize)]
#[serde(rename = "Project", deny_unknown_fields)]
pub(crate) struct Filed {
    format: u32,
    name: String,
    license: License,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    author: Option<String>,
    firmware: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    repository: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    apart: bool,
    #[serde(default = "yes", skip_serializing_if = "Clone::clone")]
    breadboard: bool,
    parts: Vec<FiledPart>,
    wires: Vec<Wire>,
    /// The notes that are on no part, where there is no part to keep them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    notes: Vec<Note>,
}

impl From<Filed> for Project {
    fn from(filed: Filed) -> Self {
        let mut notes = filed.notes;
        let parts = filed.parts.into_iter().map(|filed| {
            notes.extend(filed.bench_notes);
            let mut part = filed.part;
            part.tidy_notes();
            part
        });
        Self {
            parts: parts.collect(),
            format: filed.format,
            name: filed.name,
            license: filed.license,
            author: filed.author,
            firmware: filed.firmware,
            source: filed.source,
            repository: filed.repository,
            apart: filed.apart,
            breadboard: filed.breadboard,
            wires: filed.wires,
            notes,
        }
    }
}

impl From<Project> for Filed {
    fn from(project: Project) -> Self {
        let mut notes = project.notes;
        let parts = project.parts.into_iter().map(|part| FiledPart {
            part,
            // All of them, with the first part.
            bench_notes: std::mem::take(&mut notes),
        });
        Self {
            parts: parts.collect(),
            format: project.format,
            name: project.name,
            license: project.license,
            author: project.author,
            firmware: project.firmware,
            source: project.source,
            repository: project.repository,
            apart: project.apart,
            breadboard: project.breadboard,
            wires: project.wires,
            notes,
        }
    }
}
