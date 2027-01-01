//! How the bridge gets a foot in the game.
//!
//! dyld initialises an inserted library before the program it is inserted into ([`INIT`]). The game is signed for the
//! hardened runtime, but with the entitlements that allow this (`allow-dyld-environment-variables`,
//! `disable-library-validation`): nothing about it is changed or signed again.
//!
//! The one hook is the engine's tick. `UGameEngine::Tick` is virtual, so its address stands in the virtual table of the
//! game's own engine class; that word is pointed at [`hook_tick`], which runs the bot's requests and goes on to the
//! engine's own.

pub mod activity;
mod cursor;
pub mod macho;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use crate::ue::symbols;

/// `UGameEngine::Tick(float, bool)`.
type Tick = unsafe extern "C" fn(*mut u8, f32, bool);

/// The engine's own tick (0 until hooked).
static TICK: AtomicUsize = AtomicUsize::new(0);
/// How many words of the engine class's virtual table are looked through for the tick.
const TABLE_WORDS: usize = 200;
/// How long the main thread stays for the request that follows one it answered.
const LINGER: Duration = Duration::from_micros(400);
/// How long it stays for requests in one frame, at most.
const LINGER_MOST: Duration = Duration::from_millis(6);

/// Hook: the engine's tick, on the game's main thread, once a frame.
unsafe extern "C" fn hook_tick(engine: *mut u8, seconds: f32, idle: bool) {
    crate::guard("tick", (), || {
        activity::keep_awake();
        cursor::let_go();
        crate::ask::fps::frame();
        crate::ask::input::due();
        crate::jobs::MAIN.run(LINGER, LINGER_MOST);
    });
    let original: Tick = std::mem::transmute(TICK.load(Ordering::Acquire));
    original(engine, seconds, idle);
}

/// Puts the hook in place: the tick's address, looked up by name, is found in the engine class's virtual table.
fn hook() -> Result<(), String> {
    let known = symbols::get().ok_or("the engine's symbols were not found")?;
    let table = known.engine_table as *const usize;
    // SAFETY: the table is the executable's own data, longer than what is read of it.
    let words = unsafe { std::slice::from_raw_parts(table, TABLE_WORDS) };
    let at = words.iter().position(|w| *w == known.engine_tick).ok_or("the engine's tick is not in its class's virtual table")?;
    TICK.store(known.engine_tick, Ordering::Release);
    match macho::write_word(known.engine_table + 8 * at, hook_tick as *const () as usize) {
        true => Ok(()),
        false => Err("the engine class's virtual table cannot be written".into()),
    }
}

/// Puts the bridge in place, in the game alone.
extern "C" fn init() {
    crate::guard("init", (), || {
        if !crate::is_game() {
            return;
        }
        crate::log!("palbridge {} in pid {}", env!("CARGO_PKG_VERSION"), std::process::id());
        match symbols::load() {
            Ok(()) => crate::log!("symbols: all found"),
            Err(e) => crate::log!("symbols: {e}"),
        }
        match hook() {
            Ok(()) => crate::log!("tick: hooked"),
            Err(e) => crate::log!("tick: not hooked: {e}"),
        }
        activity::come_to_front();
        crate::server::spawn();
    });
}

/// Run by dyld when the library is loaded.
#[used]
#[link_section = "__DATA,__mod_init_func"]
static INIT: extern "C" fn() = init;
