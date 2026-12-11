use hy_emit::emit_go;
use hy_syntax::parse_file;

#[test]
fn emits_curated_os_all_caps_constants() {
    let src = r#"fn main() {
    flags := os.o_rdonly | os.o_wronly | os.o_rdwr | os.o_append | os.o_create | os.o_excl | os.o_sync | os.o_trunc
    whence := os.seek_set + os.seek_cur + os.seek_end
    fmt.println(flags, whence, (os).o_rdonly)
}
"#;
    let ast = parse_file("os_consts.hy", src).expect("parses");
    let go = emit_go(&ast).expect("emits");
    for expected in [
        "os.O_RDONLY",
        "os.O_WRONLY",
        "os.O_RDWR",
        "os.O_APPEND",
        "os.O_CREATE",
        "os.O_EXCL",
        "os.O_SYNC",
        "os.O_TRUNC",
        "os.SEEK_SET",
        "os.SEEK_CUR",
        "os.SEEK_END",
    ] {
        assert!(go.contains(expected), "missing {expected} in:\n{go}");
    }
    for bad in ["os.ORdonly", "os.OWronly", "os.ORdwr", "os.SeekSet", "os.SeekCur", "os.SeekEnd"] {
        assert!(!go.contains(bad), "unexpected {bad} in:\n{go}");
    }
}

#[test]
fn shadowed_os_binding_keeps_struct_field_name() {
    let src = r#"struct opts {
    o_rdonly int
    seek_set int
}

fn main() {
    os := opts{o_rdonly: 1, seek_set: 2}
    fmt.println(os.o_rdonly, os.seek_set)
}
"#;
    let ast = parse_file("shadow_os.hy", src).expect("parses");
    let go = emit_go(&ast).expect("emits");
    assert!(go.contains("os.o_rdonly"), "expected shadowed field in:\n{go}");
    assert!(go.contains("os.seek_set"), "expected shadowed field in:\n{go}");
    assert!(!go.contains("os.O_RDONLY"), "unexpected constant rewrite in:\n{go}");
    assert!(!go.contains("os.SEEK_SET"), "unexpected constant rewrite in:\n{go}");
}
