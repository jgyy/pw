# palbot

A bot that plays Palworld on a Mac, by itself: it gathers, builds a camp, makes tools and spheres, catches Pals, puts
them to work, learns technologies, eats, keeps away from what is too strong for it, and gets up again when it dies.
Every decision is made in Rust.

It is written for the Mac App Store's build of the game (1.1, Apple silicon), in English.

## Playing

```sh
cargo build --release --workspace
./target/release/palbot run
```

The first time this makes a new single-player world called `ling's world`, with a character called `ling`; from then on
it goes on in that world. It never plays in, changes or deletes another one. Ctrl+C stops the bot and leaves the game
running; `palbot stop` ends both.

| Command | What it does |
|---|---|
| `palbot run` | plays, in this terminal (`--detach`: in the background; `--steps N`: stops after N steps) |
| `palbot run --windowed` | plays in a window instead of full screen |
| `palbot run --name N` | plays the character `N` in a world of its own (`N's world`), made when there is none |
| `palbot run --world W` | plays in the world `W` instead |
| `palbot launch` | only starts the game |
| `palbot stop` | stops the bot, and the game if the bot started it |
| `palbot status` | tells whether the bot and the game run, the frame rate, and how the character is |
| `palbot ui` | lists the texts and buttons on screen |
| `palbot ask '[..]'` | asks the bridge something, to look into the game (see below) |
| `palbot service start\|stop\|restart\|enable\|disable\|status\|logs\|uninstall` | keeps the bot playing around the clock |

`-v` logs every look and action. The log, what the bot remembers, and the game's own output are in
`~/Library/Application Support/palbot` (`bot.log`, `memory.json`, `graphics.json`, `game.log`).

## What the bot sets in the game

At every start, through the game's own options:

- **Full screen**, unless `--windowed`.
- **Every volume at its most.** (The game's volumes; the Mac's own is left alone.)
- **30 to 60 frames a second.** A counter in the top left corner shows the live rate. When the average of 15 seconds of
  play falls under 30 the graphics go one step down, over 60 one step up. The steps go from the lowest preset at a third
  of the screen's width to the highest at all of it (`src/host/graphics.rs`). A step that proved too dear is not tried
  again for 20 minutes. `PALBOT_FPS=0` hides the counter.

These stay set when the bot is gone: the game keeps its display mode and resolution.

## How it works

```
palbot (src/)  --HTTP on 127.0.0.1:15542-->  libpalbridge.dylib (bridge/), inside the game
```

The game is started with a small library inserted (`DYLD_INSERT_LIBRARIES`, which this build allows; nothing in the
application is changed). The bridge makes no decisions. Between two frames, on the game's own thread, it answers what it
is asked: it finds the game's objects, reads their values, calls their functions, lists what is on screen, and hands the
game keys. Because the keys are given to the game itself, it plays in the background too, and the Mac can be used
meanwhile.

The bot looks at how things are and does the next small bit of what matters most (`src/play/goals.rs`), about ten times a
second:

1. get away from anyone far too strong, or from anyone near when badly hurt;
2. eat when hungry;
3. spend status points, learn the next technology;
4. go back for what was dropped at the last death;
5. finish what is half built, work off and collect what a bench is making;
6. send a caught Pal to work at the camp; raise the camp's level when its missions are done;
7. catch a Pal that is near, when there is a sphere and the character is well: strike it until it is weak, then throw;
8. the next thing in the plan: workbench, axe, pickaxe, bat, Palbox, chest, spheres, campfire, Pal bed, bed, clothes,
   food box, berry plantation, shield, logging site, stone pit, a better bat;
9. gather what is missing for that, opening chests and touching statues and effigies on the way.

It walks along the way the game's navigation finds, and breaks out when it gets no nearer. What does not work is left
aside for ten minutes, so that nothing holds it up for ever.

### Playing fair

The bot plays as a player could: with the keys, and with the functions the game's menus call when a button is pressed. It
does not teleport, give itself items, experience or levels, or change the world's rules; the bridge refuses to call the
game's functions for that (`bridge/src/ue/call.rs`). It does read more than the screen shows, such as where things lie
about it. It is for a single-player world: do not take it to other people's servers.

### When things go wrong

A game that crashes, draws nothing for a minute, or is stuck in its menus is started again, and play goes on in the same
world. A character that dies rises at its camp. Six starts
within a quarter of an hour that come to nothing end the bot instead. Only the game the bot itself started is ever
stopped. If Palworld was started by hand, it has no bridge in it: quit it, and let the bot start its own.

## Around the clock

```sh
palbot service start
```

installs a launchd agent (`launchd/palbot.plist`) and starts it: the bot plays in the background, is started again when
it fails, and keeps the Mac awake while it plays. `palbot service enable` also starts it at every login (`disable` ends
that), `palbot service stop` ends it until it is started again, and `palbot service uninstall` removes it.

## Looking into the game

`palbot ask` sends the bridge a JSON list of requests, which it answers in one go:

```sh
palbot ask '[{"find":{"class":"PalCharacter","get":["CharacterParameterComponent.IndividualParameter.SaveParameter.CharacterID"]}}]'
palbot ask '[{"describe":{"class":"PalTechnologyData"}}]'
palbot ask '[{"get":{"of":"first:PalPlayerCharacter","get":["RootComponent.RelativeLocation"]}}]'
palbot ask '[{"call":{"of":"first:PalOptionSubsystem","function":"GetAudioSettings"}}]'
palbot ask '[{"input":[{"tap":"SpaceBar"}]}]'
```

The requests are described in `bridge/src/ask/mod.rs`. After an update of the game, look here first when something no
longer works: the bridge finds the engine's functions by their names, so most updates leave it working.

## Developing

The rules every change keeps are in [CLAUDE.md](CLAUDE.md).

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --release --workspace
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --document-private-items
```
