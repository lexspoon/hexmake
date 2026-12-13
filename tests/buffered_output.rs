use assert_cmd::Command;
use assert_cmd::cargo_bin;
use fs_err as fs;
use indoc::indoc;
use pretty_assertions::assert_eq;
use regex::Regex;

#[test]
fn test_buffered_output_no_interleaving() {
    // Clear the output directory and cache
    let _ = fs::remove_dir_all("integration-tests/buffered_output/out");
    let _ = fs::remove_dir_all("integration-tests/buffered_output/.hex");

    // Run hexmake to build all three rules in parallel.
    let result = hexmake_command()
        .in_test_dir()
        .arg("rule1")
        .arg("rule2")
        .arg("rule3")
        .assert()
        .success()
        .stdout("");

    let output = result.get_output();

    // The output for each command should be grouped up. For example,
    // rule1-line1 through rule1-line3 should be together in the output.
    // The three commands start in parallel, in no fixed order, and their
    // times vary, so normalize those.
    let stderr = String::from_utf8(output.stderr.clone()).unwrap();
    let stderr = Regex::new(".rule.. Running: sleep.*")
        .unwrap()
        .replace_all(&stderr, "[ruleN] Running: sleep ...");
    let stderr = Regex::new("Ran in [0-9]+ms")
        .unwrap()
        .replace_all(&stderr, "Ran in T")
        .to_string();
    assert_eq!(
        stderr,
        indoc! {r"
                [ruleN] Running: sleep ...
                [ruleN] Running: sleep ...
                [ruleN] Running: sleep ...
                [rule1] Ran in T: sleep 0.05; echo rule1-line1; echo rule1-line2; echo rule1-line3
                rule1-line1
                rule1-line2
                rule1-line3
                [rule1] Running: touch out/rule1.txt
                [rule1] Ran in T: touch out/rule1.txt
                [rule2] Ran in T: sleep 0.10; echo rule2-line1; echo rule2-line2; echo rule2-line3
                rule2-line1
                rule2-line2
                rule2-line3
                [rule2] Running: touch out/rule2.txt
                [rule2] Ran in T: touch out/rule2.txt
                [rule3] Ran in T: sleep 0.15; echo rule3-line1; echo rule3-line2; echo rule3-line3
                rule3-line1
                rule3-line2
                rule3-line3
                [rule3] Running: touch out/rule3.txt
                [rule3] Ran in T: touch out/rule3.txt
        "},
    );

    // Verify output files were created
    assert!(fs::metadata("integration-tests/buffered_output/out/rule1.txt").is_ok());
    assert!(fs::metadata("integration-tests/buffered_output/out/rule2.txt").is_ok());
    assert!(fs::metadata("integration-tests/buffered_output/out/rule3.txt").is_ok());
}

/// A command for running `hexmake`, unaffected by the developer's own
/// HEXMAKE_PROGRESS setting
fn hexmake_command() -> Command {
    let mut command = Command::new(cargo_bin!());
    command.env_remove("HEXMAKE_PROGRESS");
    command
}

/// Extensions to Command for this test
trait CommandExt {
    /// Set the current directory to the one for this test
    fn in_test_dir(&mut self) -> &mut Self;
}

impl CommandExt for Command {
    fn in_test_dir(&mut self) -> &mut Self {
        self.current_dir("integration-tests/buffered_output")
    }
}
