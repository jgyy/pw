//! The command line: `palbot [run]` plays; the other commands look at or poke the running game.

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use serde_json::Value;

use crate::base::{default_state_dir, install_handlers};
use crate::bridge::{Bridge, DEFAULT_PORT};
use crate::host::launch::{self, Launcher};
use crate::host::lock::{self, BotLock};
use crate::host::mac::awake::KeepAwake;
use crate::host::service::{self, ServiceAction};
use crate::host::supervisor::{Stop, Supervisor, GRACE};
use crate::logging::{self, Handler, Level, Logger, RotatingFile, Sink, DEFAULT_FORMAT};
use crate::play::Player;
use crate::{log_error, log_info};

/// The logger of this module.
static LOG: Logger = Logger::new("palbot");

/// The size at which the log is rotated, and how many old ones are kept.
const LOG_FILES: (u64, usize) = (10_000_000, 3);

/// A bot that plays Palworld.
#[derive(Parser, Debug)]
#[command(name = "palbot", version, about)]
pub struct Cli {
    /// what to do (play, when left out)
    #[command(subcommand)]
    pub command: Option<Command>,
    /// the bridge's port
    #[arg(long, default_value_t = DEFAULT_PORT, global = true)]
    pub port: u16,
    /// where logs and what the bot learns go (default: ~/Library/Application Support/palbot)
    #[arg(long, global = true)]
    pub log_dir: Option<PathBuf>,
    /// log every look and action
    #[arg(short, long, global = true)]
    pub verbose: bool,
}

/// The commands.
#[derive(Subcommand, Debug)]
pub enum Command {
    /// Play: start the game (or attach to the bot's) and play until told to stop
    Run(RunArgs),
    /// Start the game with the bridge in it and return
    Launch(GameArgs),
    /// Stop playing: the bot (its service, or one in a terminal) and the game it started
    Stop,
    /// Show whether the bot and the game run, and how the character is
    Status,
    /// List the texts and buttons on screen
    Ui,
    /// Ask the bridge something as it is spelled there: a JSON list of requests
    Ask {
        /// the requests, such as '[{"find":{"class":"PalCharacter"}}]'
        requests: String,
    },
    /// Keep the bot playing in the background (launchd)
    Service {
        /// what to do with the service
        #[command(subcommand)]
        action: ServiceAction,
    },
}

/// How the game is started.
#[derive(clap::Args, Debug, Clone, Default)]
pub struct GameArgs {
    /// the game's application (default: /Applications/Palworld.app, or $PALWORLD_APP)
    #[arg(long)]
    pub game: Option<PathBuf>,
    /// play in a window instead of full screen
    #[arg(long)]
    pub windowed: bool,
}

/// How the bot plays.
#[derive(clap::Args, Debug, Clone)]
pub struct RunArgs {
    /// how the game is started
    #[command(flatten)]
    pub game: GameArgs,
    /// play on in the background, as a service
    #[arg(long)]
    pub detach: bool,
    /// the world the bot plays in (made when there is none of that name; no other is ever touched; default: the
    /// character's own, "ling's world")
    #[arg(long)]
    pub world: Option<String>,
    /// the character's name, given to it when its world is made
    #[arg(long, default_value = "ling")]
    pub name: String,
    /// stop after so many steps
    #[arg(long)]
    pub steps: Option<u64>,
}

impl RunArgs {
    /// The world to play in: a character has one of its own unless another is asked for.
    fn world(&self) -> String {
        self.world.clone().unwrap_or_else(|| format!("{}'s world", self.name))
    }
}

/// What the command line asks for when it says nothing.
fn default_run() -> RunArgs {
    RunArgs { game: GameArgs::default(), detach: false, world: None, name: "ling".into(), steps: None }
}

/// How the game is started, as the command line has it.
fn launcher(args: &GameArgs, state_dir: PathBuf, port: u16) -> Launcher {
    Launcher { app: args.game.clone().unwrap_or_else(launch::default_app), bridge: launch::default_bridge(), state_dir, port, full_screen: !args.windowed }
}

/// Tells an error; the exit code for it.
fn failed(e: impl std::fmt::Display) -> i32 {
    eprintln!("palbot: {e}");
    1
}

/// Plays; the exit code.
fn run(args: &RunArgs, words: &[String], state_dir: PathBuf, cli: &Cli) -> i32 {
    if args.detach {
        let words: Vec<String> = words.iter().filter(|w| *w != "--detach").cloned().collect();
        return service::detach(&words, &state_dir).map_or_else(failed, |()| 0);
    }
    let _lock = match BotLock::take(&state_dir) {
        Ok(Some(lock)) => lock,
        Ok(None) => return failed("another bot plays already (palbot stop ends it)"),
        Err(e) => return failed(format!("{}: {e}", state_dir.display())),
    };
    let level = if cli.verbose { Level::Debug } else { Level::Info };
    let mut handlers = vec![Handler { sink: Sink::Stderr, level, format: DEFAULT_FORMAT.into() }];
    if let Ok(file) = RotatingFile::new(state_dir.join("bot.log"), LOG_FILES.0, LOG_FILES.1) {
        handlers.push(Handler { sink: Sink::File(file), level, format: DEFAULT_FORMAT.into() });
    }
    logging::configure(level, handlers);
    install_handlers();
    let _awake = KeepAwake::start();
    let bridge = Bridge::new(cli.port);
    let player = Player::new(bridge.clone(), &state_dir, &args.world(), &args.name);
    let mut supervisor = Supervisor { launcher: launcher(&args.game, state_dir, cli.port), bridge, player, max_steps: args.steps };
    match supervisor.run() {
        Ok(()) => 0,
        Err(Stop::Interrupted(_)) => {
            log_info!(LOG, "told to stop: the game keeps running (palbot stop ends both)");
            0
        }
        Err(e) => {
            log_error!(LOG, "{e}");
            1
        }
    }
}

