//! All of Hexmake's output while it runs: lines that stay in the log, plus,
//! in the live modes, status lines at the bottom of the terminal that are
//! erased and redrawn as the build progresses.
//!
//! The status lines are drawn with plain VT100 codes: move the cursor up,
//! erase to the end of the screen, and print the new lines. Scroll regions
//! are not used. See doc/development/design-docs/progress-reporting.md.

use std::collections::BTreeMap;
use std::env;
use std::fmt::{Display, Write as _};
use std::io::{self, IsTerminal, Write};
use std::panic;
use std::process::{Output, exit};
use std::sync::{Mutex, MutexGuard, OnceLock, TryLockError};
use std::time::{Duration, Instant};

use clap::ValueEnum;

use crate::ast::hexmake_file::RuleName;

/// The modes for `--progress`
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ProgressMode {
    /// `live` when stderr is a terminal, otherwise `plain`
    Auto,
    /// Print each command as it starts, and its output when it finishes
    Plain,
    /// Print nothing unless an error occurs
    Quiet,
    /// Like `plain`, plus status lines showing what is running
    Live,
    /// Status lines only, plus any errors
    LiveQuiet,
}

/// The environment variable that sets the default `--progress` mode
pub const PROGRESS_ENV_VAR: &str = "HEXMAKE_PROGRESS";

impl ProgressMode {
    /// Choose the mode from the command line and the value of the
    /// HEXMAKE_PROGRESS environment variable, if set. The command line wins.
    /// Returns an error message if the variable has a bad value.
    pub fn choose(
        quiet: bool,
        progress: Option<ProgressMode>,
        env_value: Option<&str>,
    ) -> Result<ProgressMode, String> {
        if quiet {
            return Ok(ProgressMode::Quiet);
        }
        if let Some(progress) = progress {
            return Ok(progress);
        }
        match env_value {
            None | Some("") => Ok(ProgressMode::Auto),
            Some(value) => ProgressMode::from_str(value, false).map_err(|_| {
                let names: Vec<String> = ProgressMode::value_variants()
                    .iter()
                    .filter_map(|mode| mode.to_possible_value())
                    .map(|value| value.get_name().to_string())
                    .collect();
                format!(
                    "Invalid value `{value}` in {PROGRESS_ENV_VAR}; expected one of: {}",
                    names.join(", ")
                )
            }),
        }
    }

    /// Replace `auto` with the mode it stands for right now
    fn resolve(self) -> ProgressMode {
        if self != ProgressMode::Auto {
            return self;
        }
        let smart_terminal = match env::var("TERM") {
            Ok(term) => !term.is_empty() && term != "dumb",
            Err(_) => false,
        };
        if smart_terminal && io::stderr().is_terminal() {
            ProgressMode::Live
        } else {
            ProgressMode::Plain
        }
    }

    /// Whether to draw status lines
    fn is_live(self) -> bool {
        matches!(self, ProgressMode::Live | ProgressMode::LiveQuiet)
    }

    /// Whether to leave out everything but errors from the log
    fn is_quiet(self) -> bool {
        matches!(self, ProgressMode::Quiet | ProgressMode::LiveQuiet)
    }
}

/// The one console for the process. It is global so that the Control-C
/// handler and the panic hook can erase the status lines.
static CONSOLE: OnceLock<Console> = OnceLock::new();

/// How often to redraw the status lines when nothing else happens,
/// so that the running times advance
pub const TICK_INTERVAL: Duration = Duration::from_millis(100);

/// The terminal size to assume if it can't be read
const DEFAULT_TERMINAL_SIZE: (usize, usize) = (80, 24);

/// All console output. Every method takes `&self`, so that worker
/// threads can share it.
pub struct Console {
    mode: ProgressMode,
    state: Mutex<ConsoleState>,
}

struct ConsoleState {
    /// The command that each running rule is on now
    running: BTreeMap<RuleName, RunningCommand>,
    total_rules: usize,
    done_rules: usize,
    /// When the build started, or None if no build is in progress
    build_start: Option<Instant>,
    /// Whether any command or rule has failed. After that, the output of
    /// successful commands is left out, so that the error is easy to find.
    error_occurred: bool,
    /// How many status lines are on the screen now
    lines_drawn: usize,
    last_draw: Instant,
    /// A message to show instead of build status, such as
    /// waiting for a lock
    waiting_message: Option<String>,
}

