//! Tests for the `--progress` modes that draw status lines. These modes are
//! requested explicitly, so they draw the status lines even though stderr
//! is not a terminal here.

use std::process::Stdio;
use std::thread::sleep;
use std::time::Duration;

use assert_cmd::Command;
use assert_cmd::cargo_bin;
use fs_err as fs;

/// The code that erases the status lines at the end of a build, when one
/// status line is showing
const FINAL_ERASE: &str = "\r\x1b[J";

#[test]
fn test_progress_modes() {
    // `live`: status lines, plus the log of each finished command
    let stderr = build("live");
    assert!(stderr.contains("[status] 0 of 2 rules done"), "{stderr}");
    assert!(stderr.contains("[first] Running for "), "{stderr}");
    assert!(stderr.contains("[first] Ran in "), "{stderr}");
    assert!(stderr.contains("\nfirst-output\n"), "{stderr}");
    assert!(stderr.contains("[second] Ran in "), "{stderr}");
    assert!(stderr.contains("[status] 2 of 2 rules done"), "{stderr}");
    assert!(!stderr.contains("] Running: "), "{stderr}");
    assert!(stderr.ends_with(FINAL_ERASE), "{stderr}");

    // `live-quiet`: status lines only
    let stderr = build("live-quiet");
    assert!(stderr.contains("[first] Running for "), "{stderr}");
    assert!(stderr.contains("[status] 2 of 2 rules done"), "{stderr}");
    assert!(!stderr.contains("Ran in"), "{stderr}");
    assert!(!stderr.contains("\nfirst-output\n"), "{stderr}");
    assert!(stderr.ends_with(FINAL_ERASE), "{stderr}");

    // `plain`: the log only, with no terminal codes
    let stderr = build("plain");
    assert!(stderr.contains("[first] Running: "), "{stderr}");
    assert!(stderr.contains("[first] Ran in "), "{stderr}");
    assert!(!stderr.contains('\x1b'), "{stderr}");
    assert!(!stderr.contains("[status]"), "{stderr}");

    // HEXMAKE_PROGRESS chooses the mode when the command line doesn't
    let stderr = build_with_env(&[], "live");
    assert!(stderr.contains("[status] 2 of 2 rules done"), "{stderr}");

    // The command line wins over HEXMAKE_PROGRESS
    let stderr = build_with_env(&["--progress=plain"], "live");
    assert!(!stderr.contains("[status]"), "{stderr}");
    assert_eq!(build_with_env(&["-q"], "live"), "");

    // A bad value is an invocation error
    Command::new(cargo_bin!())
        .current_dir(PROGRESS_DIR)
        .env("HEXMAKE_PROGRESS", "bogus")
        .arg("second")
        .assert()
        .code(2)
        .stderr(
            "Error: Invalid value `bogus` in HEXMAKE_PROGRESS; expected one of: \
             auto, plain, quiet, live, live-quiet\n",
        );
}

/// Pressing Control-C erases the status lines and exits with code 130
#[test]
fn test_interrupt() {
    let dir = "integration-tests/interrupt";
    let _ = fs::remove_dir_all(format!("{dir}/out"));
    let _ = fs::remove_dir_all(format!("{dir}/.hex"));

    let child = std::process::Command::new(cargo_bin!())
        .current_dir(dir)
        .env_remove("HEXMAKE_PROGRESS")
        .args(["--progress=live", "slow"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    // Let the build get going, then interrupt it
    sleep(Duration::from_millis(500));
    let killed = std::process::Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(killed.success());

    let output = child.wait_with_output().unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(130), "{stderr}");
    assert!(stderr.contains("[slow] Running for "), "{stderr}");
    assert!(stderr.ends_with("\r\x1b[1A\x1b[JInterrupted\n"), "{stderr}");
}

/// The directory of the example that the mode tests build
const PROGRESS_DIR: &str = "integration-tests/progress";

/// Build the progress example from scratch in the given mode, and return
/// what was printed to stderr
fn build(mode: &str) -> String {
    run_build(&[&format!("--progress={mode}")], None)
}

/// Build the progress example from scratch with the given arguments and
/// HEXMAKE_PROGRESS set to `env_value`, and return what was printed to stderr
fn build_with_env(args: &[&str], env_value: &str) -> String {
    run_build(args, Some(env_value))
}

fn run_build(args: &[&str], env_value: Option<&str>) -> String {
    let _ = fs::remove_dir_all(format!("{PROGRESS_DIR}/out"));
    let _ = fs::remove_dir_all(format!("{PROGRESS_DIR}/.hex"));

    let mut command = Command::new(cargo_bin!());
    command
        .current_dir(PROGRESS_DIR)
        .env_remove("HEXMAKE_PROGRESS")
        .args(args)
        .arg("second");
    if let Some(env_value) = env_value {
        command.env("HEXMAKE_PROGRESS", env_value);
    }
    let result = command.assert().success().stdout("");
    String::from_utf8(result.get_output().stderr.clone()).unwrap()
}
