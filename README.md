# palbot

A bot that plays Palworld on a Mac, by itself: it does the game's missions and works towards its achievements. It gathers,
builds a camp, makes tools and spheres, catches Pals and looks after them, learns technologies, eats, keeps away from what
is too strong for it, and gets up again when it dies.
Every decision is made in Rust.

It is written for the Mac App Store's build of the game (1.1, Apple silicon), in English.

## Playing

```sh
cargo build --release --workspace
./target/release/palbot run
```

The first time this makes a new single-player world called `ling's world`, on the Casual difficulty, with a character
called `ling`; from then on it goes on in that world. It never plays in, changes or deletes another one. Ctrl+C stops
the bot and leaves the game running; `palbot stop` ends both.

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

The bot looks at how things are and does the next small bit of what matters most (`src/play/goals/mod.rs`), about ten
times a second:

1. get away from a fight it cannot win: it reckons how long all who fight it would take to beat, and what they would cost
   it meanwhile. Once it runs it goes on until it is well away, and does not go back there at once
   (`src/play/fight/flight.rs`). Otherwise fight back, one foe after the other, and send its own Pal to help;
2. go on with the fight it is in: nothing below is begun in the middle of one;
3. eat when hungry, and feed the Pals that go with it; use what does good for ever (technology books, remedies, manuals for
   its Pals to read). Before it leaves the base it takes berries along, out of the box that the Pals there eat from. Out in the land
   with nothing left it eats what grows close by, and where nothing does it goes home to eat, before all else: nobody gets well on an
   empty stomach;
4. spend status points (stamina and health above all), learn what the missions take and then the next technology, with the
   points that bosses give as well; and look at whatever the game marks as new; and when the build menu goes on flashing, it is opened once, which ends that;
5. throw off what weighs it down, and have what is worn repaired when a bench for that is near; and put away what is of no use on
   the way while there is little room in the pack (`src/play/goals/pack.rs`): with all of its 42 places taken nothing is picked up
   any more, however light it is. What it has begun where it stands, at a bench or a building, is finished before it goes
   anywhere else; and something to wear is made early, for at night the cold takes health and food from whoever has nothing on;
6. see to its Pals and its base when those are not too far: those that fainted come round in the Palbox, those who are of use
   just by going along and the strongest who are well go with the character instead (`src/play/camp/palbox.rs`), others work at
   the camp, those who make the rest better at it among the first, and each of them has a bed. What the base's own missions
   ask for to raise its level is built, and the level raised, one after the other. Within 900 m of the base that comes before
   the missions below, unless the character is out and one of those leads to a place less than twice as far off as home: what can
   be built at once first, on level ground that a way leads to from the Palbox, then what is to be
   gathered, then Pals hunted for what they shed. Ingots for all of it are smelted in one go, and it does something else until
   they are ready. The lab of the base is never left without something to research, the least work first
   (`src/play/camp/lab.rs`); from the expedition station some of those who wait in the Palbox are sent out as soon as nobody is
   (`src/play/camp/trips.rs`); and a building of the plan that everything lies there for is put up while it is there, whatever
   mission waits;
