use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use crate::ast::hex_path::HexPath;
use crate::ast::hexmake_file::{HexRule, HexmakeFile, RuleName};
use crate::error::{Error, bad_request};
use crate::graph::task::Task;

/// Make a plan for building the given targets.
/// The targets can be the names of outputs, the names of rules,
/// or prefixes of rule names. A prefix `foo` selects every rule
/// whose name starts with `foo/`.
pub fn plan_build(hex_file: &HexmakeFile, targets: &Vec<Arc<String>>) -> Result<BuildPlan, Error> {
    Planner::new(hex_file).plan(targets)
}

pub struct BuildPlan {
    #[allow(unused)]
    pub target_rules: BTreeSet<RuleName>,
    pub tasks: BTreeMap<RuleName, Arc<Mutex<Task>>>,
}

struct Planner {
    target_rules: BTreeSet<RuleName>,
    rule_map: BTreeMap<RuleName, Arc<HexRule>>,
    rule_by_output: BTreeMap<HexPath, Arc<HexRule>>,
    /// For each prefix of a rule name that is followed by a slash, the rules
    /// with that prefix. A rule named `test/unit/foo` is listed under both
    /// `test` and `test/unit`.
    rules_by_prefix: BTreeMap<String, Vec<Arc<HexRule>>>,
    task_for_rule: BTreeMap<RuleName, Arc<Mutex<Task>>>,
}

impl Planner {
    fn new(hex_file: &HexmakeFile) -> Self {
        let target_rules: BTreeSet<RuleName> = BTreeSet::new();
        let mut rule_map = BTreeMap::new();
        let mut rule_by_output = BTreeMap::new();
        let mut rules_by_prefix: BTreeMap<String, Vec<Arc<HexRule>>> = BTreeMap::new();

        for rule in &hex_file.rules {
            rule_map.insert(rule.name.clone(), rule.clone());
            for output in &rule.outputs {
                rule_by_output.insert(output.clone(), rule.clone());
            }
            for (slash_index, _) in rule.name.match_indices('/') {
                rules_by_prefix
                    .entry(rule.name[..slash_index].to_string())
                    .or_default()
                    .push(rule.clone());
            }
        }

        let task_for_rule = BTreeMap::new();
        Self {
            target_rules,
            rule_map,
            rule_by_output,
            rules_by_prefix,
            task_for_rule,
        }
    }

    fn plan(mut self, targets: &Vec<Arc<String>>) -> Result<BuildPlan, Error> {
        for target in targets {
            let target_rule_names = self.plan_one_target(target, &BTreeSet::new())?;
            self.target_rules.extend(target_rule_names);
        }

        Ok(BuildPlan {
            target_rules: self.target_rules,
            tasks: self.task_for_rule,
        })
    }

    /// Plan the build for one target, updating the fields of the
    /// planner as it goes. Return the names of the rules for building
    /// the one requested target.
    fn plan_one_target(
        &mut self,
        target: &Arc<String>,
        rules_in_progress: &BTreeSet<RuleName>,
    ) -> Result<Vec<RuleName>, Error> {
        let target_as_path = HexPath::try_from(target.as_str()).unwrap();
        let rules = self.rule_for_target(target, target_as_path)?;

        for rule in &rules {
            if rules_in_progress.contains(&rule.name) {
                return Err(bad_request!("Rule cycle involving rule `{}`", rule.name));
            }

            if !self.task_for_rule.contains_key(&rule.name) {
                self.plan_task_for_rule(rule, rules_in_progress)?;
            }
        }

        Ok(rules.iter().map(|rule| rule.name.clone()).collect())
    }

    /// Build a task for this rule. Recursively plan
    /// and build tasks for its dependencies, too.
    fn plan_task_for_rule(
        &mut self,
        rule: &Arc<HexRule>,
        rules_in_progress: &BTreeSet<RuleName>,
    ) -> Result<(), Error> {
        let mut rules_in_progress = rules_in_progress.clone();
        rules_in_progress.insert(rule.name.clone());

        // Make a new task
        let task = Arc::new(Mutex::new(Task::new(rule.clone())));

        // Add subtasks for inputs
        for input in &rule.inputs {
            if input.is_output() {
                for input_rule_name in self.plan_one_target(&input.path, &rules_in_progress)? {
                    let sub_task = &self.task_for_rule[&input_rule_name];
                    Task::add_dependency(&task, sub_task);
                }
            }
        }

        self.task_for_rule.insert(rule.name.clone(), task);

        Ok(())
    }