struct RunningCommand {
    command: String,
    started: Instant,
}

impl Console {
    /// Create the console for this process, and install a Control-C handler
    /// and a panic hook that erase the status lines. Call this once.
    pub fn install(mode: ProgressMode) -> io::Result<&'static Console> {
        let console = Console {
            mode: mode.resolve(),
            state: Mutex::new(ConsoleState {
                running: BTreeMap::new(),
                total_rules: 0,
                done_rules: 0,
                build_start: None,
                error_occurred: false,
                lines_drawn: 0,
                last_draw: Instant::now(),
                waiting_message: None,
            }),
        };
        if CONSOLE.set(console).is_err() {
            panic!("Console::install was called twice");
        }
        let console = CONSOLE.get().unwrap();

        ctrlc::set_handler(|| CONSOLE.get().unwrap().interrupted()).map_err(io::Error::other)?;

        // A panic in any thread ends Hexmake. Otherwise, a worker that panics
        // would leave the build waiting forever for its rule to finish.
        let default_hook = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            CONSOLE.get().unwrap().erase_for_panic();
            default_hook(info);
            exit(101);
        }));

        Ok(console)
    }

    /// Show that Hexmake is waiting for something before it can start
    pub fn waiting(&self, message: &str) {
        let mut state = self.state();
        if self.mode.is_live() {
            state.waiting_message = Some(message.to_string());
            self.emit(&mut state, "");
        } else if !self.mode.is_quiet() {
            self.emit(&mut state, &format!("{message}\n"));
        }
    }

    /// Stop showing the message from `waiting`
    pub fn done_waiting(&self) {
        let mut state = self.state();
        if state.waiting_message.take().is_some() {
            self.emit(&mut state, "");
        }
    }

    /// Start showing build status. The status lines are erased when
    /// the returned guard is dropped.
    pub fn start_build(&self, total_rules: usize) -> BuildGuard<'_> {
        let mut state = self.state();
        state.total_rules = total_rules;
        state.done_rules = 0;
        state.build_start = Some(Instant::now());
        self.emit(&mut state, "");
        BuildGuard { console: self }
    }

    /// A rule's outputs were retrieved from the cache
    pub fn rule_cached(&self, rule: &RuleName) {
        let mut state = self.state();
        state.done_rules += 1;
        let text = if self.mode.is_quiet() {
            String::new()
        } else {
            format!("[{rule}] Used cached results\n")
        };
        self.emit(&mut state, &text);
    }

    /// A rule started running one of its commands
    pub fn command_started(&self, rule: &RuleName, command: &str) {
        let mut state = self.state();
        state.running.insert(
            rule.clone(),
            RunningCommand {
                command: command.to_string(),
                started: Instant::now(),
            },
        );
        let text = if self.mode == ProgressMode::Plain {
            format!("[{rule}] Running: {command}\n")
        } else {
            String::new()
        };
        self.emit(&mut state, &text);
    }

    /// A command finished. Print the command and its output, unless the
    /// mode or an earlier error says to leave them out. The output of a
    /// failed command is always printed.
    pub fn command_finished(
        &self,
        rule: &RuleName,
        command: &str,
        output: &Output,
        elapsed: Duration,
    ) {
        let mut state = self.state();
        let success = output.status.success();
        state.error_occurred |= !success;

        let mut text = String::new();
        if !success || !(self.mode.is_quiet() || state.error_occurred) {
            let elapsed = format_duration(elapsed, false);
            if success {
                writeln!(text, "[{rule}] Ran in {elapsed}: {command}").unwrap();
            } else {
                writeln!(text, "[{rule}] Failed after {elapsed}: {command}").unwrap();
            }
            for stream in [&output.stderr, &output.stdout] {
                for line in String::from_utf8_lossy(stream).lines() {
                    writeln!(text, "{line}").unwrap();
                }
            }
        }
        self.emit(&mut state, &text);
    }

    /// A rule finished building successfully
    pub fn rule_finished(&self, rule: &RuleName) {
        let mut state = self.state();
        state.running.remove(rule);
        state.done_rules += 1;
        self.emit(&mut state, "");
    }

    /// A rule failed. Errors are always printed.
    pub fn rule_failed(&self, rule: &RuleName, error: &dyn Display) {
        let mut state = self.state();
        state.running.remove(rule);
        state.error_occurred = true;
        self.emit(&mut state, &format!("[{rule}] {error}\n"));
    }

    /// Redraw the status lines if they are due, so that the running
    /// times advance even when no events arrive
    pub fn tick(&self) {
        if !self.mode.is_live() {
            return;
        }
        let mut state = self.state();
        if state.last_draw.elapsed() >= TICK_INTERVAL {
            self.emit(&mut state, "");
        }
    }

    /// Print an error. Errors are always printed.
    pub fn error(&self, error: &dyn Display) {
        let mut state = self.state();
        self.emit(&mut state, &format!("{error}\n"));
    }

    /// Lock the state. If another thread panicked while holding the lock,
    /// carry on anyway; the panic hook is about to end the process.
    fn state(&self) -> MutexGuard<'_, ConsoleState> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }

    /// Write `text`, which must be empty or end with a newline, to stderr.
    /// In the live modes, erase the status lines first and redraw them
    /// after, all in one write, so that the screen does not flicker.
    fn emit(&self, state: &mut ConsoleState, text: &str) {
        let mut out = String::new();
        if self.mode.is_live() {
            erase(state, &mut out);
        }
        out.push_str(text);
        if self.mode.is_live() {
            let (width, height) = terminal_size();
            let mut lines = status_lines(state, Instant::now(), width, height);
            // The last line is the "[status]" line. Show it in inverse
            // video, so it stands apart from the log above it. The running
            // lines above it are dimmed, so they read as temporary.
            if let Some((last, running)) = lines.split_last_mut() {
                *last = inverse_bar(last, width);
                for line in running {
                    *line = dim(line);
                }
            }
            out.push_str(&lines.join("\n"));
            state.lines_drawn = lines.len();
            state.last_draw = Instant::now();
        }
        write_stderr(&out);
    }

    /// Erase the status lines at the end of a build
    fn finish_build(&self) {
        let mut state = self.state();
        state.build_start = None;
        state.running.clear();
        self.emit(&mut state, "");
    }

    /// Handle Control-C: erase the status lines and exit
    fn interrupted(&self) -> ! {
        let mut state = self.state();
        let mut out = String::new();
        erase(&mut state, &mut out);
        out.push_str("Interrupted\n");
        write_stderr(&out);
        exit(130)
    }

    /// Erase the status lines before a panic message is printed. If the
    /// lock is held, possibly by the panicking thread itself, do nothing
    /// rather than wait.
    fn erase_for_panic(&self) {
        let mut state = match self.state.try_lock() {
            Ok(state) => state,
            Err(TryLockError::Poisoned(error)) => error.into_inner(),
            Err(TryLockError::WouldBlock) => return,
        };
        let mut out = String::new();
        erase(&mut state, &mut out);
        write_stderr(&out);
    }
}

