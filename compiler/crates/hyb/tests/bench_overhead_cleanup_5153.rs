//! Regression tests for #5153:
//! `hyb bench-overhead` must remove its temporary compiled executable on every
//! exit path (pass, timing-budget miss, child error, and launch failure) while
//! preserving unrelated files sharing the `hyb-bench-` prefix in `TMPDIR`.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

struct BenchFixture {
    root: PathBuf,
    bin_dir: PathBuf,
    tmp_dir: PathBuf,
    runtime_dir: PathBuf,
}

impl BenchFixture {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "hyb-bench-cleanup-test-{}-{}",
            tag,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let bin_dir = root.join("bin");
        let tmp_dir = root.join("tmp");
        let runtime_dir = root.join("runtime");
        fs::create_dir_all(&bin_dir).unwrap();
        fs::create_dir_all(&tmp_dir).unwrap();
        fs::create_dir_all(runtime_dir.join("rust/hyrt/src")).unwrap();
        fs::create_dir_all(runtime_dir.join("go/overheadbench")).unwrap();
        fs::create_dir_all(runtime_dir.join("go/jsonbinding")).unwrap();
        fs::create_dir_all(runtime_dir.join("go/hybench")).unwrap();
        fs::create_dir_all(runtime_dir.join("go/hybridge")).unwrap();
        fs::write(runtime_dir.join("go/hybridge/hybridge.go"), "package hybridge\n").unwrap();
        fs::write(runtime_dir.join("rust/hyrt/src/lib.rs"), "").unwrap();
        fs::write(
            runtime_dir.join("go/overheadbench/overheadbench.go"),
            "package overheadbench\n",
        )
        .unwrap();
        fs::write(
            runtime_dir.join("go/jsonbinding/jsonbinding.go"),
            "package jsonbinding\n",
        )
        .unwrap();
        fs::write(
            runtime_dir.join("go/hybench/hybench.go"),
            "package hybench\n",
        )
        .unwrap();

        let cpu = if cfg!(target_arch = "x86_64") {
            0x01000007
        } else {
            0x0100000c
        };
        let object: Vec<u8> = [0xfeedfacf_u32, cpu, 0, 1, 0, 0, 0, 0]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        let lib_dir = runtime_dir.join("prebuilt");
        fs::create_dir_all(&lib_dir).unwrap();
        fs::write(lib_dir.join("libhyrt.a"), &object).unwrap();

        fs::write(root.join("object"), object).unwrap();
        let fake_cargo = bin_dir.join("cargo");
        fs::write(
            &fake_cargo,
            "#!/bin/sh\nset -eu\n             if [ \"${1:-}\" = \"--version\" ]; then\n               echo \"cargo ${HYB_PINNED_RUST:-1.99.0}\"\n               exit 0\n             fi\n             mkdir -p target/release\n             cp \"$HYB_TEST_OBJECT\" target/release/libhyrt.a\n",
        )
        .unwrap();
        fs::set_permissions(&fake_cargo, fs::Permissions::from_mode(0o755)).unwrap();

        let fake_go = bin_dir.join("go");
        fs::write(
            &fake_go,
            "#!/bin/sh\nset -eu\n\
             if [ \"${1:-}\" = \"version\" ]; then\n\
               echo \"go version ${HYB_PINNED_GO:-go1.26.9} linux/amd64\"\n\
               exit 0\n\
             fi\n\
             out=''\n\
             prev=''\n\
             for arg in \"$@\"; do\n\
               if [ \"$prev\" = \"-o\" ]; then\n\
                 out=\"$arg\"\n\
                 break\n\
               fi\n\
               prev=\"$arg\"\n\
             done\n\
             cp \"$HYB_FAKE_BENCH_BIN\" \"$out\"\n\
             chmod \"$HYB_FAKE_BENCH_MODE\" \"$out\"\n",
        )
        .unwrap();
        fs::set_permissions(&fake_go, fs::Permissions::from_mode(0o755)).unwrap();

        Self {
            root,
            bin_dir,
            tmp_dir,
            runtime_dir,
        }
    }

    fn run_case(&self, script: &str, mode: u32) -> (std::process::Output, Vec<String>) {
        let unrelated = self.tmp_dir.join("hyb-bench-unrelated-keep");
        fs::write(&unrelated, b"keep-me").unwrap();

        let fake_bin = self.root.join("candidate-bench");
        fs::write(&fake_bin, script).unwrap();
        fs::set_permissions(&fake_bin, fs::Permissions::from_mode(0o755)).unwrap();

        let orig_path = std::env::var("PATH").unwrap_or_default();
        let path_val = format!("{}:{}", self.bin_dir.display(), orig_path);

        let output = Command::new(env!("CARGO_BIN_EXE_hyb"))
            .arg("bench-overhead")
            .env("PATH", path_val)
            .env("TMPDIR", &self.tmp_dir)
            .env("HYB_RUNTIME_DIR", &self.runtime_dir)
            .env("HYB_CARGO_BIN", self.bin_dir.join("cargo"))
            .env("HYB_TEST_OBJECT", self.root.join("object"))
            .env("HYB_FAKE_BENCH_BIN", &fake_bin)
            .env("HYB_FAKE_BENCH_MODE", format!("{:o}", mode))
            .env_remove("CARGO_TARGET_DIR")
            .output()
            .expect("run hyb bench-overhead");

        let mut remaining: Vec<String> = fs::read_dir(&self.tmp_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with("hyb-bench-"))
            .collect();
        remaining.sort();
        (output, remaining)
    }
}

impl Drop for BenchFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn bench_overhead_cleans_up_temp_executable_across_all_outcomes() {
    let fx = BenchFixture::new("all-outcomes");

    // 1. Pass case (b-nop <= 5.0 ns): exits 0, removes temp binary, preserves unrelated file
    let pass_script = "#!/bin/sh\nprintf 'a-floor 1.00\\na-nop 4.00\\na-deepcount 1\\nb-floor 0.80\\nb-raw 2.50\\nb-nop 3.20\\nb-deepcount 0\\nb-delta 2.40\\nbinding-newobject 10.0\\n'\n";
    let (out, rem) = fx.run_case(pass_script, 0o755);
    assert!(
        out.status.success(),
        "expected exit 0, got {:?}\nstdout: {}\nstderr: {}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("VERDICT: PASS"));
    assert_eq!(rem, vec!["hyb-bench-unrelated-keep".to_string()]);

    // 2. Timing-budget miss (b-nop > 5.0 ns): exits 1, removes temp binary
    let slow_script = "#!/bin/sh\nprintf 'a-floor 1.00\\na-nop 12.00\\na-deepcount 1\\nb-floor 0.80\\nb-raw 8.50\\nb-nop 9.50\\nb-deepcount 0\\nb-delta 8.70\\nbinding-newobject 10.0\\n'\n";
    let (out, rem) = fx.run_case(slow_script, 0o755);
    assert!(!out.status.success());
    assert_eq!(rem, vec!["hyb-bench-unrelated-keep".to_string()]);

    // 3. Child process error (exit 2): exits 1, removes temp binary
    let fail_script = "#!/bin/sh\necho 'boom' >&2\nexit 2\n";
    let (out, rem) = fx.run_case(fail_script, 0o755);
    assert!(!out.status.success());
    assert_eq!(rem, vec!["hyb-bench-unrelated-keep".to_string()]);

    // 4. Executable cannot launch (mode 0o644): exits 1, removes temp binary
    let (out, rem) = fx.run_case(pass_script, 0o644);
    assert!(!out.status.success());
    assert_eq!(rem, vec!["hyb-bench-unrelated-keep".to_string()]);
}
