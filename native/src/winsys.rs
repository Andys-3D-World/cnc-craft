//! FENSTER-SYSTEM UNTER LINUX: Wayland oder X11. Das Fenster-Paket (winit 0.30) kann unter Wayland noch keine Dateien
//! annehmen, die man aufs Fenster zieht (Issue #48; erst winit 0.31 kann es). Unter X11 geht es, auch auf einem
//! Wayland-Desktop (dann läuft das Programm über XWayland). Darum lässt es sich wählen: „Einrichten → Programm“, es gilt ab
//! dem nächsten Start. „Automatisch“ ist wie immer: Wayland, wenn es da ist, sonst X11. Mac und Windows haben keine Wahl.
//!
//! Die Wahl darf nie verhindern, dass das Programm startet: Was es auf diesem Computer nicht gibt, wird übergangen, und geht
//! mit der Wahl kein Fenster auf, steht sie danach wieder auf „Automatisch“ (`failed`).
use crate::natstore::Store;
use crate::settings::Settings;
use std::sync::OnceLock;

pub const KEY: &str = "cnc_craft_window_system";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Sys {
    #[default]
    Auto,
    Wayland,
    X11,
}

pub const ALL: [Sys; 3] = [Sys::Auto, Sys::Wayland, Sys::X11];

impl Sys {
    pub fn id(self) -> &'static str {
        match self {
            Sys::Auto => "auto",
            Sys::Wayland => "wayland",
            Sys::X11 => "x11",
        }
    }
    /// Eigennamen, in jeder Sprache gleich (Auto bekommt seinen Text in progset.rs)
    pub fn name(self) -> &'static str {
        match self {
            Sys::Auto => "",
            Sys::Wayland => "Wayland",
            Sys::X11 => "X11 (XWayland)",
        }
    }
}

/// gibt es hier etwas zu wählen? (`CNC_NATIVE_LINUX`: nur zum Ansehen auf anderen Systemen)
pub fn here() -> bool {
    cfg!(target_os = "linux") || std::env::var_os("CNC_NATIVE_LINUX").is_some()
}

/// gemerkte Wahl
pub fn load(st: &Settings) -> Sys {
    let v = st.get(KEY);
    ALL.into_iter().find(|s| v.as_deref() == Some(s.id())).unwrap_or_default()
}

/// Womit dieser Start das Fenster öffnen soll: `Auto` = winit entscheidet. Nur was es gibt; `again` = zweiter Versuch nach
/// einem Fehler (gpu.rs)
fn plan(want: Sys, wayland: bool, x11: bool, again: bool) -> Sys {
    match want {
        _ if again => Sys::Auto,
        Sys::Wayland if wayland => want,
        Sys::X11 if x11 => want,
        _ => Sys::Auto,
    }
}

/// Was winit bei `Auto` nimmt: Wayland zuerst
fn auto(wayland: bool) -> Sys {
    if wayland { Sys::Wayland } else { Sys::X11 }
}

static NOW: OnceLock<Sys> = OnceLock::new();

/// Vor dem Öffnen des Fensters: Wahl lesen und merken, was gilt
pub fn begin() -> Sys {
    if !cfg!(target_os = "linux") {
        return Sys::Auto;
    }
    let set = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    let wayland = set("WAYLAND_DISPLAY") || set("WAYLAND_SOCKET");
    let used = plan(load(&Settings::load()), wayland, set("DISPLAY"), crate::gpu::second_try());
    let _ = NOW.set(if used == Sys::Auto { auto(wayland) } else { used });
    used
}

/// Was gerade gilt (für die Anzeige)
pub fn now() -> Sys {
    NOW.get().copied().unwrap_or(Sys::Wayland)
}

/// Angabe für eframe; None = winit entscheidet
#[cfg(target_os = "linux")]
pub fn hook(used: Sys) -> Option<eframe::EventLoopBuilderHook> {
    use winit::platform::{wayland::EventLoopBuilderExtWayland, x11::EventLoopBuilderExtX11};
    match used {
        Sys::Auto => None,
        Sys::Wayland => Some(Box::new(|b| {
            b.with_wayland();
        })),
        Sys::X11 => Some(Box::new(|b| {
            b.with_x11();
        })),
    }
}
#[cfg(not(target_os = "linux"))]
pub fn hook(_: Sys) -> Option<eframe::EventLoopBuilderHook> {
    None
}

/// Mit dieser Wahl ging kein Fenster auf: beim nächsten Start wieder automatisch
pub fn failed(used: Sys) {
    if used != Sys::Auto {
        let mut own = Store::load();
        own.set(KEY, Sys::Auto.id().into());
        let _ = own.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The choice only counts if this computer has it: a stored "X11" must never keep the program from starting
    #[test]
    fn only_what_is_there() {
        for (wayland, x11) in [(true, true), (true, false), (false, true), (false, false)] {
            assert_eq!(plan(Sys::Auto, wayland, x11, false), Sys::Auto);
            assert_eq!(plan(Sys::X11, wayland, x11, false), if x11 { Sys::X11 } else { Sys::Auto });
            assert_eq!(plan(Sys::Wayland, wayland, x11, false), if wayland { Sys::Wayland } else { Sys::Auto });
            for s in ALL {
                assert_eq!(plan(s, wayland, x11, true), Sys::Auto, "the second try after an error is always automatic");
            }
        }
        assert_eq!((auto(true), auto(false)), (Sys::Wayland, Sys::X11));
    }

    #[test]
    fn choice_is_read_from_the_settings() {
        for (text, want) in [(Some("auto"), Sys::Auto), (Some("wayland"), Sys::Wayland), (Some("x11"), Sys::X11), (Some("mir"), Sys::Auto), (None, Sys::Auto)] {
            let st = Settings::from_map(text.map(|t| (KEY.to_string(), t.to_string())).into_iter().collect());
            assert_eq!(load(&st), want, "{text:?}");
        }
    }

    #[test]
    fn names_are_unique() {
        for s in ALL {
            assert_eq!(ALL.iter().filter(|x| x.id() == s.id() || x.name() == s.name()).count(), 1);
        }
    }
}
