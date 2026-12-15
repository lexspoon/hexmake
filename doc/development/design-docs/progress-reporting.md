This design doc is for Hexmake to report its progress as it
goes rather than waiting for commands to finish.

There will be a new option `--progress` which accepts a progress
indication mode:

1. `auto`. Choose automatically, based on the current terminal
   capabilities and hints.
2. `plain`. The current mode: log progress as it happens, but do not
   update any previously emitted lines.
3. `quiet`. The current quiet mode.
4. `live`. Show status lines for what is running and then a log
   line once they finish.
5. `live-quiet`. A combination of the above two. Show what is running, but
   quietly erase the lines afterward.

If `--progress` is not given, the `HEXMAKE_PROGRESS` environment variable
chooses the mode, the way Buck2 has `BUCK_CONSOLE`. That lets people set
their preferred mode once, and lets CI configurations force `plain`. The
command line always wins, in this order: `-q`, then `--progress`, then
`HEXMAKE_PROGRESS`, then `auto`. A bad value in the variable is an
invocation error, exit code 2, like a bad command-line option.

The variable is read by Hexmake itself rather than with clap's `env`
support. Clap treats a value from the environment as if `--progress` had
been typed, so it would conflict with `-q`, and someone with
`HEXMAKE_PROGRESS=live` in their profile could no longer use `-q` in
scripts.

Change output to go to stderr instead of stdout, to match Unix conventions, even
though this tool only emits progress and has no direct output of its own.

An interrupt handler is installed to assist with clean up if the user presses
Control-C. It erases the status lines, prints "Interrupted", and exits with
code 130, the usual code for a process ended by SIGINT. The commands that
were running get the same SIGINT from the terminal and stop on their own.

A panic hook is installed for similar clean up. It erases the status lines,
then runs Rust's default hook to print the panic message, then exits with
code 101. Exiting matters: before, a panic in a worker thread killed only
that thread, and the build then waited forever for the rule it was
building.

# Output example

Here is an example of what the output will look like in `live` mode.

     [lib.o] Used cached results
     [gen/version] Ran in 42ms: ./scripts/gen-version > out/version.h
     [main.o] Ran in 873ms: cc -Wall -o out/main.o -c main.c
     main.c:12:9: warning: unused variable 'x' [-Wunused-variable]
     [test/unit] Ran in 14.2s: ./run-tests --unit
     running 112 tests ... ok
     [test/slow] Running for 3m07s: ./run-tests --slow --seed=1234 --filt...
     [test/integ] Running for 41.6s: ./run-tests --integration
     [docs] Running for 300ms: ./scripts/build-docs
     [status] 4 of 10 rules done, 3 running, 3 waiting, 3m09s elapsed

The last 4 lines, the running commands and the status line, are erased
and redrawn as progress moves forward. The lines above them are printed
once, as each command finishes: the full command line, how long it took,
and the command's stdout and stderr. A rule with several commands shows a
"Ran in" block for each one, and its running line shows the command it is
on now.

A running line that is wider than the terminal is truncated with "...".
If more rules are running than fit on the screen, the last running line
becomes "... and N more running".

In `plain` mode, the same lines are printed without the erasable part:
"[rule] Running: command" when a command starts, then the "Ran in" block
when it finishes. In `live-quiet` mode, only the erasable lines are shown,
plus the output of any command that fails.

A command that fails is shown in every mode, with "Failed after" in place
of "Ran in":

     [broken] Failed after 3ms: ./scripts/check --strict
     error: something is wrong
     [broken] Command failed!
       Work directory: .hex/work/0
     Error: BUILD FAILED

## Times

Times have an "ms", "s", "m" or "h" suffix, with precision that shrinks
as the time grows. Times are rounded down, never up, so that "1.9s" never
turns into "2.0s" early.

* Under 1 second: whole milliseconds, e.g. `0ms`, `42ms`, `873ms`.
  Nothing finer than a millisecond is shown.
* 1 to 60 seconds: one decimal place, e.g. `1.8s`, `14.2s`.
* 1 minute to 1 hour: minutes and two-digit seconds, e.g. `3m07s`.
* 1 hour or more: hours and two-digit minutes, e.g. `1h02m`.

