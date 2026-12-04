use std::fmt::{self, Display, Formatter};
use std::io;

/// An enum for the different kinds of errors that can happen in this tool
#[derive(Debug)]
pub enum Error {
    /// A parameter to a function was problematic, preventing
    /// the operation from succeeding. In most cases, the cause
    /// was from the caller's caller, and so on back to the external
    /// input from a user, so passing it is usually correct when
    /// receiving one of these to simply pass it back to the caller.
    BadRequest(String),

    /// An IO error
    Io(io::Error),
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        match self {
            Error::BadRequest(error) => write!(f, "{error}"),
            Error::Io(error) => write!(f, "{error}"),
        }
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Error {
        Error::Io(error)
    }
}

/// Generate a BadRequest using a `format!`
macro_rules! bad_request {
    ($($arg:tt)*) => {{
        Error::BadRequest(format!($($arg)*))
    }}
}

pub(crate) use bad_request;
