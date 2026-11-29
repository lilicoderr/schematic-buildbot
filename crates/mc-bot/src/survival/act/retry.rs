//! Retrying a window job after the server and the bot disagreed about the window (a click that
//! was never answered, a cursor that is not what was sent). Only while nothing was gained yet,
//! so a retry can never craft or smelt twice.

use super::error::Result;
use super::session::Hands;
use std::time::Duration;

/// Attempts per job, the first one included.
pub const ATTEMPTS: u32 = 3;

/// Is this failure a window desync that a fresh window can fix (not a missing item)?
pub fn is_desync(reason: &str) -> bool {
    ["did not answer a click", "cursor does not hold", "the grid offers", "had an item component"]
        .iter()
        .any(|k| reason.contains(k))
}

impl Hands {
    /// Runs `job`; after a desync failure that gained no `item`, closes the window, waits for
    /// the server to settle and runs it again.
    pub(super) fn retry_window(&mut self, item: &str, mut job: impl FnMut(&mut Self) -> Result<i32>) -> Result<i32> {
        let id = self.item_id(item)?;
        let before = self.inv.count(id);
        let mut tried = 1;
        loop {
            match job(self) {
                Err(e) if tried < ATTEMPTS && is_desync(&e.to_string()) && self.inv.count(id) == before => {
                    tried += 1;
                    self.close_container()?;
                    self.idle(Duration::from_millis(400 * u64::from(tried)))?;
                }
                other => return other,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_desyncs_are_retried() {
        assert!(is_desync("the server did not answer a click on slot 3"));
        assert!(is_desync("the grid offers Some(\"stick\") instead of bow"));
        assert!(!is_desync("need 3 oak_planks, have 1"));
        assert!(!is_desync("the inventory is full"));
    }
}
