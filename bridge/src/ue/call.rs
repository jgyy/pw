//! The game's functions, called by name the way its own scripts call them (`UObject::ProcessEvent`): the parameters are
//! laid out in one block of memory, as the engine describes them.
//!
//! What a player could not do is refused here, whoever asks: see [`refused`].

use serde_json::{Map, Value};

use super::fields::{self, Field};
use super::names::Name;
use super::objects::{self, Object};
use super::{read, symbols, write};

/// `FUNC_Static`: a function that needs no object of its own.
const STATIC: u32 = 0x2000;
/// How memory for a function's parameters is aligned.
const ALIGNED: usize = 16;
/// Parts of the names of functions that are for the game's developers, or do what the rules of the game do not allow a player
/// (any case). What moves a character other than by walking is among them, and what hands out items, experience, blows, finished missions or
/// achievements.
const REFUSED: [&str; 29] = [
    "debug",
    "cheat",
    "teleport",
    "serverinternal",
    "setactorlocation",
    "setactortransform",
    "setworldlocation",
    "setworldtransform",
    "addworldoffset",
    "addactorworldoffset",
    "launchcharacter",
    "consolecommand",
    "destroyactor",
    "customtimedilation",
    "setmaxwalkspeed",
    "additem_",
    "addexp",
    "grant",
    "requestdamage",
    "requestobtain",
    "completequest",
    "progressquest",
    "jumptoquest",
    "orderquest",
    "setcancomplete",
    "addkillcount",
    "unlockachievement",
    "writeachievement",
    "levelachievement",
];
/// The classes none of whose functions are called.
const REFUSED_CLASSES: [&str; 2] = ["CheatManager", "PalCheatManager"];

/// The function that sets how fast the whole game runs, its parameter for that, and the least and the most it is given: the one rule
/// of the game that whoever plays has chosen to have otherwise.
const PACE: (&str, &str, f64, f64) = ("SetGlobalTimeDilation", "TimeDilation", 1.0, 2.0);

/// Why the game is not set to run as fast as `args` say (None: it is, or `name` is another function).
fn too_fast(name: &str, args: &Map<String, Value>) -> Option<String> {
    let pace = args.iter().find(|(key, _)| key.eq_ignore_ascii_case(PACE.1)).and_then(|(_, pace)| pace.as_f64());
    let fits = pace.is_some_and(|pace| (PACE.2..=PACE.3).contains(&pace));
    (name.eq_ignore_ascii_case(PACE.0) && !fits).then(|| format!("{name} takes {} to {} only", PACE.2, PACE.3))
}

/// Memory of the engine's allocator, zeroed.
///
/// # Safety
/// On the main thread, with the symbols found.
pub unsafe fn allocate(size: usize) -> usize {
    let Some(known) = symbols::get() else { return 0 };
    let malloc: unsafe extern "C" fn(usize, u32) -> usize = std::mem::transmute(known.malloc);
    let memory = malloc(size.max(ALIGNED), ALIGNED as u32);
    std::ptr::write_bytes(memory as *mut u8, 0, size.max(ALIGNED));
    memory
}

/// Gives memory back to the engine's allocator (null: nothing).
///
/// # Safety
/// `addr` must come from that allocator and be used no more.
pub unsafe fn free(addr: usize) {
    if let Some(known) = symbols::get().filter(|_| addr != 0) {
        let free: unsafe extern "C" fn(usize) = std::mem::transmute(known.free);
        free(addr);
    }
}

/// Why the function `name` of an object of these `classes` is not called (None: it is).
pub fn refused(classes: &[String], name: &str) -> Option<String> {
    let low = name.to_lowercase();
    let class = classes.iter().find(|c| REFUSED_CLASSES.contains(&c.as_str())).map(String::as_str);
    class.or_else(|| REFUSED.iter().copied().find(|r| low.contains(r))).map(|why| format!("{name} is not for a player ({why})"))
}

/// A function's parameters and answer, for people: `(Amount: int32, out Left: int32) -> bool`.
pub fn signature(function: Object) -> String {
    let all = fields::own(function);
    let told = |f: &Field| format!("{}{}: {}", if f.is_out() { "out " } else { "" }, f.name, f.told());
    let given = all.iter().filter(|f| f.is_parameter() && !f.is_return()).map(told).collect::<Vec<_>>().join(", ");
    let answer = all.iter().find(|f| f.is_return()).map_or(String::new(), |f| format!(" -> {}", f.told()));
    let own = if fields::function_flags(function) & STATIC != 0 { "static " } else { "" };
    format!("{own}({given}){answer}")
}

/// A function's parameters in memory, given back with what they hold when dropped.
pub struct Frame {
    /// the function
    function: Object,
    /// the memory
    pub addr: usize,
    /// the function's parameters
    pub fields: Vec<Field>,
}

