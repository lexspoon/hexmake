use crate::ast::hexmake_file::RuleName;
use crate::quiet::Quiet;
use std::cell::RefCell;
use std::io;
use std::process::Output;
use std::sync::{Arc, Mutex};

/// Logging facility for command output
#[derive(Clone)]
pub struct CommandLogger {
    state: Arc<Mutex<RefCell<CommandLoggerState>>>,
}

struct CommandLoggerState {
    // Whether an error has occurred so far
    error_occurred: bool,

    // Whether to suppress output from successful commands
    quiet: Quiet,
}

impl CommandLogger {
    pub fn new(quiet: Quiet) -> CommandLogger {
        CommandLogger {
            state: Arc::new(Mutex::new(RefCell::new(CommandLoggerState {
                error_occurred: false,
                quiet,
            }))),
        }
    }

    /// Log the output that results from the given command. Suppress
    /// output from successful commands if there have been any non-successful commands,
    /// or if quiet mode is enabled. Output from failed commands is always printed.
    pub fn log_output(&self, output: &Output, rule_name: &RuleName) -> Result<(), io::Error> {
        let state = self.state.lock().unwrap();
        state.borrow_mut().log_output(output, rule_name)
    }
}

impl CommandLoggerState {
    pub fn log_output(&mut self, output: &Output, rule_name: &RuleName) -> Result<(), io::Error> {
        // Update the cumulative error status
        self.error_occurred |= !output.status.success();

        // Print this command's output if this command was itself an error,
        // or if there are no errors at all and quiet mode is off.
        let print_output = if output.status.success() {
            !self.error_occurred && !self.quiet.is_quiet()
        } else {
            true
        };
        if print_output {
            // Print all buffered output
            for line in str::from_utf8(&output.stderr)
                .map_err(|_| io::Error::other("Bad UTF-8"))?
                .lines()
            {
                println!("[{rule_name}] {}", line);
            }

            for line in str::from_utf8(&output.stdout)
                .map_err(|_| io::Error::other("Bad UTF-8"))?
                .lines()
            {
                println!("[{rule_name}] {}", line);
            }
        }

        Ok(())
    }
}
