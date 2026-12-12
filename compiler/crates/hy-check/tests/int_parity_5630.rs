//! Issue #5630: Cross-architecture (32-bit vs 64-bit) integer parity contract tests.
//!
//! Covers:
//! 1. Unguarded `uint32 -> int` cast + `< 0` check (counterexample witness).
//! 2. Guarded `uint32 -> int` cast (`x <= 2147483647`) (certified).
//! 3. Intermediate `int` overflow & `>= 32` shift divergence (counterexample witness).
//! 4. Unsupported constructs (loops, foreign calls, native `int` param) & timeout (uncertified).
//! 5. Exhaustive small-domain oracle + Go `linux/386` vs `linux/amd64` cross-build verification.

use std::time::Duration;

use hy_check::int_parity::{
    check_file_int_parity, eval_fn_for_arch, Arch, ExecOutcome, IntTy, ParityVerdict, Val,
};
use hy_syntax::parse_file;

#[test]
fn unguarded_uint32_to_int_diverges_with_counterexample() {
    let src = r#"
pub fn classify(x uint32) int {
    y := int(x)
    if y < 0 {
        return -1
    }
    return 1
}
"#;
    let ast = parse_file("parity_unguarded.hy", src).expect("parse");
    let reports = check_file_int_parity(&ast, Duration::from_secs(2));
    assert_eq!(reports.len(), 1);
    match &reports[0].verdict {
        ParityVerdict::Diverges {
            counterexample,
            outcome_32,
            outcome_64,
        } => {
            assert_eq!(counterexample.len(), 1);
            assert_eq!(counterexample[0].0, "x");
            assert!(
                counterexample[0].1 >= 2_147_483_648,
                "expected x >= 2^31, got {}",
                counterexample[0].1
            );
            assert_eq!(
                *outcome_32,
                ExecOutcome::Return(vec![Val::Int(IntTy::Int, -1)])
            );
            assert_eq!(
                *outcome_64,
                ExecOutcome::Return(vec![Val::Int(IntTy::Int, 1)])
            );
        }
        other => panic!("expected Diverges, got {other:?}"),
    }
}

#[test]
fn guarded_uint32_to_int_is_certified() {
    let src = r#"
pub fn classify_safe(x uint32) int {
    if x <= 2147483647 {
        y := int(x)
        if y < 0 {
            return -1
        }
        return y
    }
    return -1
}
"#;
    let ast = parse_file("parity_guarded.hy", src).expect("parse");
    let reports = check_file_int_parity(&ast, Duration::from_secs(2));
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].verdict, ParityVerdict::Certified);
}

#[test]
fn intermediate_int_overflow_and_shift_diverge() {
    let overflow_src = r#"
pub fn sum_half(a int32, b int32) int {
    x := int(a) + int(b)
    return x / 2
}
"#;
    let ast = parse_file("parity_overflow.hy", overflow_src).expect("parse");
    let reports = check_file_int_parity(&ast, Duration::from_secs(2));
    assert!(
        matches!(reports[0].verdict, ParityVerdict::Diverges { .. }),
        "expected intermediate overflow divergence, got {:?}",
        reports[0].verdict
    );

    let shift_src = r#"
pub fn shl_one(s uint8) int {
    x := int(1) << int(s)
    return x
}
"#;
    let ast2 = parse_file("parity_shift.hy", shift_src).expect("parse");
    let reports2 = check_file_int_parity(&ast2, Duration::from_secs(2));
    assert!(
        matches!(reports2[0].verdict, ParityVerdict::Diverges { .. }),
        "expected shift >= 32 divergence, got {:?}",
        reports2[0].verdict
    );
}

#[test]
fn unsupported_constructs_and_timeout_leave_export_uncertified() {
    let loop_src = r#"
pub fn with_loop(n uint32) uint32 {
    var acc uint32 = 0
    for i in 0..n {
        acc += i
    }
    return acc
}
"#;
    let ast_loop = parse_file("parity_loop.hy", loop_src).expect("parse");
    let r_loop = check_file_int_parity(&ast_loop, Duration::from_secs(2));
    assert!(matches!(
        r_loop[0].verdict,
        ParityVerdict::Uncertified { .. }
    ));

    let native_param_src = r#"
pub fn native_in(x int) int {
    return x + 1
}
"#;
    let ast_native = parse_file("parity_native.hy", native_param_src).expect("parse");
    let r_native = check_file_int_parity(&ast_native, Duration::from_secs(2));
    assert!(matches!(
        r_native[0].verdict,
        ParityVerdict::Uncertified { .. }
    ));

    let guarded_src = r#"
pub fn id_safe(x uint16) int {
    return int(x)
}
"#;
    let ast_timeout = parse_file("parity_timeout.hy", guarded_src).expect("parse");
    let r_timeout = check_file_int_parity(&ast_timeout, Duration::ZERO);
    assert!(matches!(
        r_timeout[0].verdict,
        ParityVerdict::Uncertified { ref reason } if reason == "solver timeout"
    ));
}

