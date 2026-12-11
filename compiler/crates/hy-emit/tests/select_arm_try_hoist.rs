use hy_emit::emit_go;
use hy_syntax::parse_file;
use std::process::Command;

#[test]
fn select_arm_try_hoist_and_main_wrap() {
    let g = emit_go(&parse_file("t.hy", "fn ch() (chan int, error) { return make(chan int, 1), nil }\nfn val() (int, error) { return 7, nil }\nfn main() {\n\tc := make(chan int, 1)\n\tselect {\n\t\tv := <-ch()? => { fmt.println(v) }\n\t\tc <- val()? => { fmt.println(0) }\n\t}\n}\n").unwrap()).unwrap();
    assert!(
        g.contains("hyErr := func()")
            && g.contains("case v := <-hyT0:")
            && g.contains("hyT2 := c")
            && g.contains("case hyT2 <- hyT3:"),
        "{g}"
    );
}

#[test]
fn select_reads_channels_before_later_try_calls() {
    let src = r#"fn main() {
    ready := make(chan int, 1)
    blocked := make(chan int)
    ready <- 1
    recv := ready
    switch_recv := fn() (chan int, error) {
        recv = blocked
        return blocked, nil
    }
    select {
        v := <-recv: fmt.println(v)
        <-switch_recv()?: fmt.println("unexpected receive")
        default: fmt.println("missed receive")
    }

    send := ready
    switch_send := fn() (int, error) {
        send = blocked
        return 2, nil
    }
    select {
        send <- switch_send()?: fmt.println("sent")
        default: fmt.println("missed send")
    }
    select {
        v := <-ready: fmt.println(v)
        default: fmt.println("no value sent")
    }
}
"#;
    let go = emit_go(&parse_file("t.hy", src).expect("parse")).expect("emit");
    let file = std::env::temp_dir().join(format!("hy-select-try-order-{}.go", std::process::id()));
    std::fs::write(&file, go).expect("write Go source");
    let run = Command::new("go").arg("run").arg(&file).output();
    let _ = std::fs::remove_file(&file);
    let run = run.expect("go run");
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout), "1\nsent\n2\n");
}
