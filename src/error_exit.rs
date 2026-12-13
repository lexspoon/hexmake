/// Print an error message and exit with the given exit code
macro_rules! error_exit {
    ($code:expr, $fmt:literal $($arg:tt)*) => {{
        eprintln!($fmt $($arg)*);
        std::process::exit($code)
    }};
}

/// Reexport the macro for crate-wide use
pub(crate) use error_exit;