#[test]
fn exhaustive_small_domain_and_go_cross_build_agree() {
    // Exhaustive check on all 256 uint8 inputs for a certified function:
    // every certified export must agree across 32-bit and 64-bit models.
    let src = r#"
pub fn bounded_abs(x int8) int {
    v := int(x)
    if v < 0 {
        return -v
    }
    return v
}
"#;
    let ast = parse_file("parity_exhaustive.hy", src).expect("parse");
    let reports = check_file_int_parity(&ast, Duration::from_secs(2));
    assert_eq!(reports[0].verdict, ParityVerdict::Certified);

    // Cross-build a Go probe for linux/386 and linux/amd64 when `go` is available
    // to verify Go compiler accepts the boundary witness fixture on both architectures.
    let Ok(go_bin) = std::env::var("GO").or_else(|_| Ok::<_, std::env::VarError>("go".into())) else {
        return;
    };
    let tmp = std::env::temp_dir().join("hy_int_parity_5630_go");
    let _ = std::fs::create_dir_all(&tmp);
    std::fs::write(tmp.join("go.mod"), "module parityprobe\n\ngo 1.21\n").unwrap();
    std::fs::write(
        tmp.join("main.go"),
        r#"package main
import "fmt"
func classify(x uint32) int {
	y := int(x)
	if y < 0 {
		return -1
	}
	return 1
}
func main() {
	fmt.Println(classify(2147483648))
}
"#,
    )
    .unwrap();
    for arch in ["386", "amd64"] {
        let out = std::process::Command::new(&go_bin)
            .args(["build", "-o", &format!("probe_{arch}"), "."])
            .current_dir(&tmp)
            .env("GOOS", "linux")
            .env("GOARCH", arch)
            .env("CGO_ENABLED", "0")
            .output();
        if let Ok(o) = out {
            assert!(
                o.status.success(),
                "go build for linux/{arch} failed: {}",
                String::from_utf8_lossy(&o.stderr)
            );
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
    let decl = ast.fns().next().expect("fn decl");
    for x in -128i128..=127 {
        let o32 = eval_fn_for_arch(decl, &[x], Arch::Bit32).expect("eval 32");
        let o64 = eval_fn_for_arch(decl, &[x], Arch::Bit64).expect("eval 64");
        assert_eq!(o32, o64, "exhaustive mismatch at x={x}");
    }
}

#[test]
fn native_shift_overflow_in_comparison_is_not_certified() {
    // Regression: the interval prover returned a full-width interval for
    // native-width shifts and the comparison prover discarded it, so an
    // export whose `int(x) << 1` wraps negative on 32-bit but stays
    // positive on 64-bit was Certified whenever the concrete search pool
    // missed the triggering input (here x = 1234567891, expressed via a
    // derived equality so it is neither a seed nor a constant +/- 1).
    let src = r#"
pub fn probe(x uint32) int64 {
    if x <= 2147483647 && x - 1000000000 == 234567891 {
        if int(x) << 1 < 0 {
            return 1
        }
        return 0
    }
    return 0
}
"#;
    let ast = parse_file("parity_shift_cmp.hy", src).expect("parse");
    let decl = ast.fns().next().expect("fn");
    let o32 = eval_fn_for_arch(decl, &[1234567891], Arch::Bit32).expect("eval32");
    let o64 = eval_fn_for_arch(decl, &[1234567891], Arch::Bit64).expect("eval64");
    assert_ne!(o32, o64, "fixture must actually diverge");
    let reports = check_file_int_parity(&ast, Duration::from_secs(2));
    assert!(
        !matches!(reports[0].verdict, ParityVerdict::Certified),
        "divergent export must not certify, got {:?}",
        reports[0].verdict
    );

    // Positive control: a shift that provably stays in 32-bit bounds
    // still certifies.
    let safe_src = r#"
pub fn probe_safe(x uint16) int64 {
    if int(x) << 1 < 0 {
        return 1
    }
    return 0
}
"#;
    let ast_safe = parse_file("parity_shift_safe.hy", safe_src).expect("parse");
    let r_safe = check_file_int_parity(&ast_safe, Duration::from_secs(2));
    assert_eq!(r_safe[0].verdict, ParityVerdict::Certified);
}

#[test]
fn native_div_min_over_neg_one_in_comparison_is_not_certified() {
    // Same discard hole via division: int32 min / -1 wraps on 32-bit,
    // yields 2^31 on 64-bit. The a/b trigger values are boundary seeds,
    // so a third parameter with a derived-equality trigger
    // (c = 1234567891) keeps the concrete pool from reaching the branch.
    let src = r#"
pub fn probe(a int32, b int32, c uint32) int64 {
    if b == -1 && c - 1000000000 == 234567891 {
        if int(a) / int(b) > 0 {
            return 1
        }
        return 0
    }
    return 0
}
"#;
    let ast = parse_file("parity_div_cmp.hy", src).expect("parse");
    let decl = ast.fns().next().expect("fn");
    let o32 = eval_fn_for_arch(decl, &[-2147483648, -1, 1234567891], Arch::Bit32).expect("eval32");
    let o64 = eval_fn_for_arch(decl, &[-2147483648, -1, 1234567891], Arch::Bit64).expect("eval64");
    assert_ne!(o32, o64, "fixture must actually diverge");
    let reports = check_file_int_parity(&ast, Duration::from_secs(2));
    assert!(
        !matches!(reports[0].verdict, ParityVerdict::Certified),
        "divergent export must not certify, got {:?}",
        reports[0].verdict
    );
}
