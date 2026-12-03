use std::process::{Command, Output};

use hy_diag::Registry;

fn hyb(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hyb"))
        .args(args)
        .output()
        .expect("run hyb")
}

#[test]
fn lists_every_registered_page_in_code_order() {
    let result = hyb(&["explain", "--list"]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(result.stderr.is_empty());

    let stdout = String::from_utf8(result.stdout).unwrap();
    let mut expected: Vec<_> = Registry::global()
        .entries()
        .iter()
        .map(|entry| format!("{}\t{}\t{}", entry.code, entry.name, entry.title))
        .collect();
    expected.sort();
    assert!(!expected.is_empty());
    assert_eq!(stdout.lines().collect::<Vec<_>>(), expected);
}

#[test]
fn advertises_the_index_at_the_top_level_and_after_an_unknown_code() {
    for args in [&[][..], &["explain", "not-a-diagnostic"][..]] {
        let result = hyb(args);
        assert_eq!(result.status.code(), Some(2));
        assert!(result.stdout.is_empty());
        assert!(String::from_utf8(result.stderr)
            .unwrap()
            .contains("hyb explain --list"));
    }
}

#[test]
fn rejects_mixing_the_index_with_a_lookup_in_either_order() {
    for args in [
        ["explain", "--list", "E3001"],
        ["explain", "E3001", "--list"],
    ] {
        let result = hyb(&args);
        assert_eq!(result.status.code(), Some(2));
        assert!(result.stdout.is_empty());
        assert!(String::from_utf8(result.stderr).unwrap().contains("usage:"));
    }
}

#[test]
fn an_existing_lookup_still_prints_the_complete_page() {
    let result = hyb(&["explain", "3001"]);
    assert!(result.status.success());
    assert!(result.stderr.is_empty());
    assert_eq!(
        String::from_utf8(result.stdout).unwrap(),
        Registry::global().explain("HYB-E3001").unwrap()
    );
}