impl Frame {
    /// Room for the parameters of `function`, each as the engine first makes it.
    ///
    /// # Safety
    /// `function` must be a function of the engine's; on the main thread.
    unsafe fn new(function: Object) -> Result<Frame, String> {
        let known = symbols::get().ok_or("no symbols")?;
        let addr = allocate(fields::size(function));
        let init: unsafe extern "C" fn(usize, usize, i32) = std::mem::transmute(known.init_struct);
        init(function.0, addr, 1);
        Ok(Frame { function, addr, fields: fields::own(function).into_iter().filter(Field::is_parameter).collect() })
    }

    /// What the function answered: its answer as `return`, what else it filled in by name.
    pub fn answers(&self) -> Value {
        // SAFETY: the frame is live, and laid out as its fields say.
        self.fields.iter().filter(|f| f.is_out()).map(|f| (if f.is_return() { "return".to_string() } else { f.name.clone() }, unsafe { read::field(f, self.addr) })).collect::<Map<_, _>>().into()
    }

    /// Where the function's answer is.
    pub fn answer(&self) -> Option<usize> {
        self.fields.iter().find(|f| f.is_return()).map(|f| self.addr + f.place)
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        // SAFETY: the frame was made by `new` and is used no more.
        unsafe {
            if let Some(known) = symbols::get() {
                let destroy: unsafe extern "C" fn(usize, usize, i32) = std::mem::transmute(known.destroy_struct);
                destroy(self.function.0, self.addr, 1);
            }
            free(self.addr);
        }
    }
}

/// The function `name` of `object`'s class.
fn find(object: Object, name: &str) -> Option<Object> {
    let known = symbols::get()?;
    // SAFETY: the function's own signature, on the main thread (`1`: its bases' functions too).
    unsafe {
        let find: unsafe extern "C" fn(usize, u64, i32) -> usize = std::mem::transmute(known.find_function);
        Object::new(find(object.class().0, Name::of(name, false).word(), 1))
    }
}

/// Calls the function `name` of `object` with `args` by name; its parameters after the call.
pub fn call(object: Object, name: &str, args: &Map<String, Value>) -> Result<Frame, String> {
    let known = symbols::get().ok_or("no symbols")?;
    let mut classes = vec![object.class().name().text()];
    let mut up = fields::base(object.class());
    while let Some(class) = up {
        classes.push(class.name().text());
        up = fields::base(class);
    }
    if let Some(why) = refused(&classes, name).or_else(|| too_fast(name, args)) {
        return Err(why);
    }
    let function = find(object, name).ok_or_else(|| format!("{} has no function {name}", classes[0]))?;
    // SAFETY: on the main thread between two ticks; the frame has room for the function's parameters, laid out as it takes them.
    unsafe {
        let frame = Frame::new(function)?;
        for (name, value) in args {
            let field = frame.fields.iter().find(|f| f.name.eq_ignore_ascii_case(name)).ok_or_else(|| format!("no parameter {name}: {}", signature(function)))?;
            write::field(field, frame.addr + field.place, value)?;
        }
        let is_actor = objects::class("Actor").is_some_and(|actor| object.is(actor));
        let process: unsafe extern "C" fn(usize, usize, usize) = std::mem::transmute(if is_actor { known.actor_process_event } else { known.process_event });
        process(object.0, function.0, frame.addr);
        Ok(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_player_cannot_do_is_refused() {
        let player = ["BP_PalPlayerController_C".to_string(), "PlayerController".to_string()];
        for name in [
            "Debug_AddMoney_ToServer",
            "K2_SetActorLocation",
            "K2_TeleportTo",
            "AddItem_ServerInternal",
            "EnableCheats",
            "UnlockAchievement",
            "NotifyUnlockAchievement_ToClient",
            "WriteAchievementProgress",
            "UnlockBaseCampLevelAchievement",
            "RequestCompleteQuest_ToServer",
            "RequestProgressQuest_ToServer",
            "RequestJumpToQuestBlock_ToServer",
            "RequestCompleteQuestTreeForce_ToServer",
        ] {
            assert!(refused(&player, name).is_some(), "{name}");
        }
        for name in ["AddMovementInput", "Jump", "SetControlRotation", "GetHP", "K2_GetActorLocation", "GetCachedAchievementProgress", "CacheAchievements"] {
            assert!(refused(&player, name).is_none(), "{name}");
        }
        assert!(refused(&["PalCheatManager".to_string()], "GetHP").is_some());
    }

    #[test]
    fn the_game_runs_at_most_twice_as_fast() {
        let at = |pace: Value| too_fast("SetGlobalTimeDilation", serde_json::json!({ "TimeDilation": pace }).as_object().unwrap());
        assert!(at(1.0.into()).is_none() && at(2.0.into()).is_none());
        assert!(at(0.5.into()).is_some() && at(4.0.into()).is_some() && at(Value::Null).is_some());
        assert!(too_fast("GetHP", &Map::new()).is_none());
        assert!(refused(&["GameplayStatics".to_string()], "SetGlobalTimeDilation").is_none());
        assert!(refused(&["Actor".to_string()], "SetCustomTimeDilation").is_some(), "nobody runs faster than the others");
    }
}
