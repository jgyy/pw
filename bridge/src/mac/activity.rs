//! The game as an application among others: keeps macOS from slowing it down while another window is in front of it (App
//! Nap, timer coalescing), and brings it to the front as it starts, for as long as that takes: then whatever the person
//! was at is in front again.

use std::ffi::{c_char, c_void, CStr};
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::sync::Once;
use std::time::Duration;

/// An Objective-C object, a class or a selector.
type Id = *mut c_void;

#[link(name = "objc")]
extern "C" {
    /// The class named `name` (nil when there is none).
    fn objc_getClass(name: *const c_char) -> Id;
    /// The selector named `name`.
    fn sel_registerName(name: *const c_char) -> Id;
    /// Sends a message: called as a function of the method's signature.
    fn objc_msgSend();
}

extern "C" {
    /// The queue whose work the program's first thread does.
    static _dispatch_main_q: c_void;
    /// Has `work` done on a queue.
    fn dispatch_async_f(queue: *const c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
}

/// Whether the engine's loop has run once: the game's window is up.
static UP: AtomicBool = AtomicBool::new(false);
/// How often the game is brought to the front until then, and how many times at the most.
const FRONT: (Duration, u32) = (Duration::from_secs(2), 40);

/// What was in front before the game was brought there (an `NSRunningApplication`, kept).
static BEFORE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
/// How long after its loop first ran the game keeps the front, for its window to fill the screen.
const SETTLES: Duration = Duration::from_secs(4);

/// `NSActivityUserInitiatedAllowingIdleSystemSleep | NSActivityLatencyCritical`.
const ACTIVITY: usize = (0x00ff_ffff & !(1 << 20)) | 0xff_0000_0000;

/// Sends `receiver` a message without arguments.
///
/// # Safety
/// The receiver's method must take none and answer an object.
unsafe fn send(receiver: Id, selector: &CStr) -> Id {
    let f: unsafe extern "C" fn(Id, Id) -> Id = std::mem::transmute(objc_msgSend as *const ());
    f(receiver, sel_registerName(selector.as_ptr()))
}

/// Whether the game is what the person is at: the application in front.
pub fn in_front() -> bool {
    // SAFETY: each message is sent with its method's own signature; with no such class the answer to nil is nil.
    unsafe {
        let app = send(objc_getClass(c"NSApplication".as_ptr()), c"sharedApplication");
        let is: unsafe extern "C" fn(Id, Id) -> bool = std::mem::transmute(objc_msgSend as *const ());
        is(app, sel_registerName(c"isActive".as_ptr()))
    }
}

/// Tells the system, once, that what this process does matters while it is not in front.
pub fn keep_awake() {
    /// Makes sure it is told once.
    static TOLD: Once = Once::new();
    TOLD.call_once(|| {
        UP.store(true, Ordering::Release);
        // SAFETY: each message is sent with its method's own signature; the activity is retained for the life of the process.
        unsafe {
            let text: unsafe extern "C" fn(Id, Id, *const c_char) -> Id = std::mem::transmute(objc_msgSend as *const ());
            let begin: unsafe extern "C" fn(Id, Id, usize, Id) -> Id = std::mem::transmute(objc_msgSend as *const ());
            let reason = text(objc_getClass(c"NSString".as_ptr()), sel_registerName(c"stringWithUTF8String:".as_ptr()), c"palbot plays the game".as_ptr());
            let info = send(objc_getClass(c"NSProcessInfo".as_ptr()), c"processInfo");
            let activity = begin(info, sel_registerName(c"beginActivityWithOptions:reason:".as_ptr()), ACTIVITY, reason);
            send(activity, c"retain");
        }
        crate::log!("tick: the game's loop runs");
    });
}

/// Brings the game to the front, on the first thread, unless it is there.
extern "C" fn front(_: *mut c_void) {
    crate::guard("front", (), || {
        if UP.load(Ordering::Acquire) {
            return;
        }
        if in_front() {
            return;
        }
        // SAFETY: each message is sent with its method's own signature, on the thread AppKit wants it on.
        unsafe {
            let app = send(objc_getClass(c"NSApplication".as_ptr()), c"sharedApplication");
            let activate: unsafe extern "C" fn(Id, Id, bool) = std::mem::transmute(objc_msgSend as *const ());
            activate(app, sel_registerName(c"activateIgnoringOtherApps:".as_ptr()), true);
        }
        crate::log!("front: the game was behind another application");
    });
}

/// Gives the front back to what had it before the game took it, unless the person has turned to something else since.
extern "C" fn give_back(_: *mut c_void) {
    crate::guard("give_back", (), || {
        let before = BEFORE.swap(std::ptr::null_mut(), Ordering::AcqRel);
        if before.is_null() || !in_front() {
            return;
        }
        // SAFETY: each message is sent with its method's own signature, on the thread AppKit wants it on; what was in front
        // is kept since it was.
        unsafe {
            let app = send(objc_getClass(c"NSApplication".as_ptr()), c"sharedApplication");
            let can: unsafe extern "C" fn(Id, Id, Id) -> bool = std::mem::transmute(objc_msgSend as *const ());
            let yields = sel_registerName(c"yieldActivationToApplication:".as_ptr());
            if can(app, sel_registerName(c"respondsToSelector:".as_ptr()), yields) {
                let yield_to: unsafe extern "C" fn(Id, Id, Id) = std::mem::transmute(objc_msgSend as *const ());
                yield_to(app, yields, before);
            }
            let activate: unsafe extern "C" fn(Id, Id, usize) -> bool = std::mem::transmute(objc_msgSend as *const ());
            activate(before, sel_registerName(c"activateWithOptions:".as_ptr()), 0);
        }
        crate::log!("front: given back");
    });
}

/// Brings the game to the front while it starts. (It is started by the bot, not by a click, so macOS leaves whatever was
/// in front there; and a game that is not in front waits for ever for its window to fill the screen.)
pub fn come_to_front() {
    let _ = std::thread::Builder::new().name("palbridge-front".into()).spawn(|| {
        // (The system brings the game to the front by itself, before there is a window: what is there is looked up at once.)
        // SAFETY: each message is sent with its method's own signature; both classes may be asked from any thread.
        unsafe {
            let now = send(send(objc_getClass(c"NSWorkspace".as_ptr()), c"sharedWorkspace"), c"frontmostApplication");
            let pid: unsafe extern "C" fn(Id, Id) -> i32 = std::mem::transmute(objc_msgSend as *const ());
            if !now.is_null() && pid(now, sel_registerName(c"processIdentifier".as_ptr())) != std::process::id() as i32 {
                BEFORE.store(send(now, c"retain"), Ordering::Release);
            }
        }
        for _ in 0..FRONT.1 {
            std::thread::sleep(FRONT.0);
            if UP.load(Ordering::Acquire) {
                std::thread::sleep(SETTLES);
                // SAFETY: as below.
                unsafe { dispatch_async_f(&raw const _dispatch_main_q, std::ptr::null_mut(), give_back) };
                return;
            }
            // SAFETY: the queue is the system's own, and `front` wants no context.
            unsafe { dispatch_async_f(&raw const _dispatch_main_q, std::ptr::null_mut(), front) };
        }
    });
}
