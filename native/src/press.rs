//! STOPP WIRKT BEIM DRÜCKEN, nicht erst beim Loslassen. egui zählt nur kurze, ruhige Drücke als Klick: wer länger als
//! 0,8 s drückt oder dabei die Maus einige Punkte bewegt, klickt nicht – ein fest gedrückter Stopp täte dann nichts.
//! Nur für Knöpfe, die anhalten; alles, was eine Maschine bewegt, bleibt beim Klick.
use eframe::egui::Response;

/// Jetzt auslösen? Einmal je Druck: beim Drücken der Maus (oder des Fingers), sonst beim Klick ohne Maus (Tastatur,
/// Bedienungshilfen). Das Loslassen danach zählt nicht noch einmal: ein zweiter Stopp im Bremsen wäre ein Reset und die
/// Lage ginge verloren.
pub fn now(r: &Response) -> bool {
    let (down, up) = r.ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_released()));
    if down {
        r.enabled() && r.contains_pointer()
    } else {
        r.clicked() && !up
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, pos2, vec2, Event, Modifiers, PointerButton, RawInput, Rect, Sense};

    /// Drücken bei Bild 4, Loslassen bei `up` (je 0,1 s), dazwischen Maus nach `to`: Bilder mit Stopp und mit Klick
    fn run(at: egui::Pos2, to: egui::Pos2, up: usize) -> (Vec<usize>, Vec<usize>) {
        let ctx = egui::Context::default();
        let (mut stops, mut clicks) = (vec![], vec![]);
        for k in 0..20 {
            let ev = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            let mut events = vec![];
            if k == 2 {
                events.push(Event::PointerMoved(at));
            }
            if k == 4 {
                events.push(ev(at, true));
            }
            if k == up {
                events.extend([Event::PointerMoved(to), ev(to, false)]);
            }
            let inp = RawInput { time: Some(k as f64 * 0.1), screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 200.0))), events, ..Default::default() };
            let _ = ctx.run_ui(inp, |ui| {
                let r = ui.interact(Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 40.0)), egui::Id::unique("stop"), Sense::click());
                if now(&r) {
                    stops.push(k);
                }
                if r.clicked() {
                    clicks.push(k);
                }
            });
        }
        (stops, clicks)
    }

    #[test]
    fn stop_works_on_press_and_only_once() {
        let b = pos2(20.0, 20.0);
        // kurzer Druck: einmal, schon beim Drücken
        assert_eq!(run(b, b, 5), (vec![4], vec![5]));
        // Drücken und Loslassen im selben Bild
        assert_eq!(run(b, b, 4).0, vec![4]);
        // 1,2 s gedrückt: egui meldet keinen Klick, Stopp wirkt trotzdem
        assert_eq!(run(b, b, 16), (vec![4], vec![]));
        // beim Drücken verrutscht
        assert_eq!(run(b, pos2(60.0, 35.0), 6), (vec![4], vec![]));
        // daneben gedrückt: nichts
        assert_eq!(run(pos2(150.0, 150.0), b, 6).0, Vec::<usize>::new());
    }
}
