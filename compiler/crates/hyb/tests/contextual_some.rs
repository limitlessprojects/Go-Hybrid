//! A typed option slot must supply the payload type before Go infers
//! some(1) as option[int]. Exercise the actual checker, emitter and Go build.

use std::{fs, path::PathBuf, process::Command};

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn typed_option_constructors_build_and_keep_their_result_types() {
    let dir = Scratch(std::env::temp_dir().join(format!("hyb-contextual-some-{}", std::process::id())));
    fs::create_dir_all(&dir.0).expect("create scratch directory");
    let src = dir.0.join("options.hy");
    let bin = dir.0.join("options");
    fs::write(
        &src,
        r#"struct config {
    rate option[f64]
}

type rate = option[f64]

fn half() rate {
    pick := fn() option[u8] { return some(6) }
    fmt.println(pick().unwrap())
    return some(1)
}

fn main() {
    var x rate = (some(1))
    xs := []option[f64]{some(2)}
    c := config{rate: some(3)}
    m := map[string]option[u8]{"a": some(4)}
    implicit := some(8)
    some := fn(n int) option[int] { return implicit }
    var shadowed option[int] = some(0)
    y := half()
    fmt.println(x.unwrap() / 2, xs[0].unwrap() / 4, c.rate.unwrap() / 2, m["a"].unwrap(), y.unwrap() / 2, shadowed.unwrap())
}
"#,
    )
    .expect("write Hybrid fixture");

    for args in [vec!["check", src.to_str().unwrap()], vec![
        "build", src.to_str().unwrap(), "-o", bin.to_str().unwrap(),
    ]] {
        let result = Command::new(env!("CARGO_BIN_EXE_hyb"))
            .args(&args)
            .current_dir(&dir.0)
            .output()
            .expect("invoke hyb");
        assert!(
            result.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    let result = Command::new(&bin).output().expect("run the compiled program");
    assert!(result.status.success());
    assert_eq!(String::from_utf8(result.stdout).unwrap(), "6\n0.5 0.5 1.5 4 0.5 8\n");
}
