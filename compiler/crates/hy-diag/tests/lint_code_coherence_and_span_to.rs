use hy_diag::{assert_severity_code_coherence, Diagnostic, Pos, Severity, Span};

#[test]
fn non_lint_codes_containing_8_do_not_panic_as_errors() {
    for code in ["UTF-8", "FOO-8", "8-BIT", "HYB-E80", "HYB-E80001", "CUSTOM-E8"] {
        assert_severity_code_coherence(code, Severity::Error);
        let d = Diagnostic::error(code, "test.hy", Span::point(Pos::new(1, 1)), "err");
        assert_eq!(d.severity, Severity::Error);
    }
}

#[test]
#[should_panic(expected = "non-lint code")]
fn non_lint_code_utf8_rejected_as_warning() {
    assert_severity_code_coherence("UTF-8", Severity::Warning);
}

#[test]
#[should_panic(expected = "non-lint code")]
fn five_digit_e80001_rejected_as_warning() {
    assert_severity_code_coherence("HYB-E80001", Severity::Warning);
}

#[test]
fn valid_e8nnn_lint_spellings_pass_as_warning() {
    for code in ["HYB-E8001", "E8001", "E-8001", "HYB-E-8001", "HYB-8001", "8001", "HYB-E8999"] {
        assert_severity_code_coherence(code, Severity::Warning);
    }
}

#[test]
#[should_panic(expected = "lint code")]
fn valid_e8nnn_lint_rejected_as_error() {
    assert_severity_code_coherence("HYB-E8999", Severity::Error);
}

#[test]
fn span_to_normalizes_inverted_struct_literals() {
    let inverted = Span {
        start: Pos::new(5, 10),
        end: Pos::new(2, 1),
    };
    let interior = Span::point(Pos::new(3, 4));
    let merged = inverted.to(interior);
    assert_eq!(merged.start, Pos::new(2, 1));
    assert_eq!(merged.end, Pos::new(5, 10));
    assert!(merged.start <= merged.end);
}