/// Erases the status lines when a build ends, on every return path
pub struct BuildGuard<'a> {
    console: &'a Console,
}

impl Drop for BuildGuard<'_> {
    fn drop(&mut self) {
        self.console.finish_build();
    }
}

/// Append the codes that erase the status lines to `out`. The cursor is
/// at the end of the last status line.
fn erase(state: &mut ConsoleState, out: &mut String) {
    if state.lines_drawn == 0 {
        return;
    }
    out.push('\r');
    if state.lines_drawn > 1 {
        write!(out, "\x1b[{}A", state.lines_drawn - 1).unwrap();
    }
    out.push_str("\x1b[J");
    state.lines_drawn = 0;
}

/// The status lines to draw, each fitted to the terminal width
fn status_lines(state: &ConsoleState, now: Instant, width: usize, height: usize) -> Vec<String> {
    let mut lines = Vec::new();

    if let Some(message) = &state.waiting_message {
        lines.push(format!("[status] {message}"));
    } else if let Some(build_start) = state.build_start {
        // Leave room for the status line and the line the cursor is on
        let max_running = height.saturating_sub(2).max(1);
        let running_count = state.running.len();
        let shown = if running_count > max_running {
            max_running - 1
        } else {
            running_count
        };
        for (rule, running) in state.running.iter().take(shown) {
            let elapsed = format_duration(now - running.started, true);
            lines.push(format!(
                "[{rule}] Running for {elapsed}: {}",
                running.command
            ));
        }
        if shown < running_count {
            lines.push(format!("... and {} more running", running_count - shown));
        }

        let waiting = state
            .total_rules
            .saturating_sub(state.done_rules + running_count);
        lines.push(format!(
            "[status] {} of {} rules done, {running_count} running, {waiting} waiting, {} elapsed",
            state.done_rules,
            state.total_rules,
            format_duration(now - build_start, true),
        ));
    }

    lines.iter().map(|line| fit_line(line, width)).collect()
}

