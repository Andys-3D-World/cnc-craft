//! GRÖSSE DER BEDIENUNG: Schrift, Knöpfe und Fenster wachsen mit dem Bildschirm, damit sie auf einem kleinen Laptop ganz
//! hineinpassen und auf einem großen Bildschirm nicht winzig sind. „Automatisch“ richtet sich nach der Größe des
//! Programmfensters; unter Einrichten → Programm und mit Strg/Cmd und + − 0 lässt sich eine feste Größe wählen.
//! Was gewählt ist, wird nie so groß, dass etwas über den Rand rutscht: `SMALLEST` passt immer hinein (Stopp bleibt da).
use crate::App;
use eframe::egui::{self, vec2, Vec2};

pub const KEY: &str = "cnc_craft_ui_size";
/// Auswahl in Prozent; 0 = automatisch
pub const STEPS: [u32; 9] = [80, 90, 100, 110, 125, 150, 175, 200, 250];
/// Diese Fläche braucht die Oberfläche mindestens
pub const SMALLEST: Vec2 = vec2(980.0, 600.0);
/// Fenstergröße, bei der 100 % richtig ist
const NORMAL: Vec2 = vec2(1360.0, 820.0);

/// gespeicherter Text → Prozent (0 = automatisch)
pub fn parse(s: Option<&str>) -> u32 {
    s.and_then(|s| s.trim().parse().ok()).filter(|v| STEPS.contains(v)).unwrap_or(0)
}

/// Vergrößerung für ein Fenster dieser Größe (Punkte bei 100 %)
pub fn zoom(percent: u32, window: Vec2) -> f32 {
    if !(window.x > 1.0 && window.y > 1.0) {
        return 1.0;
    }
    let most = (window / SMALLEST).min_elem().max(0.5);
    let want = if percent > 0 {
        percent as f32 / 100.0
    } else {
        // größere Fenster sollen auch mehr zeigen, nicht nur größer sein
        (window / NORMAL).min_elem().clamp(1.0, 4.0).powf(0.7)
    };
    // in Stufen: beim Ziehen am Fensterrand springt nicht jedes Bild
    let step = |v: f32| (v * 20.0 + 0.001).floor() / 20.0;
    if want > most { step(most).max(0.5) } else if percent > 0 { want } else { step(want) }
}

/// nächste Stufe nach oben oder unten, ausgehend von der gezeigten Größe
pub fn next(now: f32, up: bool) -> u32 {
    let p = now * 100.0;
    if up { STEPS.into_iter().find(|s| *s as f32 > p + 1.0) } else { STEPS.into_iter().rev().find(|s| (*s as f32) < p - 1.0) }.unwrap_or(if up { STEPS[STEPS.len() - 1] } else { STEPS[0] })
}

impl App {
    /// jedes Bild vor dem Zeichnen; das Touch-Bedienfeld vergrößert von hier aus weiter (touchwin.rs)
    pub(crate) fn ui_zoom(&mut self, ctx: &egui::Context) {
        let now = ctx.zoom_factor();
        // Strg/Cmd und + − 0 (egui würde sonst selbst vergrößern, ohne sich etwas zu merken)
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        use egui::gui_zoom::kb_shortcuts as kb;
        let hit = |k: &egui::KeyboardShortcut| ctx.input_mut(|i| i.consume_shortcut(k));
        let new = if hit(&kb::ZOOM_IN) || hit(&kb::ZOOM_IN_SECONDARY) {
            Some(next(now, true))
        } else if hit(&kb::ZOOM_OUT) {
            Some(next(now, false))
        } else if hit(&kb::ZOOM_RESET) {
            Some(0)
        } else {
            None
        };
        if let Some(p) = new.filter(|_| !self.touch.on) {
            self.ui_size_set(p);
        }
        let window = ctx.content_rect().size() * now;
        let want = self.touch_zoom(zoom(self.a2.ui_size, window), window);
        if (want - now).abs() > 0.001 {
            ctx.set_zoom_factor(want);
        }
    }

    pub(crate) fn ui_size_set(&mut self, percent: u32) {
        self.a2.ui_size = percent;
        crate::rpanel::store_keys(self, &[(KEY, if percent == 0 { "auto".into() } else { percent.to_string() })]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything fits into every window, large screens get larger controls, the usual window stays at 100 %
    #[test]
    fn the_size_follows_the_window() {
        assert_eq!(zoom(0, vec2(1440.0, 900.0)), 1.0);
        assert_eq!(zoom(0, vec2(1366.0, 700.0)), 1.0);
        let list = [vec2(1440.0, 900.0), vec2(1920.0, 1040.0), vec2(2560.0, 1400.0), vec2(3840.0, 2100.0)].map(|w| zoom(0, w));
        assert!(list.windows(2).all(|w| w[1] > w[0]), "{list:?}");
        assert!(list[1] >= 1.15 && list[3] <= 2.1, "{list:?}");
        for w in [vec2(800.0, 500.0), vec2(1024.0, 560.0), vec2(1280.0, 680.0), vec2(1920.0, 1040.0), vec2(5120.0, 2800.0)] {
            for p in [0, 80, 100, 150, 250] {
                let z = zoom(p, w);
                let room = w / z;
                assert!(room.x >= SMALLEST.x - 0.5 && room.y >= SMALLEST.y - 0.5, "{w:?} {p}: {z}");
            }
        }
        assert_eq!(zoom(125, vec2(1920.0, 1040.0)), 1.25);
        assert_eq!(zoom(0, Vec2::ZERO), 1.0);
    }

    #[test]
    fn steps_and_stored_values() {
        assert_eq!((next(1.0, true), next(1.0, false), next(1.15, true), next(1.15, false)), (110, 90, 125, 110));
        assert_eq!((next(2.5, true), next(0.7, false)), (250, 80));
        assert_eq!((parse(Some("125")), parse(Some("auto")), parse(Some("7000")), parse(None)), (125, 0, 0, 0));
    }
}