/// Stops the bot and the game it started; the exit code.
fn stop(launcher: &Launcher) -> i32 {
    match service::stop_if_active() {
        Ok(true) => println!("The bot's service is stopped."),
        Ok(false) => {}
        Err(e) => return failed(e),
    }
    if let Some(pid) = lock::holder(&launcher.state_dir).filter(|pid| *pid > 0) {
        // SAFETY: kill only sends a signal, to the process that holds the bot's lock.
        unsafe { libc::kill(pid, libc::SIGTERM) };
        for _ in 0..80 {
            if lock::holder(&launcher.state_dir).is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        println!("The bot (pid {pid}) was told to stop.");
    }
    match launcher.stop(GRACE) {
        Ok(true) => println!("The game is stopped."),
        Ok(false) => println!("The game does not run."),
        Err(e) => return failed(e),
    }
    0
}

/// Tells whether the bot and the game run; the exit code (3 when the game does not).
fn status(state_dir: &std::path::Path, bridge: &Bridge) -> i32 {
    match lock::holder(state_dir) {
        Some(pid) => println!("The bot plays (pid {pid})."),
        None => println!("The bot does not play."),
    }
    match bridge.ping() {
        Ok(ping) => println!("The game runs (pid {}) at {:.0} frames a second.", ping.pid, ping.fps),
        Err(_) => {
            println!("The game does not run, or has no bridge in it.");
            return 3;
        }
    }
    match crate::play::senses::Me::look(bridge) {
        Ok(Some(me)) => println!("{me}"),
        _ => println!("No world is being played."),
    }
    0
}

/// Runs the command line (`words` without the program's name); the process exit code.
pub fn main(words: Vec<String>) -> i32 {
    let cli = match Cli::try_parse_from(std::iter::once("palbot".to_string()).chain(words.iter().cloned())) {
        Ok(cli) => cli,
        Err(e) => {
            let _ = e.print();
            return e.exit_code();
        }
    };
    let state_dir = cli.log_dir.clone().unwrap_or_else(default_state_dir);
    let bridge = Bridge::new(cli.port);
    match &cli.command {
        None => run(&default_run(), &words, state_dir, &cli),
        Some(Command::Run(args)) => run(args, &words, state_dir, &cli),
        Some(Command::Launch(args)) => match launcher(args, state_dir, cli.port).start() {
            Ok(pid) => {
                println!("The game runs (pid {pid}).");
                0
            }
            Err(e) => failed(e),
        },
        Some(Command::Stop) => stop(&launcher(&GameArgs::default(), state_dir, cli.port)),
        Some(Command::Status) => status(&state_dir, &bridge),
        Some(Command::Ui) => match bridge.ui() {
            Ok(all) => {
                for w in all.iter().filter(|w| !w.text.is_empty() || w.kind == "button") {
                    println!("{:6} {:?} {} {:?}", w.kind, w.at.unwrap_or_default().map(f64::round), w.name, w.text);
                }
                0
            }
            Err(e) => failed(e),
        },
        Some(Command::Ask { requests }) => match serde_json::from_str::<Value>(requests).map_err(|e| e.to_string()).and_then(|r| bridge.raw(&r).map_err(|e| e.to_string())) {
            Ok(all) => {
                println!("{}", serde_json::to_string_pretty(&all).unwrap_or_default());
                0
            }
            Err(e) => failed(e),
        },
        Some(Command::Service { action }) => service::main(*action, &state_dir),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_full_screen_and_a_character_named_ling() {
        let cli = Cli::try_parse_from(["palbot", "run"]).unwrap();
        let Some(Command::Run(args)) = cli.command else { panic!("not run") };
        assert_eq!((args.world().as_str(), args.name.as_str(), args.detach), ("ling's world", "ling", false));
        assert!(launcher(&args.game, PathBuf::from("/s"), 1).full_screen);
        let bare = default_run();
        assert_eq!((bare.world, bare.name), (args.world, args.name));
    }

    #[test]
    fn a_window_and_another_name_are_had_for_the_asking() {
        let cli = Cli::try_parse_from(["palbot", "--port", "9", "run", "--windowed", "--name", "mei", "--steps", "5"]).unwrap();
        let Some(Command::Run(args)) = cli.command else { panic!("not run") };
        assert!(!launcher(&args.game, PathBuf::from("/s"), 1).full_screen);
        assert_eq!((args.name.as_str(), args.steps, cli.port), ("mei", Some(5), 9));
        assert_eq!(args.world(), "mei's world", "another character has another world");
        assert_eq!(RunArgs { world: Some("mine".into()), ..args }.world(), "mine");
        assert!(Cli::try_parse_from(["palbot", "fly"]).is_err());
    }
}
