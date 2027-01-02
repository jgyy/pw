//! The fight with a boss. What a boss does to somebody who stands beside it costs half of their health at a time, and a sword hardly
//! scratches it; a bolt takes six times as much. So its strongest Pal goes in, and the character keeps off and shoots: it gets away when
//! the boss comes near, and rolls out of the way of what is meant for it. It strikes only when it has nothing left to shoot with.

use super::super::senses::{Me, Other};
use super::super::walk::{steer, Progress};
use super::super::{beat, Player, Step};
use super::dodge;
use super::flight::REACHED;
use crate::bridge::{BridgeError, Input};
use crate::log_debug;
use crate::logging::Logger;

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.pals");

/// How near a boss is for the character to get away from it first, and how far off for it to come nearer.
const KEEPS: (f64, f64) = (900.0, 2200.0);
/// How many steps it gets away from one that comes after it before it shoots all the same.
const DRAWS: u32 = 12;

impl Player {
    /// Keeps off a boss and shoots at it; nothing when it is no boss, or there is nothing to shoot with.
    pub(in crate::play) fn skirmish(&mut self, me: &Me, foe: &Other) -> Result<Option<Step>, BridgeError> {
        let far = me.at.far(foe.at);
        if !foe.chief() || me.swimming || me.climbing || me.falling || far > KEEPS.1 {
            return Ok(None);
        }
        let Some((bow, _)) = self.bow(foe)? else { return Ok(None) };
        self.send_out(me, foe)?;
        let what = format!("{} draws", foe.id);
        let draws = self.tries.get(&what).copied().unwrap_or(0);
        if far < KEEPS.0 && draws < DRAWS {
            self.tries.insert(what, draws + 1);
            let to = match self.haven(me, foe.at) {
                Some(to) => to,
                None => self.refuge(me, foe.at)?,
            };
            self.walker.dash = true;
            let gets = self.walker.to(&self.bridge, me, to, REACHED);
            self.walker.dash = false;
            if gets? != Progress::Walking {
                // (Up against something it shoots from where it stands.)
                self.refuge = None;
                self.tries.insert(format!("{} draws", foe.id), DRAWS);
            }
            return Ok(Some(Step::Acted));
        }
        // (Behind a rock nothing hits it: it goes to where it sees it.)
        if far >= KEEPS.0 && !self.clear_to(me, foe.at)? {
            return Ok(None);
        }
        self.tries.remove(&what);
        self.shoot(me, foe, &bow).map(Some)
    }

    /// Rolls out of the way of the attack `action` of somebody so far off along `yaw`, looking where `view` tells, on the one side or the
    /// other; and runs on from who comes down on it.
    pub(in crate::play) fn roll(&mut self, kind: &str, action: &str, view: Input, (yaw, far): (f64, f64), right: bool) -> Result<(), BridgeError> {
        log_debug!(LOG, "the {kind} begins with {action}: rolling");
        self.rolled = Some(std::time::Instant::now());
        // (The step goes where the keys lead that are down when its key is pressed: pressed along with them it goes where it was heading
        // before.)
        let way = dodge::way(action, yaw, far, right);
        let hands = ["LeftMouseButton", "RightMouseButton"].map(Input::Release);
        self.bridge.input(&[view].into_iter().chain(hands).chain(steer(way, 230)).collect::<Vec<_>>())?;
        beat(dodge::LEADS);
        self.bridge.input(&[Input::Tap("LeftControl")])?;
        beat(200);
        if let Some(long) = dodge::runs_on(action) {
            self.bridge.input(&steer(way, long).into_iter().chain([Input::Hold("LeftShift", long)]).collect::<Vec<_>>())?;
            beat(long);
        }
        Ok(())
    }
}
