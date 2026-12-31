//! What keeps the game and the bot going: the game's process, its display, sound and graphics, crashes and hangs, the
//! Mac kept awake, and the bot as a background service.

pub mod graphics;
pub mod launch;
pub mod lock;
pub mod mac;
pub mod options;
pub mod service;
pub mod supervisor;
pub mod watch;
