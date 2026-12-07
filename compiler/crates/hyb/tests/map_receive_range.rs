use std::{fs, process::Command};

#[test]
fn single_variable_range_uses_keys_for_maps_received_from_channels() {
    let dir = std::env::temp_dir().join(format!("hyb-map-receive-range-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("main.hy");
    let bin = dir.join("prog");
    fs::write(
        &src,
        r#"
type scores = map[string]int

fn print_keys(results <-chan scores) {
    for key in (<-results) {
        fmt.println(key)
    }
}

fn map_channel() chan scores {
    return make(chan scores, 1)
}

fn main() {
    results := make(chan map[string]int, 2)
    results <- map[string]int{"direct": 7}
    results <- map[string]int{"local": 8}
    for key in (<-results) {
        fmt.println(key)
    }
    received := <-results
    for key in received {
        fmt.println(key)
    }

    typed := map_channel()
    typed <- map[string]int{"parameter": 9}
    print_keys(typed)

    values := make(chan []int, 1)
    values <- []int{42}
    for value in (<-values) {
        fmt.println(value)
    }
}
"#,
    )
    .unwrap();
    let build = Command::new(env!("CARGO_BIN_EXE_hyb"))
        .arg("build")
        .arg(&src)
        .arg("-o")
        .arg(&bin)
        .current_dir(&dir)
        .output()
        .unwrap();
    let run = if build.status.success() {
        Some(Command::new(&bin).output().unwrap())
    } else {
        None
    };
    fs::remove_dir_all(&dir).unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = run.unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8(run.stdout).unwrap(), "direct\nlocal\nparameter\n42\n");
}
