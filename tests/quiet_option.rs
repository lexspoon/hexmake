use assert_cmd::Command;
use assert_cmd::cargo_bin;
use fs_err as fs;
use indoc::indoc;
use pretty_assertions::assert_eq;
use regex::Regex;

/// A successful build prints nothing at all in quiet mode, whether the
/// rules are run or retrieved from the cache.
#[test]
fn test_quiet_success() {
    clean_test_dir("success");

    // Build from scratch; the commands write to stdout and stderr,
    // but that output is suppressed.
    hexmake_command()
        .in_test_dir("success")
        .arg("-q")
        .arg("second")
        .assert()
        .success()
        .stdout("")
        .stderr("");

    assert_eq!(
        fs::read_to_string("integration-tests/quiet_option/success/out/second.txt").unwrap(),
        "first\nsecond\n"
    );

    // Build again, retrieving from the cache. The long option works, too.
    hexmake_command()
        .in_test_dir("success")
        .arg("--quiet")
        .arg("second")
        .assert()
        .success()
        .stdout("")
        .stderr("");
}

/// A failing rule in quiet mode prints the failed command's output and the
/// error, but not the progress output from before the failure.
#[test]
fn test_quiet_rule_error() {
    clean_test_dir("rule-error");

    let result = hexmake_command()
        .in_test_dir("rule-error")
        .arg("-q")
        .arg("broken")
        .assert()
        .failure()
        .stderr("");

    let stdout = String::from_utf8(result.get_output().stdout.clone()).unwrap();
    let stdout = Regex::new(r"\.hex/work/[0-9]+")
        .unwrap()
        .replace_all(&stdout, ".hex/work/N")
        .to_string();
    assert_eq!(
        stdout,
        indoc! {r"
            [broken] failure-stderr
            [broken] failure-stdout
            [broken] Command failed!
              Command: echo failure-stdout; echo failure-stderr >&2; exit 1
              Work directory: .hex/work/N
            Error: BUILD FAILED
        "}
    );
}

/// A Hexmake file that parses but is invalid still reports an error in
/// quiet mode.
#[test]
fn test_quiet_check_error() {
    clean_test_dir("check-error");

    hexmake_command()
        .in_test_dir("check-error")
        .arg("-q")
        .arg("misplaced")
        .assert()
        .failure()
        .stdout("Error: Output `misplaced.txt` is not in `out/`\n")
        .stderr("");
}

/// A Hexmake file that does not parse still reports an error in
/// quiet mode.
#[test]
fn test_quiet_parse_error() {
    clean_test_dir("parse-error");

    hexmake_command()
        .in_test_dir("parse-error")
        .arg("-q")
        .arg("unfinished")
        .assert()
        .failure()
        .stdout(predicates::str::starts_with(
            "Could not parse Hexmake file:",
        ))
        .stderr("");
}

/// Clear the output directory and cache for one scenario
fn clean_test_dir(scenario: &str) {
    let _ = fs::remove_dir_all(format!("integration-tests/quiet_option/{scenario}/out"));
    let _ = fs::remove_dir_all(format!("integration-tests/quiet_option/{scenario}/.hex"));
}

/// A command for running `hexmake`
fn hexmake_command() -> Command {
    Command::new(cargo_bin!())
}

/// Extensions to Command for this test
trait CommandExt {
    /// Set the current directory to the one for the given scenario
    fn in_test_dir(&mut self, scenario: &str) -> &mut Self;
}

impl CommandExt for Command {
    fn in_test_dir(&mut self, scenario: &str) -> &mut Self {
        self.current_dir(format!("integration-tests/quiet_option/{scenario}"))
    }
}