    /// Choose the rules that should run for the given target specified by the caller.
    /// The priority order is:
    /// 1. If it's an output, then find the rule that produces that output.
    ///    Anything starting with "out/" is an output.
    /// 2. If it's the name of a rule, then return that rule.
    /// 3. If it's a prefix of rule names, followed by a slash, then return
    ///    all rules with that prefix.
    fn rule_for_target(
        &self,
        target: &Arc<String>,
        target_as_path: HexPath,
    ) -> Result<Vec<Arc<HexRule>>, Error> {
        // If it's an output, then find the rule that builds it
        if target_as_path.is_output() {
            return match self.rule_by_output.get(&target_as_path) {
                Some(rule) => Ok(vec![rule.clone()]),
                None => Err(bad_request!("No rule exists to build `{target}`")),
            };
        }

        // Check if it's a rule name
        if let Some(rule) = self.rule_map.get(&RuleName::from(target)) {
            return Ok(vec![rule.clone()]);
        }

        // Check if it's a prefix of rule names
        if let Some(rules) = self.rules_by_prefix.get(target.as_str()) {
            return Ok(rules.clone());
        }

        Err(bad_request!("No rule exists named `{target}`"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use indoc::indoc;
    use itertools::join;
    use pretty_assertions::assert_eq;

    #[test]
    fn test_basics() {
        let hexmake_file = foo_bar_hexmake_file();

        let build_plan = plan_build(
            &hexmake_file,
            &vec!["foo".to_string().into(), "bar".to_string().into()],
        );

        assert_eq!(
            build_plan_summary(&build_plan),
            indoc! {r"
              Task: bar
                Depends on tasks: bar.o
              Task: bar.o
                Used by tasks: bar
              Task: foo
                Depends on tasks: foo.o
              Task: foo.o
                Used by tasks: foo
            "}
        );

        check_build_plan(&build_plan)
    }

    #[test]
    fn test_reuse_tasks() {
        let hexmake_file = foo_bar_hexmake_file();

        // foo.o and then foo
        let build_plan = plan_build(
            &hexmake_file,
            &vec!["foo.o".to_string().into(), "foo".to_string().into()],
        );

        assert_eq!(
            build_plan_summary(&build_plan),
            indoc! {r"
              Task: foo
                Depends on tasks: foo.o
              Task: foo.o
                Used by tasks: foo
            "}
        );

        check_build_plan(&build_plan)
    }

    #[test]
    fn test_skip_top_level_tasks_already_made() {
        let hexmake_file = foo_bar_hexmake_file();

        // foo and then foo.o
        let build_plan = plan_build(
            &hexmake_file,
            &vec!["foo".to_string().into(), "foo.o".to_string().into()],
        );
        assert_eq!(
            build_plan_summary(&build_plan),
            indoc! {r"
              Task: foo
                Depends on tasks: foo.o
              Task: foo.o
                Used by tasks: foo
            "}
        );

        check_build_plan(&build_plan)
    }

    #[test]
    fn test_rule_with_multiple_outputs() {
        let hexmake_file = parse_hexmake_file(indoc! {r#"
            {
              "rules": [
                {
                  "name": "foo",
                  "outputs": ["out/foo"],
                  "inputs": ["out/foo.c", "out/bar.c"],
                  "commands": ["gcc -o out/foo out/foo.c out/bar.c"]
                },
                {
                  "name": "gensources",
                  "outputs": ["out/foo.c", "out/bar.c"],
                  "inputs": [],
                  "commands": ["scripts/gensources"]
                }
              ]
            }
        "#});

        let build_plan = plan_build(&hexmake_file, &vec!["foo".to_string().into()]);

        assert_eq!(
            build_plan_summary(&build_plan),
            indoc! {r"
              Task: foo
                Depends on tasks: gensources
              Task: gensources
                Used by tasks: foo
            "}
        );

        check_build_plan(&build_plan);
    }

    #[test]
    fn test_no_such_output() {
        let hexmake_file = foo_bar_hexmake_file();

        let build_plan = plan_build(&hexmake_file, &vec!["out/bogus".to_string().into()]);

        assert_eq!(
            build_plan_summary(&build_plan),
            "No rule exists to build `out/bogus`"
        );

        check_build_plan(&build_plan)
    }

    #[test]
    fn test_no_such_rule() {
        let hexmake_file = foo_bar_hexmake_file();

        let build_plan = plan_build(&hexmake_file, &vec!["bogus".to_string().into()]);

        assert_eq!(
            build_plan_summary(&build_plan),
            "No rule exists named `bogus`"
        );

        check_build_plan(&build_plan)
    }

    #[test]
    fn test_cycle() {
        let hexmake_file = parse_hexmake_file(indoc! {r#"
            {
              "rules": [
                {
                  "name": "foo",
                  "outputs": ["out/foo"],
                  "inputs": ["out/bar"],
                  "commands": ["echo foo"]
                },
                {
                  "name": "bar",
                  "outputs": ["out/bar"],
                  "inputs": ["out/foo"],
                  "commands": ["echo bar"]
                }
              ]
            }
        "#});

        let build_plan = plan_build(&hexmake_file, &vec!["foo".to_string().into()]);

        assert_eq!(
            build_plan_summary(&build_plan),
            "Rule cycle involving rule `foo`"
        );
    }

    #[test]
    fn test_rule_for_target() {
        let hexmake_file = prefix_hexmake_file();
        let planner = Planner::new(&hexmake_file);
        let rules_for = |target: &str| -> String {
            let target: Arc<String> = Arc::new(target.to_string());
            let target_as_path = HexPath::try_from(target.as_str()).unwrap();
            match planner.rule_for_target(&target, target_as_path) {
                Ok(rules) => join(rules.iter().map(|rule| &rule.name), ", "),
                Err(error) => error.to_string(),
            }
        };

        // An output
        assert_eq!(rules_for("out/test/test1"), "test/test1");
        assert_eq!(
            rules_for("out/bogus"),
            "No rule exists to build `out/bogus`"
        );

        // A rule name
        assert_eq!(rules_for("test/test1"), "test/test1");

        // A prefix, including rules nested more deeply
        assert_eq!(rules_for("test"), "test/test1, test/test2, test/slow/test3");
        assert_eq!(rules_for("test/slow"), "test/slow/test3");

        // A rule name that is also a prefix selects only the rule
        assert_eq!(rules_for("lint"), "lint");

        // Neither a rule name nor a prefix
        assert_eq!(rules_for("bogus"), "No rule exists named `bogus`");
        assert_eq!(rules_for("tes"), "No rule exists named `tes`");
    }

    #[test]
    fn test_plan_prefix() {
        let hexmake_file = prefix_hexmake_file();

        let build_plan = plan_build(&hexmake_file, &vec!["test".to_string().into()]);

        assert_eq!(
            build_plan_summary(&build_plan),
            indoc! {r"
              Task: lib
                Used by tasks: test/test1, test/test2, test/slow/test3
              Task: test/slow/test3
                Depends on tasks: lib
              Task: test/test1
                Depends on tasks: lib
              Task: test/test2
                Depends on tasks: lib
            "}
        );
        assert_eq!(
            join(&build_plan.as_ref().unwrap().target_rules, ", "),
            "test/slow/test3, test/test1, test/test2"
        );

        check_build_plan(&build_plan)
    }

    /// A Hexmake file with rules grouped by prefix
    fn prefix_hexmake_file() -> HexmakeFile {
        parse_hexmake_file(indoc! {r#"
            {
              "rules": [
                {
                  "name": "lib",
                  "outputs": ["out/lib"],
                  "inputs": [],
                  "commands": ["touch out/lib"]
                },
                {
                  "name": "test/test1",
                  "outputs": ["out/test/test1"],
                  "inputs": ["out/lib"],
                  "commands": ["touch out/test/test1"]
                },
                {
                  "name": "test/test2",
                  "outputs": ["out/test/test2"],
                  "inputs": ["out/lib"],
                  "commands": ["touch out/test/test2"]
                },
                {
                  "name": "test/slow/test3",
                  "outputs": ["out/test/slow/test3"],
                  "inputs": ["out/lib"],
                  "commands": ["touch out/test/slow/test3"]
                },
                {
                  "name": "lint",
                  "outputs": ["out/lint"],
                  "inputs": [],
                  "commands": ["touch out/lint"]
                },
                {
                  "name": "lint/extra",
                  "outputs": ["out/lint/extra"],
                  "inputs": [],
                  "commands": ["touch out/lint/extra"]
                }
              ]
            }
        "#})
    }

    /// A Hexmake file that compiles two C files into two binaries
    fn foo_bar_hexmake_file() -> HexmakeFile {
        parse_hexmake_file(indoc! {r#"
            {
              "rules": [
                {
                  "name": "foo",
                  "outputs": ["out/foo"],
                  "inputs": ["out/foo.o"],
                  "commands": ["gcc -o out/foo out/foo.o"]
                },
                {
                  "name": "foo.o",
                  "outputs": ["out/foo.o"],
                  "inputs": ["foo.c"],
                  "commands": ["gcc -o out/foo.o out/foo.c"]
                },
                {
                  "name": "bar",
                  "outputs": ["out/bar"],
                  "inputs": ["out/bar.o"],
                  "commands": ["gcc -o out/bar out/bar.o"]
                },
                {
                  "name": "bar.o",
                  "outputs": ["out/bar.o"],
                  "inputs": ["bar.c"],
                  "commands": ["gcc -o out/bar.o out/bar.c"]
                }
              ]
            }
        "#})
    }

    /// Parse a Hexmake file from JSON source
    #[track_caller]
    fn parse_hexmake_file(source: &str) -> HexmakeFile {
        serde_json::from_str(source).unwrap()
    }

    /// Generate a string summary of a build plan for testing
    fn build_plan_summary(build_plan: &Result<BuildPlan, Error>) -> String {
        let build_plan = match build_plan {
            Ok(build_plan) => build_plan,
            Err(error) => return error.to_string(),
        };

        let mut result = String::new();
        for task in build_plan.tasks.values() {
            let task = task.lock().unwrap();
            result.push_str(&format!("Task: {}\n", task.rule_name()));
            if !task.depends_on.is_empty() {
                result.push_str(&format!(
                    "  Depends on tasks: {}\n",
                    task_list_summary(&task.depends_on),
                ));
            }
            if !task.used_by.is_empty() {
                result.push_str(&format!(
                    "  Used by tasks: {}\n",
                    task_list_summary(&task.used_by)
                ));
            }
        }
        result
    }

    /// Summarize a list of tasks by combining their rule names between commas
    fn task_list_summary(tasks: &[Arc<Mutex<Task>>]) -> String {
        join(tasks.iter().map(|t| t.lock().unwrap().rule_name()), ", ")
    }

    /// Internal consistency checks for a build plan
    #[track_caller]
    fn check_build_plan(build_plan: &Result<BuildPlan, Error>) {
        let build_plan = match build_plan {
            Ok(build_plan) => build_plan,
            Err(_error) => return,
        };

        for task in build_plan.tasks.values() {
            let rule_name = { task.lock().unwrap().rule_name() };

            // Check that deps and used_by are inverses
            for dep in &{ task.lock().unwrap().depends_on.clone() } {
                assert!(
                    dep.lock()
                        .unwrap()
                        .used_by
                        .iter()
                        .any(|t| t.lock().unwrap().rule_name() == rule_name)
                );
            }

            for used_by in &{ task.lock().unwrap().used_by.clone() } {
                assert!(
                    used_by.lock().unwrap().depends_on.iter().any(|t| t
                        .lock()
                        .unwrap()
                        .rule_name()
                        == rule_name)
                );
            }
        }
    }
}