7. go back for what was dropped at the last death, unless people with guns stand there (on the Casual difficulty nothing is);
8. catch a Pal of a kind it never caught, or go and see an area it never was in, when that is close by;
9. do the mission the game has set, and those that people give: build, make, gather, go somewhere and talk, catch a Pal
   (it knows from the game's spawners where each kind lives), hand one over, or show one: of a kind, or with a passive skill. Of
   the places missions lead to the
   nearest comes first, where the story goes on rather than elsewhere. Cakes are baked of what Pals give at a ranch at the base, day
   after day, and others grow there (`src/play/goals/bake.rs`). Bosses in towers wait until the character and its Pals are a match for them. For the mission that counts
   bosses out in the land it goes to the nearest one of no higher level than its own that it has not beaten yet
   (`src/play/wilds/chiefs.rs`), by the game's own table of them; caught counts as beaten. Some of them are in a sealed
   realm, and only its door is at their place: it goes in there, catches the boss or beats it, and comes out again
   (`src/play/fight/realm.rs`);
10. finish what is half built further off, work off and collect what a bench is making, put what there is too much of
    into a chest;
11. catch other Pals, see areas further off, then the next thing in the plan: tools, weapons, clothes, spheres, and the
    camp's buildings;
12. gather what is missing for that.

A sphere is aimed at the middle of the Pal's body, which for one that floats is well above the ground (`src/play/fight/aim.rs`).
A Pal that is wanted is struck until a sphere is likely to hold it, never so hard that the next blow might kill it, and its
own Pal is called back before that. While the sphere shakes the character stays near, to throw the next one at once. Places
among its five Pals are kept free for those that people ask for; whoever wants to see one is shown it before it is given away.

On a long walk it turns aside for chests, effigies, notes and statues, as far as each is worth it and no longer than it should take,
and picks up what lies on its way without stopping. With no mission to do it goes for effigies and notes wherever they are
(`src/play/goals/prizes.rs`). No Pal is hunted near villagers and their guards: a blow or a sphere that goes wrong there is
a crime, and the guards shoot for it.

A boss is fought from afar (`src/play/fight/skirmish.rs`): its strongest Pal goes in, and the character shoots from 9 to 22 m off,
gets away when the boss comes near, and strikes only when it has no bolts left.
In a fight it steps aside from attacks that are meant for it (`src/play/fight/dodge.rs`): past them, or away from those that hit
all around. A step costs 30 of a hundred breaths, so that much is always kept. Its Pals are given the moves that count for the
most against the foe, the one that is best against it goes first, one that lags behind is called back to it, and the skills that
they use by themselves once told to, such as shooting along with the character, are used as soon as they are ready
(`src/play/fight/skills.rs`); what they take for that is made when one of them is there. Those that become a shield or a weapon in
the character's hands are not used. Who helps just by going along has a place among the five: one gets the character up again when
it is down, one shoots at whom it fights, one makes its blows harder, one carries a part of its things. A Pal that is all but beaten is called back, and the next one sent in
(`src/play/fight/mend.rs`). One that fainted all the same is brought to the Palbox as soon as the fight is over, for it comes round nowhere
else, and is taken along again once it is well; one that is hurt is given a remedy when there is more than the character needs.

A kind of Pal is looked for from one place where it lives to the next, rather ahead of the character than behind it, and
not again for eight minutes where it has just looked about.

### How it walks

Along the way the game's navigation finds. Where that knows none, it feels out the lie of the land by lines drawn down
through the world (`src/play/walk/land/`) and finds its own way over it: on foot, swimming, up walls that its breath lasts
for, up ladders, down ledges, and through the air on the glider, up on draughts of air where there are any. It keeps away
from people with guns, from where those live who attack on sight and are too strong for it, and from places where it got
stuck before; where that was often is remembered over restarts (`memory.json`). And when it has stood still for 20 seconds with
somewhere to go, whatever the reason, it leaves that for a while and does something else (`src/play/wait.rs`).

- It travels fast (`src/play/roads/`): when the way to a statue it has unlocked, and on from another one near the goal, is a good
  deal shorter than the way there, it goes that way, over the map as a player does. From anywhere in its camp the map takes it
  to a statue at once. What is near is reckoned by that as well.
- The game has the cliffs and rocks of a place only from some 300 m on; from further off there is but the bare land, up to seventy
  metres higher or lower. So what was felt from afar is felt anew from near by, and where the ground ahead has become another the
  way is looked for anew before the character gets there.
- Where nothing leads to a goal close by, it feels its way from there to the open instead: a building's door may be on the side
  away from it. By the same way in reverse it finds its way out (`src/play/walk/door.rs`). It does the same for a goal with a
  mountain over it, as soon as that is near enough: seen from above a cave has no way in, and it would climb on top of it. It goes
  in on foot or swimming; a hole in the roof is no way in, and a cave without one is left alone. It keeps the way it came in by, and
  goes out by that again.
- Between walls, fences and buildings it feels out the way with the shape of its own body (`src/play/walk/near.rs`): one with room
  to spare first, then one that it just fits through. It does so as soon as something is in the way near the goal, and elsewhere
  when it has taken hold of a wall for the second time that it did not mean to climb.
- It runs until it has 30 of a hundred breaths left, and again from 75: there is always enough for a wall or a step aside.
- The goal's height counts: it goes up to who stands on a cliff or a platform, not to the foot of it or the roof over it.
- Before it drops down a ledge it feels out where exactly the edge is, and goes straight over it; a step or two it walks down. A long
  way that is broken off for something on the way is gone on with afterwards, and not worked out anew.
- What a climb and a ledge count for was measured (a ledge takes seven seconds, a way round of 25 m five). Each climb that
  failed makes the next one thereabouts dearer, so that it soon goes round a cliff; and on its way down it climbs nothing. A drop of
  more than six metres counts for eight times what it is deeper than that: a cliff is gone round unless that is a long way. Before a
  deep one, and before a flight from a draught of air, it gets its breath back: without any the glider folds up in the air.
- Ways are pulled straight, and it feels ahead for what stands in the way and goes by it in good time.
- It is told where to run, not which keys to hold: which of W, A, S and D lead there is found in the game at every frame, as
  the view turns (`bridge/src/ask/input.rs`). The view turns smoothly, looks some way ahead, and is not turned for a tree
  or a corner of a few steps.
- What matters most is weighed again on the run. What does not work is left aside for ten minutes, over a restart as well,
  so that nothing holds it up for ever.

The log tells every minute how far it is with the game's 84 achievements. They are only read: the bridge refuses to
unlock one, or to complete a mission.

### Playing fair

The bot plays as a player could: with the keys, and with the functions the game's menus call when a button is pressed. It
does not teleport, give itself items, experience or levels, or change the world's rules; the bridge refuses to call the
game's functions for that (`bridge/src/ue/call.rs`). There is one exception, by choice: the whole game runs twice as fast
(`FASTER` in `src/base/mod.rs`; 1 is the game's own pace, and the bridge takes nothing above 2). Everything in it is faster alike,
the character, its foes and the work at the base; what there is to earn, to catch and to find stays as it is. It does read more than the screen shows, such as where things lie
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
that), `palbot service stop` ends it until it is started again, and `palbot service uninstall` removes it. `stop`,
`restart`, `disable` and `uninstall` also end a bot that was started by `palbot run` outside the service; the game keeps
running.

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