Running lines are redrawn up to 10 times a second, so under 1 second they
move in steps of 100ms (`300ms`, not `312ms`) to keep the display from
flickering. The status line shows the total elapsed time the same way.

# UX Details

Draw the status ourselves in console.rs, using cursor-up and
erase-to-end-of-screen. No scroll regions.

As with other things in Hexmake, this facility does not need to work
on Windows, just Linux, OS/X, and other Unix-like OSes.

Show one line per running rule, with the command truncated to fit,
plus the "X/Y" summary line. Showing how long each rule has been
running is cheap and makes slow steps easy to spot.

Keep buffering each command's output until it finishes. When a command
finishes, erase the status lines, print the whole "Ran in" block, and
redraw. (This logic used to be in command_logger.rs; it is now part of
the console.)

Use the one `--progress` option for the output style, with -q kept as an
alias for `--progress=quiet`. `auto` means `live` on a terminal and `plain`
otherwise. Also fall back to `plain` when TERM=dumb.

Redraw on events, such as a rule starting or finishing, and at most
about 10 times a second, to avoid flicker.

Draw the "[status]" line in inverse video (`ESC [ 7 m` before it and
`ESC [ 27 m` after it), padded with spaces to the width of the terminal,
so it forms a solid bar. The bar separates the log above it from the
status area, which is otherwise easy to blur together at a glance.
Inverse video is not color: it swaps whatever foreground and background
colors the terminal uses, so it works with light and dark themes alike,
and NO_COLOR does not turn it off.

Draw the running lines, and the "... and N more running" line, dimmed
(`ESC [ 2 m` before and `ESC [ 22 m` after), so they read as temporary
next to the normal-weight log lines that stay. Like inverse video,
dimming is not color. A few terminals ignore it, which is harmless: the
lines are then simply drawn at normal intensity.

Switch to stderr to match Unix conventions.



# Exploration

## Rust libraries
What Rust libraries exist that may already help with something like this?
Using VT100 codes directly does look reasonable, if there aren't ones that
are just right.

Findings:

* indicatif is the mature choice. MultiProgress can show one line per
  running rule plus a total. MultiProgress::println prints a log line
  above the bars, and suspend() hides the bars while other code writes
  to the terminal. It hides itself when output is not a terminal.
  Drawbacks: it is designed around progress bars, and MultiProgress only
  keeps weak references to bars, so a dropped bar's line gets wiped by
  later output.
  https://docs.rs/indicatif/*/indicatif/struct.MultiProgress.html
* superconsole is Meta's library behind Buck2's console. It is capable,
  but has only had unstable releases, and it pulls in crossterm.
  https://lib.rs/crates/superconsole
* status-line is a small crate for a single status line. It only draws in
  place when stderr is a terminal, and otherwise prints each update on
  a new line.
  https://docs.rs/status-line/latest/src/status_line/lib.rs.html
* crossterm is a general library for cursor movement and clearing lines.
  terminal_size just reads the terminal's width and height.
  https://docs.rs/crate/crossterm/latest
* std::io::IsTerminal, in the standard library, answers "is this a
  terminal?", so atty and similar crates are no longer needed.

