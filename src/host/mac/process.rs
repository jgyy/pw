//! The processes of a Mac, which has no `/proc`: the pids running (`proc_listallpids`) and a process's executable
//! (`proc_pidpath`).

use std::ffi::{c_int, c_void};
use std::path::PathBuf;

/// The longest path `proc_pidpath` answers (`PROC_PIDPATHINFO_MAXSIZE`).
const PATH_MOST: usize = 4096;
extern "C" {
    /// Writes the pids of every process into `buffer`; answers how many bytes it wrote (or would).
    fn proc_listallpids(buffer: *mut c_void, size: c_int) -> c_int;
    /// Writes the path of `pid`'s executable into `buffer`; answers its length (0 when it has none to tell: a
    /// process gone, or one that has exited and waits to be reaped).
    fn proc_pidpath(pid: c_int, buffer: *mut c_void, size: u32) -> c_int;
}

/// The pids of every process, lowest first.
pub fn pids() -> Vec<i32> {
    // SAFETY: asked first for the count (no buffer), then with a buffer of more than that many pids.
    let mut all = unsafe {
        let count = proc_listallpids(std::ptr::null_mut(), 0).max(0) as usize + 64;
        let mut buffer = vec![0i32; count];
        let filled = proc_listallpids(buffer.as_mut_ptr() as *mut c_void, (count * std::mem::size_of::<i32>()) as c_int).max(0) as usize;
        buffer.truncate(filled.min(count));
        buffer
    };
    all.retain(|pid| *pid > 0);
    all.sort_unstable();
    all
}

/// The executable of process `pid` (None for one that is gone, or has exited and waits to be reaped).
pub fn executable(pid: i32) -> Option<PathBuf> {
    let mut buffer = vec![0u8; PATH_MOST];
    // SAFETY: a buffer of the size told.
    let length = unsafe { proc_pidpath(pid, buffer.as_mut_ptr() as *mut c_void, PATH_MOST as u32) };
    (length > 0).then(|| PathBuf::from(String::from_utf8_lossy(&buffer[..length as usize]).into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_is_among_the_processes() {
        let me = std::process::id() as i32;
        assert!(pids().contains(&me));
        assert_eq!(executable(me).and_then(|p| p.canonicalize().ok()), std::env::current_exe().ok().and_then(|p| p.canonicalize().ok()));
        assert_eq!(executable(i32::MAX - 7), None);
    }
}
