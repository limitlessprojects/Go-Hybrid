use hy_check::{check_file, Verdict};
use hy_syntax::parse_file;

#[test]
fn test_scanner_buffer_move_and_scan_rejected() {
    let src = r#"
import "bufio"
import "strings"

fn worker(b []byte, done chan<- bool) {
    b[0] = 'w'
    done <- true
}

fn main() {
    buf := make([]byte, 64)
    sc := bufio.new_scanner(strings.new_reader("hello\nworld\n"))
    sc.buffer(buf, 64)
    done := make(chan bool, 1)
    task worker(move buf, done)
    for sc.scan() {
        fmt.println(sc.text())
    }
    <-done
}
"#;
    let r = check_file(&parse_file("repro.hy", src).expect("snippet parses"));
    assert_eq!(r.verdict, Verdict::Reject);
    assert!(r.diagnostics.iter().any(|d| d.code == "HYB-E3003"));
}

#[test]
fn test_scanner_buffer_channel_send_rejected() {
    let src = r#"
import "bufio"
import "strings"

fn main() {
    buf := make([]byte, 64)
    sc := bufio.new_scanner(strings.new_reader("hello\nworld\n"))
    sc.buffer(buf, 64)
    ch := make(chan []byte, 1)
    ch <- move buf
    for sc.scan() {
        fmt.println(sc.text())
    }
}
"#;
    let r = check_file(&parse_file("repro_send.hy", src).expect("snippet parses"));
    assert_eq!(r.verdict, Verdict::Reject);
    assert!(r.diagnostics.iter().any(|d| d.code == "HYB-E3003"));
}

#[test]
fn test_control_without_buffer_accepted() {
    let src = r#"
import "bufio"
import "strings"

fn worker(b []byte, done chan<- bool) {
    b[0] = 'w'
    done <- true
}

fn main() {
    buf := make([]byte, 64)
    sc := bufio.new_scanner(strings.new_reader("hello\nworld\n"))
    done := make(chan bool, 1)
    task worker(move buf, done)
    for sc.scan() {
        fmt.println(sc.text())
    }
    <-done
}
"#;
    let r = check_file(&parse_file("control.hy", src).expect("snippet parses"));
    assert_eq!(r.verdict, Verdict::Accept);
}
