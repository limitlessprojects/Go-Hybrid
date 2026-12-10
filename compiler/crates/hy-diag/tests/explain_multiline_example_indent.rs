use hy_diag::Registry;

#[test]
fn explain_indents_all_lines_of_multiline_examples() {
    let reg = Registry::global();
    let mut checked = 0usize;

    for code in ["HYB-E3011", "HYB-E3012", "HYB-E3013"] {
        let entry = reg.lookup(code).expect("builtin diagnostic must exist");
        assert!(
            entry.example.contains('\n'),
            "{code} example is expected to be multi-line"
        );
        checked += 1;

        let mut expected_block = String::from("\nexample:\n");
        for line in entry.example.lines() {
            if line.is_empty() {
                expected_block.push('\n');
            } else {
                expected_block.push_str("  ");
                expected_block.push_str(line);
                expected_block.push('\n');
            }
        }

        let page = reg.explain(code).expect("explain must return a page");
        assert!(
            page.contains(&expected_block),
            "{code} explain page did not indent every line of example.\nexpected block:\n{expected_block}\nfull page:\n{page}"
        );
    }

    assert_eq!(checked, 3);
}

#[test]
fn explain_preserves_single_line_example_indent() {
    let reg = Registry::global();
    for entry in reg.entries() {
        if !entry.example.is_empty() && !entry.example.contains('\n') {
            let page = reg.explain(&entry.code).expect("explain must succeed");
            let expected = format!("\nexample:\n  {}\n", entry.example);
            assert!(
                page.contains(&expected),
                "single-line example formatting changed for {}",
                entry.code
            );
            return;
        }
    }
    panic!("expected at least one single-line example in builtin registry");
}
