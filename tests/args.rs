use assert_cmd::Command;
use assert_cmd::cargo_bin;
use indoc::indoc;
use predicates::ord::eq;
use predicates::str::is_match;
use pretty_assertions::assert_eq;

#[test]
fn test_version() {
    hexmake_command()
        .in_test_dir()
        .arg("--version")
        .assert()
        .success()
        .stdout(is_match("^hexmake [0-9.]+\n$").unwrap());
}

#[test]
fn test_help() {
    let result = hexmake_command()
        .in_test_dir()
        .arg("--help")
        .assert()
        .success();

    // Clap puts trailing blanks on some lines, which the repository's style
    // rules don't allow in this file, so compare without them
    let stdout = String::from_utf8(result.get_output().stdout.clone()).unwrap();
    let stdout: String = stdout
        .lines()
        .map(|line| format!("{}\n", line.trim_end()))
        .collect();
    assert_eq!(stdout, LONG_HELP_STRING);
}

#[test]
fn test_no_args() {
    hexmake_command()
        .in_test_dir()
        .assert()
        .code(2)
        .stderr(eq(SHORT_HELP_STRING));
}

#[test]
fn test_list_targets() {
    hexmake_command()
        .in_test_dir()
        .arg("--list-targets")
        .assert()
        .success()
        .stdout(
            is_match(indoc! {r#"
                lib.o
                main
                main.o
                out/lib.o
                out/main
                out/main.o
            "#})
            .unwrap(),
        );
}

/// A target that matches no output, rule, or prefix is a bad invocation
#[test]
fn test_unknown_target() {
    hexmake_command()
        .in_test_dir()
        .arg("bogus")
        .assert()
        .code(2)
        .stdout("")
        .stderr("Error: No rule exists named `bogus`\n");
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
        self.current_dir("integration-tests/args")
    }
}

/// The current help string the tool outputs
const LONG_HELP_STRING: &str = r#"Hexmake runs a multi-step build using caching. You give it a file describing all
the possible build steps along with their inputs and outputs. The tool will then
chain them together to produce an output, use cached results from prior builds
when possible.


Usage: hexmake [OPTIONS] [TARGETS]...

Arguments:
  [TARGETS]...
          The rules or output files to build

Options:
      --list-targets
          List available targets and exit

      --progress <PROGRESS>
          How to report progress while building. The default is `auto`

          Possible values:
          - auto:       `live` when stderr is a terminal, otherwise `plain`
          - plain:      Print each command as it starts, and its output when it finishes
          - quiet:      Print nothing unless an error occurs
          - live:       Like `plain`, plus status lines showing what is running
          - live-quiet: Status lines only, plus any errors

  -q, --quiet
          Print nothing unless an error occurs. The same as --progress=quiet

  -h, --help
          Print help (see a summary with '-h')

  -V, --version
          Print version

The tool expects a Hexmake file to exist in the current directory.
A Hexmake file looks like this:

```json
{
  "rules": [
    {
      "name": "main",
      "inputs": [
        "main.c",
      ],
      "outputs": [
        "out/main"
      ],
      "commands": [
        "cc -o out/main main.c"
      ]
    }
  ]
}
```
"#;

/// The current short help string the tool outputs
const SHORT_HELP_STRING: &str = r#"Run a multi-step build with caching

Usage: hexmake [OPTIONS] [TARGETS]...

Arguments:
  [TARGETS]...  The rules or output files to build

Options:
      --list-targets         List available targets and exit
      --progress <PROGRESS>  How to report progress while building. The default is `auto` [possible values: auto, plain, quiet, live, live-quiet]
  -q, --quiet                Print nothing unless an error occurs. The same as --progress=quiet
  -h, --help                 Print help (see more with '--help')
  -V, --version              Print version
"#;
