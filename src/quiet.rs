/// Whether quiet mode is enabled. In quiet mode, informational
/// output is suppressed, and only errors are printed.
#[derive(Clone, Copy, Debug, Default)]
pub struct Quiet(pub bool);

impl Quiet {
    /// Whether informational output should be suppressed
    pub fn is_quiet(self) -> bool {
        self.0
    }
}

/// Print an informational message, unless quiet mode is enabled.
/// Usage: `info!(quiet, "format string", arg1, arg2)`
macro_rules! info {
    ($quiet:expr, $($arg:tt)*) => {{
        if !$crate::quiet::Quiet::is_quiet($quiet) {
            println!($($arg)*);
        }
    }};
}

/// Reexport the macro for crate-wide use
pub(crate) use info;