/// The most characters to put on one terminal row. One column is left
/// free, so that the cursor never wraps.
fn max_line_length(width: usize) -> usize {
    width.saturating_sub(1).max(4)
}

/// Make a line fit on one terminal row: turn control characters such as
/// newlines into spaces, and shorten it with "..." if it is too wide.
fn fit_line(line: &str, width: usize) -> String {
    let max = max_line_length(width);
    let line: String = line
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if line.chars().count() <= max {
        line
    } else {
        let mut short: String = line.chars().take(max - 3).collect();
        short.push_str("...");
        short
    }
}

/// Show a line that already fits the terminal as a bar in inverse video:
/// pad it with spaces to the full usable width, so the bar spans the
/// terminal, and switch inverse video on before it and off after it
fn inverse_bar(line: &str, width: usize) -> String {
    let padding = max_line_length(width).saturating_sub(line.chars().count());
    format!("\x1b[7m{line}{}\x1b[27m", " ".repeat(padding))
}

/// Show a line in dim text: faint on before it, normal intensity after it
fn dim(line: &str) -> String {
    format!("\x1b[2m{line}\x1b[22m")
}

/// The width and height of the terminal that stderr goes to
fn terminal_size() -> (usize, usize) {
    match terminal_size::terminal_size_of(io::stderr()) {
        Some((width, height)) => (width.0 as usize, height.0 as usize),
        None => DEFAULT_TERMINAL_SIZE,
    }
}

/// Write to stderr. If that fails there is nowhere to report it,
/// so the error is ignored.
fn write_stderr(text: &str) {
    if text.is_empty() {
        return;
    }
    let mut stderr = io::stderr().lock();
    let _ = stderr.write_all(text.as_bytes());
    let _ = stderr.flush();
}

