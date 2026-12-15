//! `av start` on the standard sample `examples/multi-sample`: its constraints load without
//! format errors. Runs with its own `XDG_STATE_HOME`, so nothing on this machine is touched.

use std::path::PathBuf;
use std::process::Command;

#[test]
fn multi_sample_starts_with_seven_constraints() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples/multi-sample");
    let state = std::env::temp_dir().join(format!("av-sample-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&state);
    let o = Command::new(env!("CARGO_BIN_EXE_av"))
        .env("XDG_STATE_HOME", &state)
        .arg("--root")
        .arg(&root)
        .arg("start")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&state);
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{stdout}{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let first = stdout.lines().next().unwrap_or("");
    assert!(first.ends_with("｜7 条约束"), "{first}");
}
