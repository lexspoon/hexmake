//! Style checks that apply to every file checked into Git,
//! whatever its language.

use std::path::Path;
use std::process::Command;

use fs_err as fs;

/// All checked-in files must be plain 7-bit ASCII and must not
/// contain hard tabs.
#[test]
fn test_ascii_without_tabs() {
    let mut violations: Vec<String> = Vec::new();

    for path in checked_in_files() {
        let contents = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(&path)).unwrap();
        let contents = String::from_utf8_lossy(&contents);

        for (line_index, line) in contents.lines().enumerate() {
            for (column_index, c) in line.chars().enumerate() {
                let problem = if c == '\t' {
                    "hard tab".to_string()
                } else if !c.is_ascii() {
                    // Bytes that are not valid UTF-8 show up as U+FFFD
                    format!("non-ASCII character U+{:04X} '{c}'", c as u32)
                } else {
                    continue;
                };
                violations.push(format!(
                    "{path}:{}:{}: {problem}",
                    line_index + 1,
                    column_index + 1
                ));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "Checked-in files must be 7-bit ASCII without hard tabs:\n{}",
        violations.join("\n")
    );
}

/// The paths of the files checked into Git, relative to the top of the
/// repository. Files that are deleted in the working tree, and symbolic
/// links, are left out.
fn checked_in_files() -> Vec<String> {
    let top_level = env!("CARGO_MANIFEST_DIR");
    let output = Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(top_level)
        .output()
        .expect("could not run `git ls-files`");
    assert!(
        output.status.success(),
        "`git ls-files` failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    String::from_utf8(output.stdout)
        .unwrap()
        .split('\0')
        .filter(|path| !path.is_empty())
        .filter(|path| {
            let full_path = Path::new(top_level).join(path);
            full_path.is_file() && !full_path.is_symlink()
        })
        .map(|path| path.to_string())
        .collect()
}
