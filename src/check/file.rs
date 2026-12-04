use std::collections::{BTreeMap, BTreeSet};

use crate::ast::hex_path::HexPath;
use crate::ast::hexmake_file::{HexmakeFile, RuleName};
use crate::error::{Error, bad_request};

/// Check that a Hexmake file is valid
pub fn check_file(hexmake_file: &HexmakeFile) -> Result<(), Error> {
    let mut rule_names: BTreeSet<&RuleName> = BTreeSet::new();
    let mut rule_for_output: BTreeMap<&HexPath, &RuleName> = BTreeMap::new();

    for rule in &hexmake_file.rules {
        if !rule_names.insert(&rule.name) {
            return Err(bad_request!(
                "Rule `{}` is defined more than once",
                rule.name
            ));
        }

        for output in &rule.outputs {
            if !output.starts_with("out/") {
                return Err(bad_request!("Output `{}` is not in `out/`", output));
            }

            if let Some(other_rule) = rule_for_output.insert(output, &rule.name) {
                if *other_rule == rule.name {
                    return Err(bad_request!(
                        "Rule `{}` lists output `{}` more than once",
                        rule.name,
                        output
                    ));
                }
                return Err(bad_request!(
                    "Output `{}` is produced by both rule `{}` and rule `{}`",
                    output,
                    other_rule,
                    rule.name
                ));
            }
        }

        if rule.name.starts_with("out/") {
            return Err(bad_request!(
                "Rule `{}` has a name starting with `out/`",
                rule.name
            ));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_check_file() {
        // Valid file
        assert_eq!(
            check_helper(
                r#"{
                    "environ": [],
                    "rules": [
                        {
                            "name": "foo",
                            "outputs": ["out/foo"],
                            "inputs": [],
                            "commands": ["touch out/foo"]
                        }
                    ]
                }"#
            ),
            ""
        );

        // Output that is not in out/
        assert_eq!(
            check_helper(
                r#"{
                    "environ": [],
                    "rules": [
                        {
                            "name": "foo",
                            "outputs": ["target/foo"],
                            "inputs": [],
                            "commands": ["touch target/foo"]
                        }
                    ]
                }"#
            ),
            "Output `target/foo` is not in `out/`"
        );

        // Rule that starts with out/
        assert_eq!(
            check_helper(
                r#"{
                    "environ": [],
                    "rules": [
                        {
                            "name": "out/foo",
                            "outputs": ["out/foo"],
                            "inputs": [],
                            "commands": ["touch out/foo"]
                        }
                    ]
                }"#
            ),
            "Rule `out/foo` has a name starting with `out/`"
        );

        // Two rules with the same name
        assert_eq!(
            check_helper(
                r#"{
                    "rules": [
                        {
                            "name": "foo",
                            "outputs": ["out/foo1"],
                            "inputs": [],
                            "commands": ["touch out/foo1"]
                        },
                        {
                            "name": "foo",
                            "outputs": ["out/foo2"],
                            "inputs": [],
                            "commands": ["touch out/foo2"]
                        }
                    ]
                }"#
            ),
            "Rule `foo` is defined more than once"
        );

        // Two rules that produce the same output
        assert_eq!(
            check_helper(
                r#"{
                    "rules": [
                        {
                            "name": "foo",
                            "outputs": ["out/foo", "out/shared"],
                            "inputs": [],
                            "commands": ["touch out/foo out/shared"]
                        },
                        {
                            "name": "bar",
                            "outputs": ["out/bar", "out/shared"],
                            "inputs": [],
                            "commands": ["touch out/bar out/shared"]
                        }
                    ]
                }"#
            ),
            "Output `out/shared` is produced by both rule `foo` and rule `bar`"
        );

        // One rule that lists the same output twice
        assert_eq!(
            check_helper(
                r#"{
                    "rules": [
                        {
                            "name": "foo",
                            "outputs": ["out/foo", "out/foo"],
                            "inputs": [],
                            "commands": ["touch out/foo"]
                        }
                    ]
                }"#
            ),
            "Rule `foo` lists output `out/foo` more than once"
        );
    }

    /// Run check_file on a hexmake file and return
    /// the error or an empty string
    fn check_helper(content: &str) -> String {
        let hexmake_file = serde_json::from_str(content).unwrap();
        match check_file(&hexmake_file) {
            Ok(()) => String::new(),
            Err(error) => error.to_string(),
        }
    }
}
