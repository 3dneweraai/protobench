//! What the compiler says to who adds a field, or a type, and does not say
//! what becomes of it when a run goes back.

use std::{
    env,
    io::{self, Write},
    path::Path,
    process::Command,
};

/// Compiles with the compiler of this test, and answers whether it did and
/// what it said.
fn compile(arguments: &[&str]) -> (bool, String) {
    let rustc = env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let done = Command::new(rustc)
        .args(["--edition", "2024", "--color", "never"])
        .args(arguments)
        .output()
        .unwrap();
    (
        done.status.success(),
        String::from_utf8_lossy(&done.stderr).into_owned(),
    )
}

#[test]
fn who_adds_a_field_is_told_which_and_where_it_goes() {
    let made = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let text = |path: &Path| path.to_str().unwrap().to_owned();
    let library = text(&made.join("libforgotten_contracts.rlib"));
    let source = text(&here.join("src/lib.rs"));
    let name = [
        "--crate-type",
        "rlib",
        "--crate-name",
        "protobench_contracts",
    ];
    let (is_made, said) = compile(
        &[
            &name[..],
            &["--cap-lints", "allow", "-o", &library, &source],
        ]
        .concat(),
    );
    assert!(is_made, "{said}");

    let with = format!("protobench_contracts={library}");
    let out = text(made);
    let named = "list_the_new_field_in_state_to_keep_it_or_in_its_leaves_not_to";
    let cases: [(&str, &[&str]); 4] = [
        ("listed", &[]),
        ("field", &["`burnt`", named]),
        ("value", &["`burnt`", named]),
        (
            "kind",
            &["the state of `Lamp` is", "state!(value Lamp", "leaves"],
        ),
    ];
    // All of them are tried before any is held against what it should say.
    let mut wrong = Vec::new();
    for (case, wants) in cases {
        let path = text(&here.join(format!("tests/forgotten/{case}.txt")));
        let (is_made, said) = compile(&[
            "--crate-type",
            "lib",
            "--crate-name",
            "forgotten",
            "--emit",
            "metadata",
            "--extern",
            &with,
            "--out-dir",
            &out,
            "-A",
            "dead_code",
            &path,
        ]);
        // Straight to the log, where a test that passes shows nothing: it is
        // there to be read.
        write!(io::stderr(), "{said}").unwrap();
        if is_made != wants.is_empty() {
            let but = if is_made {
                "compiles"
            } else {
                "does not compile"
            };
            wrong.push(format!("{case}: it {but}"));
        }
        let missing = wants.iter().filter(|want| !said.contains(**want));
        wrong.extend(missing.map(|want| format!("{case}: no {want}")));
    }
    assert_eq!(wrong, [""; 0]);
}
