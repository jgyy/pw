//! The pointer is the person's who uses the Mac. The engine puts it where it wants it (to the middle of its window as a
//! menu opens, and back) and holds it there, whether or not the game is in front; while it is not, that would snatch the
//! pointer from whatever the person is doing. So the system's functions for it are stood in for, in the game's process
//! only: they do what they are asked while the game is in front, and nothing while it is not.

use std::sync::atomic::{AtomicBool, Ordering};

use super::activity;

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
    /// Hides the pointer.
    fn CGDisplayHideCursor(display: u32) -> i32;
}

/// `kCGErrorSuccess`: what the engine is answered when nothing was done.
const DONE: i32 = 0;
/// Whether the engine holds the pointer where it is.
static HELD: AtomicBool = AtomicBool::new(false);

/// Stands in for `CGWarpMouseCursorPosition`.
unsafe extern "C" fn warp(to: Point) -> i32 {
    if activity::in_front() {
        CGWarpMouseCursorPosition(to)
    } else {
        DONE
    }
}

/// Stands in for `CGAssociateMouseAndMouseCursorPosition`; letting go is always done.
unsafe extern "C" fn associate(follows: u32) -> i32 {
    if follows == 0 && !activity::in_front() {
        return DONE;
    }
    HELD.store(follows == 0, Ordering::Release);
    CGAssociateMouseAndMouseCursorPosition(follows)
}

/// Stands in for `CGDisplayHideCursor`.
unsafe extern "C" fn hide(display: u32) -> i32 {
    if activity::in_front() {
        CGDisplayHideCursor(display)
    } else {
        DONE
    }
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
static SWAPS: [Swap; 3] = [
    Swap { ours: warp as *const (), theirs: CGWarpMouseCursorPosition as *const () },
    Swap { ours: associate as *const (), theirs: CGAssociateMouseAndMouseCursorPosition as *const () },
    Swap { ours: hide as *const (), theirs: CGDisplayHideCursor as *const () },
];

/// Lets the pointer go when the engine still holds it though the person has turned to something else (once a frame).
pub fn let_go() {
    if HELD.load(Ordering::Acquire) && !activity::in_front() {
        HELD.store(false, Ordering::Release);
        // SAFETY: the function's own signature.
        unsafe { CGAssociateMouseAndMouseCursorPosition(1) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pointer_is_left_alone_while_the_game_is_not_in_front() {
        // (The tests have no window: they are never in front.)
        assert!(!activity::in_front());
        // SAFETY: nothing is asked of the system: see above.
        unsafe {
            assert_eq!((warp(Point { x: 0.0, y: 0.0 }), associate(0), hide(0)), (DONE, DONE, DONE));
        }
        assert!(!HELD.load(Ordering::Acquire), "and it is not held");
    }
}
