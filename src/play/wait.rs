//! Waiting: for a moment, or for something to happen, and then no longer than that takes.

use std::time::{Duration, Instant};

use crate::base::FASTER;
use crate::bridge::BridgeError;

/// How long it is between two looks at what is waited for, in milliseconds. (An answer takes until the game's next frame as it is.)
const LOOKS: u64 = 15;

/// Waits a moment, less when the bot is told to stop.
pub fn pause(milliseconds: u64) {
    crate::base::sleep(Duration::from_millis(milliseconds)).ok();
}

/// Waits a moment by the game's own clock: for what goes on in its world, not in its menus.
pub fn beat(milliseconds: u64) {
    pause(milliseconds / FASTER);
}

/// Asks until there is an answer, for at most `most`.
pub fn until<T>(most: Duration, mut answer: impl FnMut() -> Result<Option<T>, BridgeError>) -> Result<Option<T>, BridgeError> {
    let since = Instant::now();
    loop {
        if let Some(found) = answer()? {
            return Ok(Some(found));
        }
        if since.elapsed() >= most || crate::base::stopped() {
            return Ok(None);
        }
        pause(LOOKS);
    }
}

/// Waits until something is so, for at most so many milliseconds; whether it is.
pub fn soon(most: u64, mut is: impl FnMut() -> Result<bool, BridgeError>) -> Result<bool, BridgeError> {
    Ok(until(Duration::from_millis(most), || Ok(is()?.then_some(())))?.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_on_as_soon_as_it_has_happened() {
        let (since, mut looks) = (Instant::now(), 0);
        let happened = soon(5000, || {
            looks += 1;
            Ok(looks == 3)
        });
        assert!(happened.unwrap() && looks == 3 && since.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn it_gives_up_on_what_does_not_happen() {
        let since = Instant::now();
        assert!(!soon(60, || Ok(false)).unwrap());
        assert!(since.elapsed() >= Duration::from_millis(60));
        assert!(soon(60, || Err(BridgeError::Refused("gone".into()))).is_err(), "and at once when the game does not know it");
    }
}