Conclusion: drawing it directly with VT100 codes is reasonable. The whole
technique is: move the cursor up N lines (ESC [ n A), clear to the end of
the screen (ESC [ J), print any new log lines, then redraw the status
lines. That is roughly 100 to 150 lines of code, plus IsTerminal and
terminal_size (or a direct TIOCGWINSZ ioctl) for the width. indicatif is
the fallback if we would rather not maintain that code.

## Options in other commands
What command-line options do other tools use in order to control their output?

Findings:

* Buck2: --console, or the BUCK_CONSOLE environment variable, with values
  auto, none, simple, simplenotty, simpletty, super. auto uses the
  interactive console when stderr is a terminal. The console always
  writes to stderr.
  https://buck2.build/docs/users/commands/common-options/
  https://buck2.build/docs/users/build_observability/interactive_console
* Docker (buildx): --progress with values auto, none, plain, quiet,
  rawjson, tty. plain is recommended for seeing container output, and
  rawjson is the mode for scripts.
  https://docs.docker.com/reference/cli/docker/buildx/build/
* Nix: --log-format with values raw, bar, bar-with-logs, internal-json.
  bar shows only a progress bar; bar-with-logs shows the build logs with
  a progress bar at the bottom. Newer versions also have raw-with-logs.
  https://nix.dev/manual/nix/2.21/command-ref/new-cli/nix3-log
* Cargo: config setting term.progress.when (auto, always, never), plus
  --quiet, --verbose and --color=auto|always|never. always also needs a
  width.
  https://github.com/rust-lang/cargo/pull/15287
* Bazel: --curses=yes|no|auto, --color=yes|no|auto, and
  --show_progress_rate_limit (seconds between progress updates). CI
  configurations commonly set --curses=no and a large rate limit to keep
  logs short.
  https://opensecura.googlesource.com/3p/lowrisc/opentitan/+/refs/heads/master/ci/.bazelrc
* Ninja: no option. NINJA_STATUS sets the status format, and the line is
  only drawn in place when stdout is a terminal and TERM is not "dumb".
  Verbose mode turns it off. Fuchsia's fork adds
  NINJA_STATUS_MAX_COMMANDS, which shows a table of the longest-running
  commands under the status line, much like the multi-line idea below.
  https://fuchsia.googlesource.com/fuchsia/+/main/docs/development/build/ninja_how.md
  https://fuchsia.googlesource.com/fuchsia/+/HEAD/docs/development/build/ninja_fuchsia_improvements.md

The common pattern is one option that picks an output style, defaulting
to "auto", where auto means the interactive display only on a terminal.
Buck2's --console and Docker's --progress are the closest match to
folding quiet mode into a general output setting.

## Standards
What standards exist for CLI tool consistency that may pertain to how to do this?

Findings:

There is no formal standard, only widely followed conventions:

* Draw in place only when the output is a terminal and TERM is not
  "dumb". Ninja and many others use exactly this test.
  https://docs.rs/ninja-build/0.0.1/src/ninja_build/line_printer.rs.html
* NO_COLOR, CLICOLOR and CLICOLOR_FORCE control color, not progress, but
  some tools treat them as a hint. NO_COLOR (non-empty) overrides the
  others; CLICOLOR_FORCE asks for color even when not on a terminal.
  https://cmake.org/cmake/help/v4.1/envvar/NO_COLOR.html
  https://cmake.org/cmake/help/v4.1/envvar/CLICOLOR_FORCE.html
* clig.dev (Command Line Interface Guidelines) says not to show
  animations or progress bars when the output is not a terminal, and to
  offer a plain mode when the fancy output would get in the way.
  https://clig.dev/
* Ubuntu's CLI guidance says all progress output should go to stderr.
  Buck2 does the same.
  https://discourse.ubuntu.com/t/progress-indication/20333

## UX guidance
What blog entries or design guidance gives recommendations for an interactive status?

Findings:

* Evil Martians recommends the "X of Y" pattern as the default for work
  made of countable steps, which matches "3/10 rules complete". Progress
  bars fit best for several long, similar processes running in parallel.
  Spinners and bars should be cleared when the work finishes.
  https://evilmartians.com/chronicles/cli-ux-best-practices-3-patterns-for-improving-progress-displays
* Ubuntu's guidance: progress output should show that the command has not
  stalled; commands that finish in under about 2 seconds need no progress
  output; spinners are a last resort.
  https://discourse.ubuntu.com/t/progress-indication/20333
* Seirdy: animated spinners are hard on screen readers, so prefer counts
  or plain messages, and offer a way to turn animation off.
  https://seirdy.one/posts/2022/06/10/cli-best-practices/

## Terminal support
How limiting would it be to insist that the terminal can show multiple
status lines, thereby also showing all the running commands, not just the
last one?

An example output format could look like this:

     [rule_name] Ran: full command line 1
     output 1
     output 2
     [rule_name] Ran: full command line 2
     line 1
     line 2
     [rule_name] Running: (truncated command line)
     [rule_name] Running: (truncated command line)
     [status] 2/10 rules have completed building

The last 3 lines in the above would be interactively erased and printed
as progress moves forward. The other lines are possible examples of what a
completed command could indicate -- the full command line, and its stdout
and stderr.

Findings:

Requiring support for several status lines would hardly limit anything.

* Moving the cursor up and erasing lines works on every terminal in
  practical use, including tmux, screen and VS Code. Cargo, Ninja,
  Bazel, Buck2 and indicatif all draw multi-line or single-line status
  this way.
* The real limits:
  * A line wider than the terminal wraps and breaks the cursor math, so
    each status line must be truncated to the terminal width. Read the
    width fresh at each redraw, which also handles resizes without a
    SIGWINCH handler.
  * More running rules than fit on the screen need an "and N more" line.
  * TERM=dumb and Emacs shell buffers need the plain fallback.
* Hexmake currently runs a fixed 4 workers (conductor.rs), so the
  display would be at most 4 running lines plus the summary line.
* Avoid scroll regions (DECSTBM), i.e. the "divide the window into
  zones" idea below. They interact badly with resizing and scrollback,
  and a crash or Ctrl-C can leave the terminal in an odd state. With the
  redraw approach, the worst case is some stale text left on the screen.
  https://terminfo-dev.pages.dev/scrollback/decstbm-scroll-region
  https://gitlab.gnome.org/GNOME/vte/-/issues/1750

## API

Please look through the existing calls to `println!` and `info!` and
see what they need. Then, design an API for the console module, assuming
some kind of Console or `Arc<Console>` object is now passed around.

Findings:

Every place that writes output today, and what it needs:

| Where | What it prints | Kind |
|---|---|---|
| `main.rs`, `load_hexmake_file` | Could not open or parse the Hexmake file | Fatal error, before any build starts |
| `main.rs`, `main` | `Error: {error}`, including `BUILD FAILED` | Fatal error, after the build |
| `main.rs`, `list_targets` | One target per line | Real output, requested by the user |
| `lock.rs`, `obtain_lock` | Waiting on another Hexmake instance | Info, before the build starts |
| `conductor.rs`, `check_cache_or_build_now` | `[rule] Retrieved outputs from cache` | Info, a rule finished |
| `rule_builder.rs`, `build_rule` | `[rule] Running: command` | Info, a command started |
| `command_logger.rs`, `log_output` | `[rule] line` for each line of a command's stdout and stderr | Command output, after the command finishes |
| `conductor.rs`, `run_worker` | `[rule] {error}` | Error, a rule failed |

Observations:

* Most of these are build events, not free-form messages. The console
  can only draw the running lines and the "X of Y" count if it is told
  about the events themselves: a command started, a command finished, a
  rule came from the cache, a rule failed.
* What each event prints depends on the mode. In `plain` mode a command
  start prints a "Running:" line at once; in `live` mode it only adds a
  running line. So the formatting belongs in the console, not at the call
  sites.
* `CommandLogger` already holds the "has an error happened yet?" state
  and the rule for when to print a command's output. That logic moves
  into the console.
* A rule can have several commands, so the running line is per rule but
  holds the current command, and "Ran in" is per command.
* `list_targets` is the tool's only real output. It stays as `println!`
  to stdout and does not go through the console.
* The fatal errors in `load_hexmake_file` and `main` can happen before
  the console exists or after the build has ended. They just need to go
  to stderr, after any status lines have been erased.

API, as implemented in `src/console.rs`:

```rust
/// The `--progress` modes
#[derive(Clone, Copy, clap::ValueEnum)]
pub enum ProgressMode { Auto, None, Quiet, Live, LiveQuiet }

/// The one console for the process, so that the Control-C handler and
/// the panic hook can reach it
static CONSOLE: OnceLock<Console>;

/// All console output. Shared by reference between threads; every
/// method takes `&self`.
pub struct Console {
    mode: ProgressMode,               // never Auto; resolved in install()
    state: Mutex<ConsoleState>,
}

struct ConsoleState {
    running: BTreeMap<RuleName, RunningCommand>,
    total_rules: usize,
    done_rules: usize,
    build_start: Option<Instant>,     // None when no build is running
    error_occurred: bool,             // moved from CommandLogger
    lines_drawn: usize,               // status lines currently on screen
    last_draw: Instant,
    waiting_message: Option<String>,  // e.g. waiting for the lock
}

struct RunningCommand { command: String, started: Instant }

impl Console {
    /// Create the global console, resolving `auto` using
    /// stderr.is_terminal() and TERM, and install the Control-C
    /// handler and the panic hook. Called once, from main.
    pub fn install(mode: ProgressMode) -> io::Result<&'static Console>;

    // Before the build
    pub fn waiting(&self, message: &str);   // shown as a status line in live modes
    pub fn done_waiting(&self);

    // The build as a whole. Dropping the guard erases the status lines,
    // so they are cleaned up on every return path, including errors.
    pub fn start_build(&self, total_rules: usize) -> BuildGuard<'_>;

    // Build events, called from the workers
    pub fn rule_cached(&self, rule: &RuleName);
    pub fn command_started(&self, rule: &RuleName, command: &str);
    pub fn command_finished(&self, rule: &RuleName, command: &str,
                            output: &Output, elapsed: Duration);
    pub fn rule_finished(&self, rule: &RuleName);
    pub fn rule_failed(&self, rule: &RuleName, error: &dyn Display);

    /// Redraw the running lines if they are due, so the times advance
    /// even when no events arrive.
    pub fn tick(&self);

    /// Print an error; never suppressed. Used by main for the final
    /// "Error: ..." line.
    pub fn error(&self, error: &dyn Display);
}
```

Every message turned out to be either a build event or an error, so the
free-form `info` method and the `info!` and `error!` macros proposed
earlier were not needed. They are easy to add if a new message comes
along that is neither.

Design notes:

* One `Mutex` around the state also serializes all writing. Each method
  takes the lock, erases the status lines, prints its permanent lines,
  redraws the status lines, and writes all of it to stderr with a single
  `write_all`, so output from different threads never interleaves and
  the screen does not flicker.
* Redraws for events happen at once. `tick` redraws only if at least
  100 ms have passed since the last draw.
* `tick` needs no extra thread: `wait_for_workers` in `conductor.rs`
  can use `Condvar::wait_timeout` with 100 ms instead of `wait`, and call
  `console.tick()` each time around the loop.
* Pass `&Console` rather than `Arc<Console>`. Because the console is a
  global, it is `&'static Console`, which `thread::spawn` accepts, so the
  workers did not need to move to `std::thread::scope`. Functions that
  don't spawn threads just take `&Console`.
* `Quiet` and `quiet.rs` go away. `-q` becomes
  `--progress=quiet`, and `obtain_lock`, `conduct_build`, `build_rule` and
  the rest take `&Console` where they took `Quiet`.
* The panic hook erases the status lines with `try_lock`, not `lock`.
  If the panicking thread holds the console's lock, waiting for it
  would deadlock, so the hook skips the erase and just prints the
  message.
* The Control-C handler comes from the `ctrlc` crate. It runs the
  handler on an ordinary thread, so the handler can take the console's
  lock like any other thread. If a panicked thread poisoned the lock,
  the console carries on with the data anyway.

# Implementation notes

* New dependencies: `ctrlc`, for the Control-C handler, and
  `terminal_size`, for the width and height of the terminal that stderr
  goes to (80x24 if it can't be read).
* `src/quiet.rs` and `src/exec/command_logger.rs` are gone; both are
  folded into `src/console.rs`.
* All output now goes to stderr, including the `error_exit!` messages.
  `--list-targets` still prints to stdout, since that is real output.
* `-q` conflicts with an explicit `--progress`, so `-q --progress=live`
  is a command-line error rather than one silently winning.
* The status lines are drawn without a trailing newline, so the cursor
  sits at the end of the last one. Erasing is `\r`, then `ESC [ n A` to
  move up n-1 lines, then `ESC [ J`. Each line is cut to the terminal
  width minus one column, with control characters such as newlines in a
  command turned into spaces, so no line ever wraps.
* "Command failed!" no longer repeats the command line, since the
  "Failed after" header just above it shows the whole command.
* Each completed command gets its own "Ran in" header even if it printed
  nothing, which makes `plain` mode somewhat longer than before.
* Tests: `tests/progress.rs` runs the `live`, `live-quiet` and `plain`
  modes, checks how `HEXMAKE_PROGRESS` combines with the command line,
  and sends SIGINT to a live build. Every test helper that runs
  `hexmake` clears `HEXMAKE_PROGRESS`, so a developer's own setting
  can't change the results. The live modes are requested
  explicitly there, so they draw status lines even though stderr is a
  pipe. Unit tests in `console.rs` cover time formatting, line fitting,
  and the status lines for a narrow, short terminal.

