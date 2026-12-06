//! Run the two published Hybrid workloads with deterministic window samples.
use std::{fs, process::Command, time::SystemTime};

#[test]
fn workload_summaries_preserve_fractional_nanoseconds() {
    let nonce = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("hyb-mean-{}-{nonce}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let programs = [
        (
            "load",
            include_str!("../../../../benchmarks/workloads/hy/load.hy"),
        ),
        (
            "alloc",
            include_str!("../../../../benchmarks/workloads/hy/alloc.hy"),
        ),
    ];
    for (name, program) in programs {
        // Seed the windows directly, leaving the production summary path intact.
        let fixture = program
            .lines()
            .map(|line| match line.trim() {
                s if s.starts_with("const windows = ") => "const windows = 0",
                "means := []int{}" => "    means := []int{1, 2}",
                _ => line,
            })
            .collect::<Vec<_>>()
            .join("\n");
        let source = dir.join(format!("{name}.hy"));
        let binary = dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        fs::write(&source, fixture).unwrap();
        let build = Command::new(env!("CARGO_BIN_EXE_hyb"))
            .arg("build")
            .arg(source)
            .arg("-o")
            .arg(&binary)
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&build.stderr)
        );
        let run = Command::new(binary).output().unwrap();
        assert!(
            run.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        let summary = String::from_utf8(run.stdout).unwrap();
        assert!(
            summary.trim_end().ends_with(" mean=1.5ns n=2"),
            "{name}: {summary}"
        );
    }
    fs::remove_dir_all(dir).unwrap();
}