/// Format a duration for display, with less precision as it grows.
/// `running` is for times that are redrawn several times a second, which
/// are shown in steps of 100ms so the display doesn't flicker.
pub fn format_duration(duration: Duration, running: bool) -> String {
    let millis = duration.as_millis();
    if millis < 1000 {
        if running {
            format!("{}ms", millis / 100 * 100)
        } else {
            format!("{millis}ms")
        }
    } else if millis < 60_000 {
        let tenths = millis / 100;
        format!("{}.{}s", tenths / 10, tenths % 10)
    } else if millis < 3_600_000 {
        let seconds = millis / 1000;
        format!("{}m{:02}s", seconds / 60, seconds % 60)
    } else {
        let minutes = millis / 60_000;
        format!("{}h{:02}m", minutes / 60, minutes % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn test_choose() {
        use ProgressMode::*;

        // Nothing given
        assert_eq!(ProgressMode::choose(false, None, None), Ok(Auto));
        assert_eq!(ProgressMode::choose(false, None, Some("")), Ok(Auto));

        // The environment variable alone
        assert_eq!(ProgressMode::choose(false, None, Some("plain")), Ok(Plain));
        assert_eq!(
            ProgressMode::choose(false, None, Some("live-quiet")),
            Ok(LiveQuiet)
        );

        // The command line wins over the environment variable
        assert_eq!(
            ProgressMode::choose(false, Some(Live), Some("plain")),
            Ok(Live)
        );
        assert_eq!(ProgressMode::choose(true, None, Some("live")), Ok(Quiet));

        // A bad value in the environment variable
        assert_eq!(
            ProgressMode::choose(false, None, Some("bogus")),
            Err(
                "Invalid value `bogus` in HEXMAKE_PROGRESS; expected one of: \
                 auto, plain, quiet, live, live-quiet"
                    .to_string()
            )
        );

        // A bad value doesn't matter if the command line decides
        assert_eq!(
            ProgressMode::choose(false, Some(Plain), Some("bogus")),
            Ok(Plain)
        );
    }

    #[test]
    fn test_format_duration() {
        let ms = Duration::from_millis;

        // Milliseconds
        assert_eq!(format_duration(ms(0), false), "0ms");
        assert_eq!(format_duration(ms(1), false), "1ms");
        assert_eq!(format_duration(ms(42), false), "42ms");
        assert_eq!(format_duration(ms(999), false), "999ms");
        assert_eq!(format_duration(Duration::from_micros(1999), false), "1ms");

        // Running times are shown in steps of 100ms
        assert_eq!(format_duration(ms(42), true), "0ms");
        assert_eq!(format_duration(ms(312), true), "300ms");
        assert_eq!(format_duration(ms(999), true), "900ms");

        // Seconds, with one decimal place, rounded down
        assert_eq!(format_duration(ms(1000), false), "1.0s");
        assert_eq!(format_duration(ms(1873), false), "1.8s");
        assert_eq!(format_duration(ms(14_250), true), "14.2s");
        assert_eq!(format_duration(ms(59_999), false), "59.9s");

        // Minutes and seconds
        assert_eq!(format_duration(ms(60_000), false), "1m00s");
        assert_eq!(format_duration(ms(187_000), false), "3m07s");
        assert_eq!(format_duration(ms(3_599_999), false), "59m59s");

        // Hours and minutes
        assert_eq!(format_duration(ms(3_600_000), false), "1h00m");
        assert_eq!(format_duration(ms(3_720_000), false), "1h02m");
        assert_eq!(format_duration(ms(100 * 3_600_000), false), "100h00m");
    }

    #[test]
    fn test_fit_line() {
        assert_eq!(fit_line("short", 80), "short");
        assert_eq!(fit_line("exactly9!", 10), "exactly9!");
        assert_eq!(fit_line("exactly10!", 10), "exactl...");
        assert_eq!(fit_line("two\nlines\ttab", 80), "two lines tab");
    }

    #[test]
    fn test_dim() {
        assert_eq!(dim("[rule] Running"), "\x1b[2m[rule] Running\x1b[22m");
    }

    #[test]
    fn test_inverse_bar() {
        // Padded to one less than the width
        assert_eq!(inverse_bar("abc", 10), "\x1b[7mabc      \x1b[27m");
        // A line that already fills the row gets no padding
        assert_eq!(inverse_bar("123456789", 10), "\x1b[7m123456789\x1b[27m");
    }

    #[test]
    fn test_status_lines() {
        let start = Instant::now();
        let mut state = ConsoleState {
            running: BTreeMap::new(),
            total_rules: 10,
            done_rules: 4,
            build_start: Some(start),
            error_occurred: false,
            lines_drawn: 0,
            last_draw: start,
            waiting_message: None,
        };
        for (rule, command, seconds) in [
            ("docs", "./scripts/build-docs", 0),
            ("test/integ", "./run-tests --integration", 41),
            (
                "test/slow",
                "./run-tests --slow --seed=1234 --filter=integ",
                187,
            ),
        ] {
            state.running.insert(
                rule.into(),
                RunningCommand {
                    command: command.to_string(),
                    started: start + Duration::from_secs(189 - seconds),
                },
            );
        }
        let now = start + Duration::from_millis(189_300);

        // Everything fits
        assert_eq!(
            status_lines(&state, now, 80, 24).join("\n"),
            "[docs] Running for 300ms: ./scripts/build-docs\n\
             [test/integ] Running for 41.3s: ./run-tests --integration\n\
             [test/slow] Running for 3m07s: ./run-tests --slow --seed=1234 --filter=integ\n\
             [status] 4 of 10 rules done, 3 running, 3 waiting, 3m09s elapsed"
        );

        // A narrow, short terminal
        assert_eq!(
            status_lines(&state, now, 40, 4).join("\n"),
            "[docs] Running for 300ms: ./scripts/...\n\
             ... and 2 more running\n\
             [status] 4 of 10 rules done, 3 runni..."
        );

        // Waiting for something else
        state.waiting_message = Some("Waiting for the lock".to_string());
        assert_eq!(
            status_lines(&state, now, 80, 24).join("\n"),
            "[status] Waiting for the lock"
        );
    }
}
