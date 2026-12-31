//! The game's own options, set through its options menu's functions once it runs: full screen, every volume at its
//! most, and the graphics (see [`super::graphics`]). (The game keeps its display mode and forgets the volume, so all of
//! them are set at every start.)

use serde_json::{json, Value};

use super::graphics::{size, Rung};
use crate::base::JsonExt;
use crate::bridge::{Bridge, BridgeError};

/// The game's options.
const OPTIONS: &str = "first:PalOptionSubsystem";

/// The window mode wanted (`EWindowMode`).
fn window(full_screen: bool) -> &'static str {
    if full_screen {
        "Fullscreen"
    } else {
        "Windowed"
    }
}

/// Raises every volume of the game's audio options to 1, its most; the lowest there is then, read back.
pub fn full_volume(bridge: &Bridge) -> Result<f64, BridgeError> {
    let mut audio = bridge.call(OPTIONS, "GetAudioSettings", Value::Null)?["return"].take();
    if let Some(all) = audio.as_object_mut() {
        all.values_mut().filter(|v| v.is_f64()).for_each(|v| *v = json!(1.0));
    }
    bridge.call(OPTIONS, "SetAudioSettings", json!({ "InAudioSettings": audio }))?;
    let now = &bridge.call(OPTIONS, "GetAudioSettings", Value::Null)?["return"];
    Ok(now.as_object().map_or(0.0, |all| all.values().filter(|v| v.is_f64()).map(JsonExt::float).fold(1.0, f64::min)))
}

/// Sets the graphics to a step of the ladder and the window mode; the size and mode the game then tells of.
pub fn graphics(bridge: &Bridge, rung: Rung, full_screen: bool) -> Result<String, BridgeError> {
    let now = bridge.call(OPTIONS, "GetGraphicsSettings", Value::Null)?["return"].take();
    let mut wanted = bridge.call(OPTIONS, "ApplyGraphicsPreset", json!({ "OutSettings": now, "GraphicsLevel": rung.preset }))?["OutSettings"].take();
    let offered: Vec<(i64, i64)> = bridge.call(OPTIONS, "GetSupportScreenSizes", Value::Null)?["SupportResolutions"].list().iter().map(|s| (s["X"].int(), s["Y"].int())).collect();
    let (x, y) = size(&offered, rung.width).unwrap_or((now["ScreenResolution"]["X"].int(), now["ScreenResolution"]["Y"].int()));
    wanted["ScreenResolution"] = json!({ "X": x, "Y": y });
    wanted["WindowMode"] = json!(window(full_screen));
    if wanted != now {
        bridge.call(OPTIONS, "SetGraphicsSettings", json!({ "InGraphicsSettings": wanted }))?;
    }
    let now = &bridge.call(OPTIONS, "GetGraphicsSettings", Value::Null)?["return"];
    Ok(format!("{}, {}x{}, {}", now["GraphicsLevel"].s(), now["ScreenResolution"]["X"].int(), now["ScreenResolution"]["Y"].int(), now["WindowMode"].s()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_modes_are_the_engine_s() {
        assert_eq!((window(true), window(false)), ("Fullscreen", "Windowed"));
    }
}
