//! The files of an export in one, for a browser, which gives a person one file
//! at a time. They are texts of a few hundred kilobytes, and go in as they
//! are.

use super::Export;

/// The version of the format that has folders, which is all this needs.
const NEEDS: u16 = 20;
/// Names are in UTF-8.
const UTF8: u16 = 1 << 11;
/// The first day the format can tell: when an export was made is not in it,
/// and the same project always gives the same file.
const DAY: u16 = (1 << 5) | 1;

impl Export {
    /// All the files in their folder, as a ZIP. `None` for more than the
    /// format holds.
    #[must_use]
    pub fn zip(&self) -> Option<Vec<u8>> {
        let folder = self.folder();
        let names = self
            .files
            .iter()
            .map(|file| format!("{folder}/{}", file.name));
        let names: Vec<String> = names.collect();
        let files = names.iter().zip(&self.files);
        let files: Vec<(&str, &[u8])> = files
            .map(|(name, file)| (&name[..], file.text.as_bytes()))
            .collect();
        zip(&files)
    }
}

/// Files with their names, as a ZIP. `None` for more than the format holds.
#[must_use]
pub fn zip(files: &[(&str, &[u8])]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut list = Vec::new();
    for (name, bytes) in files {
        let at = u32::try_from(out.len()).ok()?;
        let size = u32::try_from(bytes.len()).ok()?.to_le_bytes();
        // What is told of a file is told where it is and in the list.
        let mut told = Vec::new();
        for number in [NEEDS, UTF8, 0, 0, DAY] {
            told.extend(number.to_le_bytes());
        }
        told.extend(sum(bytes).to_le_bytes());
        told.extend(size);
        told.extend(size);
        told.extend(u16::try_from(name.len()).ok()?.to_le_bytes());
        told.extend([0; 2]);

        out.extend(b"PK\x03\x04");
        out.extend(&told);
        out.extend(name.as_bytes());
        out.extend(*bytes);

        list.extend(b"PK\x01\x02");
        list.extend(NEEDS.to_le_bytes());
        list.extend(&told);
        // No comment, on the first disk, and nothing said of what it is.
        list.extend([0; 10]);
        list.extend(at.to_le_bytes());
        list.extend(name.as_bytes());
    }
    let count = u16::try_from(files.len()).ok()?.to_le_bytes();
    let at = u32::try_from(out.len()).ok()?.to_le_bytes();
    let size = u32::try_from(list.len()).ok()?.to_le_bytes();
    out.extend(list);
    out.extend(b"PK\x05\x06");
    out.extend([0; 4]);
    out.extend(count);
    out.extend(count);
    out.extend(size);
    out.extend(at);
    out.extend([0; 2]);
    Some(out)
}
/// The CRC-32 of a file, by which whoever opens it knows it is whole.
fn sum(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |sum, byte| {
        (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
            (sum >> 1) ^ (0xedb8_8320 & (sum & 1).wrapping_neg())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kicad::File;

    #[test]
    fn the_sum_is_the_one_everybody_has() {
        assert_eq!(sum(b"123456789"), 0xcbf4_3926);
        assert_eq!(sum(b""), 0);
    }

    #[test]
    fn each_file_is_in_its_folder_and_in_the_list() {
        let file = |name: &str, text: &str| File {
            name: name.to_owned(),
            text: text.to_owned(),
        };
        let export = Export {
            name: "lamp".to_owned(),
            files: vec![file("lamp.kicad_sch", "one"), file("lamp.net", "three")],
        };
        let zip = export.zip().unwrap();
        let number = |at: usize, long: usize| {
            let bytes = zip[at..at + long].iter().rev();
            bytes.fold(0, |all, byte| (all << 8) | usize::from(*byte))
        };
        // From the end, as it is read.
        let end = zip.len() - 22;
        assert_eq!(&zip[end..end + 4], b"PK\x05\x06");
        assert_eq!(number(end + 10, 2), 2);
        let mut at = number(end + 16, 4);
        assert_eq!(at + number(end + 12, 4), end);
        for (name, text) in [
            ("lamp-kicad/lamp.kicad_sch", "one"),
            ("lamp-kicad/lamp.net", "three"),
        ] {
            assert_eq!(&zip[at..at + 4], b"PK\x01\x02");
            let long = number(at + 28, 2);
            assert_eq!(&zip[at + 46..at + 46 + long], name.as_bytes());
            let own = number(at + 42, 4);
            assert_eq!(&zip[own..own + 4], b"PK\x03\x04");
            assert_eq!(
                number(own + 14, 4),
                usize::try_from(sum(text.as_bytes())).unwrap()
            );
            assert_eq!(number(own + 18, 4), text.len());
            let start = own + 30 + number(own + 26, 2) + number(own + 28, 2);
            assert_eq!(&zip[own + 30..own + 30 + long], name.as_bytes());
            assert_eq!(&zip[start..start + text.len()], text.as_bytes());
            at += 46 + long;
        }
        assert_eq!(at, end);
        assert_eq!(export.zip(), Some(zip));
    }
}
