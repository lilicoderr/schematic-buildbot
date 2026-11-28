//! Errors of the action layer: an I/O failure or a reason why an action did not happen.

use std::io;

pub type Result<T> = io::Result<T>;

pub fn fail<T>(reason: impl Into<String>) -> Result<T> {
    Err(io::Error::other(reason.into()))
}
