//! Tests for issue #4948: `move` of a slice a curated foreign object still
//! holds (bufio.scanner.buffer retained alias, bufio.writer.available_buffer
//! receiver-owned result) was accepted as an exclusive transfer while the
//! sender kept writing the same backing array (data race, 10/10 under -race).
//!
//! Fix shape: a "retains argument" descriptor (`method_retained_arg`) links
//! the retained argument into the receiver's may-share component, so a move
//! of either side freezes the other (HYB-E3003 on the later use); a
//! "returns receiver-owned storage" descriptor
//! (`method_result_is_receiver_owned`) marks the result binding non-owned,
//! so moving it is HYB-E3004. The bufio constructors are typed in
//! `package_result` so constructor-created handles reach the same tables
//! declared-type handles already used.

use hy_check::{check_file, Verdict};

fn check(src: &str) -> hy_check::CheckResult {
    let ast = hy_syntax::parse_file("test.hy", src).expect("test source must parse");
    check_file(&ast)
}

fn codes(r: &hy_check::CheckResult) -> Vec<String> {
    r.diagnostics.iter().map(|d| d.code.clone()).collect()
}

fn assert_reject_with(r: &hy_check::CheckResult, code: &str) {
    assert_eq!(r.verdict, Verdict::Reject, "expected reject, got {:?}", r.diagnostics);
    assert!(
        codes(r).iter().any(|c| c == code),
        "expected {}, got {:?}",
        code,
        codes(r)
    );
}

const WORKER: &str = "fn worker(b []byte, done chan<- bool) {\n\
    b[0] = 'w'\n\
    done <- true\n\
}\n";

#[test]
fn retained_buffer_move_at_spawn_rejects() {
    let src = format!(
        "import \"bufio\"\n\
         import \"strings\"\n\
         {WORKER}\
         fn main() {{\n\
             buf := make([]byte, 64)\n\
             sc := bufio.new_scanner(strings.new_reader(\"hello\\nworld\\n\"))\n\
             sc.buffer(buf, 64)\n\
             done := make(chan bool, 1)\n\
             task worker(move buf, done)\n\
             for sc.scan() {{\n\
                 fmt.println(sc.text())\n\
             }}\n\
             <-done\n\
         }}\n"
    );
    assert_reject_with(&check(&src), "HYB-E3003");
}

#[test]
fn retained_buffer_move_at_send_rejects() {
    let src = "import \"bufio\"\n\
         import \"strings\"\n\
         fn worker(ch chan []byte, done chan<- bool) {\n\
             b := <-ch\n\
             b[0] = 'w'\n\
             done <- true\n\
         }\n\
         fn main() {\n\
             buf := make([]byte, 64)\n\
             sc := bufio.new_scanner(strings.new_reader(\"hello\\nworld\\n\"))\n\
             sc.buffer(buf, 64)\n\
             ch := make(chan []byte, 1)\n\
             done := make(chan bool, 1)\n\
             task worker(ch, done)\n\
             ch <- move buf\n\
             for sc.scan() {\n\
                 fmt.println(sc.text())\n\
             }\n\
             <-done\n\
         }\n";
    assert_reject_with(&check(src), "HYB-E3003");
}

#[test]
fn retained_buffer_move_then_scanner_write_rejects() {
    // Variant C: the sender-side write is plain Hybrid code through the
    // scanner (scan + bytes) after the move.
    let src = format!(
        "import \"bufio\"\n\
         import \"strings\"\n\
         {WORKER}\
         fn main() {{\n\
             buf := make([]byte, 64)\n\
             sc := bufio.new_scanner(strings.new_reader(\"hello\\nworld\\n\"))\n\
             sc.buffer(buf, 64)\n\
             done := make(chan bool, 1)\n\
             task worker(move buf, done)\n\
             if sc.scan() {{\n\
                 line := sc.bytes()\n\
                 line[0] = 'm'\n\
                 fmt.println(string(line))\n\
             }}\n\
             <-done\n\
         }}\n"
    );
    assert_reject_with(&check(&src), "HYB-E3003");
}

#[test]
fn retained_buffer_via_struct_field_receiver_rejects() {
    // The retaining call's receiver may be a field projection; the edge is
    // recorded at whole-binding granularity like every other may-share edge.
    let src = format!(
        "import \"bufio\"\n\
         import \"strings\"\n\
         struct holder {{\n\
             s bufio.scanner\n\
         }}\n\
         {WORKER}\
         fn main() {{\n\
             buf := make([]byte, 64)\n\
             var h holder\n\
             h.s = bufio.new_scanner(strings.new_reader(\"hello\\nworld\\n\"))\n\
             h.s.buffer(buf, 64)\n\
             done := make(chan bool, 1)\n\
             task worker(move buf, done)\n\
             for h.s.scan() {{\n\
                 fmt.println(h.s.text())\n\
             }}\n\
             <-done\n\
         }}\n"
    );
    assert_reject_with(&check(&src), "HYB-E3003");
}

#[test]
fn available_buffer_move_rejects_e3004() {
    let src = "import \"bufio\"\n\
         import \"os\"\n\
         fn worker(b []byte, done chan<- bool) {\n\
             nb := append(b, 'x')\n\
             _ = nb\n\
             done <- true\n\
         }\n\
         fn main() {\n\
             w := bufio.new_writer(os.stdout)\n\
             var ab []byte = w.available_buffer()\n\
             done := make(chan bool, 1)\n\
             task worker(move ab, done)\n\
             w.write_string(\"main\")\n\
             <-done\n\
         }\n";
    assert_reject_with(&check(src), "HYB-E3004");
}

