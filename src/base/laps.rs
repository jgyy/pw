//! How long each part of something takes, so that the log can tell which it was that took long.

use std::fmt;
use std::time::{Duration, Instant};

/// A watch that is pressed after each part.
#[derive(Debug)]
pub struct Laps {
    /// when it was started
    begun: Instant,
    /// when it was pressed last
    last: Instant,
    /// the parts, each with how long it took
    all: Vec<(&'static str, Duration)>,
}

impl Laps {
    /// How long a part takes at the least to be told of.
    const LEAST: Duration = Duration::from_millis(60);

    /// Starts it.
    pub fn start() -> Self {
        let now = Instant::now();
        Self { begun: now, last: now, all: Vec::new() }
    }

    /// Ends a part.
    pub fn lap(&mut self, what: &'static str) {
        let now = Instant::now();
        self.all.push((what, now - self.last));
        self.last = now;
    }

    /// How long it has been going.
    pub fn took(&self) -> Duration {
        self.begun.elapsed()
    }
}

impl fmt::Display for Laps {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ms", self.took().as_millis())?;
        for (what, long) in self.all.iter().filter(|(_, long)| *long >= Self::LEAST) {
            write!(f, ", {what} {}", long.as_millis())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_took_long_is_told() {
        let mut laps = Laps::start();
        laps.all.extend([("bag", Duration::from_millis(5)), ("lore", Duration::from_millis(400))]);
        assert!(laps.to_string().ends_with(" ms, lore 400"));
    }
}
