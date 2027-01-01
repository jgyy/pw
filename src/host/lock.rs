//! One bot at a time: two would fight over the same game (each undoing the other's orders).
//!
//! The bot holds an exclusive lock (`flock`) on `bot.lock` in its state folder while it runs; a second bot finds it
//! taken and refuses to start. The lock goes with the process (the file is closed on exit, however the bot ends). The
//! file holds the pid of the bot that took it, so that `palbot stop` and `palbot service stop` (`disable` ...) can tell
//! that bot to stop, whatever started it ([`stop_holder`]).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The lock, held while the value lives.
#[derive(Debug)]
pub struct BotLock {
    /// the locked file (closing it releases the lock)
    _file: File,
}

/// The lock file in `state_dir`.
pub fn path(state_dir: &Path) -> PathBuf {
    state_dir.join("bot.lock")
}

/// Tries to lock `file` (exclusively, or shared) without waiting; whether it was locked.
fn try_lock(file: &File, exclusive: bool) -> bool {
    let how = if exclusive { libc::LOCK_EX } else { libc::LOCK_SH };
    // SAFETY: flock on a descriptor the caller owns.
    unsafe { libc::flock(file.as_raw_fd(), how | libc::LOCK_NB) == 0 }
}

impl BotLock {
    /// Takes the lock in `state_dir` (and writes this process's pid in it); None when another bot holds it.
    pub fn take(state_dir: &Path) -> std::io::Result<Option<BotLock>> {
        std::fs::create_dir_all(state_dir)?;
        let mut file = File::options().create(true).truncate(false).read(true).write(true).open(path(state_dir))?;
        if !try_lock(&file, true) {
            return Ok(None);
        }
        file.set_len(0)?;
        file.seek(SeekFrom::Start(0))?;
        writeln!(file, "{}", std::process::id())?;
        Ok(Some(BotLock { _file: file }))
    }
}

/// The pid of the bot holding the lock in `state_dir`; None when no bot runs there.
pub fn holder(state_dir: &Path) -> Option<i32> {
    let mut file = File::open(path(state_dir)).ok()?;
    if try_lock(&file, false) {
        // Nobody holds it (this shared lock goes when the file is closed, right here).
        return None;
    }
    let mut text = String::new();
    file.read_to_string(&mut text).ok()?;
    // A lock taken by a bot from before the pid was written: held, by a process unknown (0 is no process).
    Some(text.trim().parse().unwrap_or(0))
}

/// Tells the bot holding the lock in `state_dir` to stop, and waits up to `patience` until it is gone (it finishes the
/// request it is in first): its pid, and whether it is gone. None when no bot runs there.
pub fn stop_holder(state_dir: &Path, patience: Duration) -> Option<(i32, bool)> {
    let pid = holder(state_dir)?;
    if pid <= 0 {
        // (No process to tell: a signal to 0 would go to this program and its kin.)
        return Some((pid, false));
    }
    // SAFETY: kill only sends a signal, to the process that holds the bot's lock.
    unsafe { libc::kill(pid, libc::SIGTERM) };
    let asked = Instant::now();
    while holder(state_dir).is_some() {
        if asked.elapsed() >= patience {
            return Some((pid, false));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Some((pid, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_bot_finds_the_lock_taken_until_the_first_ends() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(holder(dir.path()), None, "no lock file yet");
        let first = BotLock::take(dir.path()).unwrap();
        assert!(first.is_some());
        assert!(BotLock::take(dir.path()).unwrap().is_none(), "taken");
        assert_eq!(holder(dir.path()), Some(std::process::id() as i32), "by this process");
        drop(first);
        // (A test beside this one that starts a program holds a copy of every open file for the instant between
        // its fork and its exec, this lock among them: the lock is free a moment after the drop, not always at once.)
        // (And may hold one again the next instant: it is the lock taken anew that is waited for.)
        let freed = (0..50).any(|_| {
            holder(dir.path()).is_none() && BotLock::take(dir.path()).unwrap().is_some() || {
                std::thread::sleep(std::time::Duration::from_millis(20));
                false
            }
        });
        assert!(freed, "released, and free again");
    }

    #[test]
    fn the_bot_holding_the_lock_is_stopped_whatever_started_it() {
        use std::os::unix::process::ExitStatusExt;
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(stop_holder(dir.path(), Duration::ZERO), None, "no bot runs");
        // (A program that holds the locked file as its input stands in for the bot.)
        let lock = BotLock::take(dir.path()).unwrap().unwrap();
        let mut bot = std::process::Command::new("sleep").arg("60").stdin(lock._file).spawn().unwrap();
        std::fs::write(path(dir.path()), "").unwrap();
        assert_eq!(stop_holder(dir.path(), Duration::ZERO), Some((0, false)), "a bot that did not say its pid is not told");
        std::fs::write(path(dir.path()), format!("{}\n", bot.id())).unwrap();
        assert_eq!(stop_holder(dir.path(), Duration::from_secs(20)), Some((bot.id() as i32, true)));
        assert_eq!(bot.wait().unwrap().signal(), Some(libc::SIGTERM));
        assert_eq!(holder(dir.path()), None);
    }
}
