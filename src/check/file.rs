use std::collections::{BTreeMap, BTreeSet};

use crate::ast::hex_path::HexPath;
use crate::ast::hexmake_file::{HexmakeFile, RuleName};

/// Check that a Hexmake file is valid
pub fn check_file(hexmake_file: &HexmakeFile) -> Result<(), String> {
    let mut rule_names: BTreeSet<&RuleName> = BTreeSet::new();
    let mut rule_for_output: BTreeMap<&HexPath, &RuleName> = BTreeMap::new();

    for rule in &hexmake_file.rules {
        if !rule_names.insert(&rule.name) {
            return Err(format!("Rule `{}` is defined more than once", rule.name));
        }

        for output in &rule.outputs {
            if !output.starts_with("out/") {
                return Err(format!("Output `{}` is not in `out/`", output));
            }

            if let Some(other_rule) = rule_for_output.insert(output, &rule.name) {
                if *other_rule == rule.name {
                    return Err(format!(
                        "Rule `{}` lists output `{}` more than once",
                        rule.name, output
                    ));
                }
                return Err(format!(
                    "Output `{}` is produced by both rule `{}` and rule `{}`",
                    output, other_rule, rule.name
                ));
            }
        }

        if rule.name.starts_with("out/") {
            return Err(format!(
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
        let hexmake_file = serde_json::from_str(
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
            }"#,
        )
        .unwrap();

        assert_eq!(check_file(&hexmake_file), Ok(()));

        // Output that is not in out/
        let hexmake_file = serde_json::from_str(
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
            }"#,
        )
        .unwrap();

        assert_eq!(
            check_file(&hexmake_file),
            Err("Output `target/foo` is not in `out/`".to_string())
        );

        // Rule that starts with out/
        let hexmake_file = serde_json::from_str(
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
            }"#,
        )
        .unwrap();

        assert_eq!(
            check_file(&hexmake_file),
            Err("Rule `out/foo` has a name starting with `out/`".to_string())
        );

        // Two rules with the same name
        let hexmake_file = serde_json::from_str(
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
            }"#,
        )
        .unwrap();

        assert_eq!(
            check_file(&hexmake_file),
            Err("Rule `foo` is defined more than once".to_string())
        );

        // Two rules that produce the same output
        let hexmake_file = serde_json::from_str(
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
            }"#,
        )
        .unwrap();

        assert_eq!(
            check_file(&hexmake_file),
            Err("Output `out/shared` is produced by both rule `foo` and rule `bar`".to_string())
        );

        // One rule that lists the same output twice
        let hexmake_file = serde_json::from_str(
            r#"{
                "rules": [
                    {
                        "name": "foo",
                        "outputs": ["out/foo", "out/foo"],
                        "inputs": [],
                        "commands": ["touch out/foo"]
                    }
                ]
            }"#,
        )
        .unwrap();

        assert_eq!(
            check_file(&hexmake_file),
            Err("Rule `foo` lists output `out/foo` more than once".to_string())
        );
    }
}
