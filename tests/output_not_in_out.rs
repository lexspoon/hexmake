use assert_cmd::Command;
use assert_cmd::cargo_bin;
use predicates::str::is_match;

#[test]
fn test_basics() {
    // Clear the output directory and cache
    let _ = fs_err::remove_dir_all("integration-tests/output_not_in_out/out");
    let _ = fs_err::remove_dir_all("integration-tests/output_not_in_out/.hex");

    // Try to build; it should error out
    hexmake_command()
        .in_test_dir()
        .arg("main")
        .assert()
        .code(2)
        .stderr(is_match("Error: Output `lib.o` is not in `out/`").unwrap());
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
    /// Set the current directory to the one for this example
    fn in_test_dir(&mut self) -> &mut Self;
}

impl CommandExt for Command {
    fn in_test_dir(&mut self) -> &mut Self {
        self.current_dir("integration-tests/output_not_in_out")
    }
}
