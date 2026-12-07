//! Regression test: `time.load_location_from_tz_data` must emit Go's
//! `time.LoadLocationFromTZData` (with uppercase `TZ` initialism) rather than
//! `time.LoadLocationFromTzData`, which fails `go build` even though
//! `hyb check` accepts the curated `time` package member.

use hy_emit::emit_go;
use hy_syntax::parse_file;

#[test]
fn time_load_location_from_tz_data_emits_uppercase_tz() {
    let src = r#"fn main() {
    loc, err := time.load_location_from_tz_data("UTC", []byte{})
    fmt.println(loc, err)
}
"#;
    let file = parse_file("test.hy", src).expect("parse_file must succeed");
    let go = emit_go(&file).expect("emit_go must succeed");
    assert!(
        go.contains("time.LoadLocationFromTZData("),
        "expected Go initialism `time.LoadLocationFromTZData(`, got:\n{go}"
    );
    assert!(
        !go.contains("LoadLocationFromTzData"),
        "must not emit invalid `LoadLocationFromTzData`, got:\n{go}"
    );
}