#[test]
fn available_buffer_alias_move_rejects_e3004() {
    // The non-owned origin propagates through a plain alias define, like
    // every other non-owned origin (parameter, range variable, ...).
    let src = "import \"bufio\"\n\
         import \"os\"\n\
         fn worker(b []byte, done chan<- bool) {\n\
             b[0] = 'w'\n\
             done <- true\n\
         }\n\
         fn main() {\n\
             w := bufio.new_writer(os.stdout)\n\
             ab := w.available_buffer()\n\
             ab2 := ab\n\
             done := make(chan bool, 1)\n\
             task worker(move ab2, done)\n\
             <-done\n\
         }\n";
    assert_reject_with(&check(src), "HYB-E3004");
}

#[test]
fn scanner_bytes_move_rejects_e3004() {
    let src = format!(
        "import \"bufio\"\n\
         import \"strings\"\n\
         {WORKER}\
         fn main() {{\n\
             sc := bufio.new_scanner(strings.new_reader(\"hello\\nworld\\n\"))\n\
             done := make(chan bool, 1)\n\
             if sc.scan() {{\n\
                 line := sc.bytes()\n\
                 task worker(move line, done)\n\
                 sc.scan()\n\
             }}\n\
             <-done\n\
         }}\n"
    );
    assert_reject_with(&check(&src), "HYB-E3004");
}

#[test]
fn reader_peek_move_rejects_e3004() {
    let src = format!(
        "import \"bufio\"\n\
         import \"strings\"\n\
         {WORKER}\
         fn main() {{\n\
             r := bufio.new_reader(strings.new_reader(\"hello\\n\"))\n\
             done := make(chan bool, 1)\n\
             head := r.peek(2)?\n\
             task worker(move head, done)\n\
             r.discard(2)\n\
             <-done\n\
         }}\n"
    );
    assert_reject_with(&check(&src), "HYB-E3004");
}

#[test]
fn retained_buffer_move_inside_closure_body_rejects() {
    let src = format!(
        "import \"bufio\"\n\
         import \"strings\"\n\
         {WORKER}\
         fn main() {{\n\
             run := fn() {{\n\
                 buf := make([]byte, 64)\n\
                 sc := bufio.new_scanner(strings.new_reader(\"hello\\nworld\\n\"))\n\
                 sc.buffer(buf, 64)\n\
                 done := make(chan bool, 1)\n\
                 task worker(move buf, done)\n\
                 for sc.scan() {{\n\
                     fmt.println(sc.text())\n\
                 }}\n\
                 <-done\n\
             }}\n\
             run()\n\
         }}\n"
    );
    assert_reject_with(&check(&src), "HYB-E3003");
}

#[test]
fn scanner_without_buffer_move_accepts() {
    // The issue's control: no `buffer(...)` call, so `buf` has no foreign
    // alias and the move is a genuine exclusive transfer.
    let src = format!(
        "import \"bufio\"\n\
         import \"strings\"\n\
         {WORKER}\
         fn main() {{\n\
             buf := make([]byte, 64)\n\
             sc := bufio.new_scanner(strings.new_reader(\"hello\\nworld\\n\"))\n\
             done := make(chan bool, 1)\n\
             task worker(move buf, done)\n\
             for sc.scan() {{\n\
                 fmt.println(sc.text())\n\
             }}\n\
             <-done\n\
         }}\n"
    );
    let r = check(&src);
    assert_eq!(r.verdict, Verdict::Accept, "expected accept, got {:?}", r.diagnostics);
}

#[test]
fn retained_buffer_never_moved_accepts() {
    let src = "import \"bufio\"\n\
         import \"strings\"\n\
         fn main() {\n\
             buf := make([]byte, 64)\n\
             sc := bufio.new_scanner(strings.new_reader(\"hello\\nworld\\n\"))\n\
             sc.buffer(buf, 64)\n\
             for sc.scan() {\n\
                 fmt.println(sc.text())\n\
             }\n\
             buf[0] = 'z'\n\
             fmt.println(buf[0])\n\
         }\n";
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "expected accept, got {:?}", r.diagnostics);
}

#[test]
fn available_buffer_local_use_accepts() {
    let src = "import \"bufio\"\n\
         import \"os\"\n\
         fn main() {\n\
             w := bufio.new_writer(os.stdout)\n\
             ab := w.available_buffer()\n\
             ab[0] = 'x'\n\
             w.write(ab)\n\
             w.flush()\n\
         }\n";
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "expected accept, got {:?}", r.diagnostics);
}

#[test]
fn scanner_bytes_local_use_accepts() {
    let src = "import \"bufio\"\n\
         import \"strings\"\n\
         fn main() {\n\
             sc := bufio.new_scanner(strings.new_reader(\"hello\\n\"))\n\
             if sc.scan() {\n\
                 line := sc.bytes()\n\
                 line[0] = 'm'\n\
                 fmt.println(string(line))\n\
             }\n\
         }\n";
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "expected accept, got {:?}", r.diagnostics);
}

#[test]
fn phantom_method_on_constructor_scanner_rejects_e1002() {
    // Typing the bufio constructors in `package_result` puts
    // constructor-created handles under the same fail-closed method
    // surface as declared-type handles (#2200 discipline).
    let src = "import \"bufio\"\n\
         import \"strings\"\n\
         fn main() {\n\
             sc := bufio.new_scanner(strings.new_reader(\"hello\\n\"))\n\
             sc.totally_fake()\n\
             fmt.println(1)\n\
         }\n";
    assert_reject_with(&check(src), "HYB-E1002");
}
