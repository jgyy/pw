//! The pointer is the person's who uses the Mac. The engine puts it where it wants it (to the middle of its window as a
//! menu opens, and back), holds it there, hides it, and takes the system's acceleration off the mouse meanwhile, and it does some
//! of that whether or not the game is in front. The bot has no use for any of it: what it presses and where it looks is handed to the
//! game itself. So the system's functions for the pointer are stood in for, in the game's process only: they do what they are asked
//! while a person plays (the game is in front, and the bot has asked nothing for a while), and nothing at any other time.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use super::activity;
use crate::jobs::MAIN;

/// A place on the screens (`CGPoint`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
struct Point {
    /// from the left
    x: f64,
    /// from the top
    y: f64,
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    /// Puts the pointer somewhere.
    fn CGWarpMouseCursorPosition(to: Point) -> i32;
    /// Has the pointer follow the mouse (1), or holds it where it is (0).
    fn CGAssociateMouseAndMouseCursorPosition(follows: u32) -> i32;
    /// Hides the pointer: as often as that was done it has to be shown again.
    fn CGDisplayHideCursor(display: u32) -> i32;
    /// Shows the pointer.
    fn CGDisplayShowCursor(display: u32) -> i32;
}

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    /// Sets how much further the pointer goes the faster the mouse is moved, for the whole system; below nothing, not at all.
    fn IOHIDSetAccelerationWithKey(system: u32, key: *const c_void, acceleration: f64) -> i32;
}

/// `kCGErrorSuccess` and `KERN_SUCCESS`: what the engine is answered when nothing was done.
const DONE: i32 = 0;
/// For how many frames the bot has to have asked nothing for it to be a person who plays: some ten seconds. (As the game starts it
/// has asked nothing yet: that counts from the first frame.)
const QUIET: u64 = 400;
/// The screen the pointer is hidden on: the system takes it for all of them.
const SCREEN: u32 = 0;
/// Whether the engine holds the pointer where it is.
static HELD: AtomicBool = AtomicBool::new(false);
/// How often it has hidden the pointer, and not shown it again.
static HIDDEN: AtomicU32 = AtomicU32::new(0);

/// Whether the pointer is the game's: a person plays it.
fn played() -> bool {
    MAIN.idle() > QUIET && activity::in_front()
}

/// Stands in for `CGWarpMouseCursorPosition`.
unsafe extern "C" fn warp(to: Point) -> i32 {
    if played() {
        CGWarpMouseCursorPosition(to)
    } else {
        DONE
    }
}

/// Stands in for `CGAssociateMouseAndMouseCursorPosition`; letting go is always done.
unsafe extern "C" fn associate(follows: u32) -> i32 {
    if follows == 0 && !played() {
        return DONE;
    }
    HELD.store(follows == 0, Ordering::Release);
    CGAssociateMouseAndMouseCursorPosition(follows)
}

/// Stands in for `CGDisplayHideCursor`.
unsafe extern "C" fn hide(display: u32) -> i32 {
    if !played() {
        return DONE;
    }
    HIDDEN.fetch_add(1, Ordering::AcqRel);
    CGDisplayHideCursor(display)
}

/// Stands in for `CGDisplayShowCursor`: what was not hidden is not shown.
unsafe extern "C" fn show(display: u32) -> i32 {
    match HIDDEN.try_update(Ordering::AcqRel, Ordering::Acquire, |times| times.checked_sub(1)) {
        Ok(_) => CGDisplayShowCursor(display),
        Err(_) => DONE,
    }
}

/// Stands in for `IOHIDSetAccelerationWithKey`; giving the mouse its own back is always done.
unsafe extern "C" fn accelerate(system: u32, key: *const c_void, acceleration: f64) -> i32 {
    if acceleration < 0.0 && !played() {
        return DONE;
    }
    IOHIDSetAccelerationWithKey(system, key, acceleration)
}

/// One function that stands in for another, as the loader reads it.
#[repr(C)]
struct Swap {
    /// what is called
    ours: *const (),
    /// instead of what
    theirs: *const (),
}

// SAFETY: two addresses of functions, never written.
unsafe impl Sync for Swap {}

/// What the loader puts in place in everything the game loads, before it runs (this library itself keeps the system's own).
#[used]
#[link_section = "__DATA,__interpose"]
static SWAPS: [Swap; 5] = [
    Swap { ours: warp as *const (), theirs: CGWarpMouseCursorPosition as *const () },
    Swap { ours: associate as *const (), theirs: CGAssociateMouseAndMouseCursorPosition as *const () },
    Swap { ours: hide as *const (), theirs: CGDisplayHideCursor as *const () },
    Swap { ours: show as *const (), theirs: CGDisplayShowCursor as *const () },
    Swap { ours: accelerate as *const (), theirs: IOHIDSetAccelerationWithKey as *const () },
];

/// Lets the pointer go, and shows it, when the engine still has hold of it though nobody plays any more (once a frame).
pub fn let_go() {
    if (HELD.load(Ordering::Acquire) || HIDDEN.load(Ordering::Acquire) > 0) && !played() {
        // SAFETY: each function's own signature.
        unsafe {
            if HELD.swap(false, Ordering::AcqRel) {
                CGAssociateMouseAndMouseCursorPosition(1);
            }
            for _ in 0..HIDDEN.swap(0, Ordering::AcqRel) {
                CGDisplayShowCursor(SCREEN);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pointer_is_left_alone_while_nobody_plays() {
        // (The tests have no window: they are never in front.)
        assert!(!played());
        // SAFETY: nothing is asked of the system: see above.
        unsafe {
            assert_eq!((warp(Point { x: 0.0, y: 0.0 }), associate(0), hide(0), show(0)), (DONE, DONE, DONE, DONE));
            assert_eq!(accelerate(0, std::ptr::null(), -1.0), DONE, "nor is its acceleration taken off it");
        }
        assert!(!HELD.load(Ordering::Acquire) && HIDDEN.load(Ordering::Acquire) == 0, "it is neither held nor hidden");
    }
}
