//! DRÜCKEN OHNE ZEITGRENZE. egui zählt nur kurze, ruhige Drücke als Klick: wer länger als 0,8 s drückt oder dabei die Maus
//! einige Punkte bewegt, klickt nicht, und „gedrückt“ endet dann auch. An der Maschine ist das falsch:
//!  - `now`  = Stopp: wirkt schon beim Drücken. Nur für Knöpfe, die anhalten. Auf einem Touch-Bildschirm auch mit einem
//!    zweiten Finger, während der erste noch irgendwo liegt (egui führt nur den ersten als Maus).
//!  - `held` = Fahren oder Feuern, solange gedrückt: endet beim Loslassen, beim Verlassen des Knopfs und wenn der Knopf
//!    nicht mehr gezeichnet wird oder grau ist. Danach zählt erst ein neues Drücken – auch wenn die Maus zurückkommt.
//!  - `tap`  = ein Schritt: beim Loslassen auf dem Knopf, egal wie lange gedrückt war. Wer vorher herunterzieht, bricht ab.
//! Die Einstellung von egui (max_click_duration) bleibt: an ihr hängen Ziehen auf dem Bett und langer Druck mit dem Finger.
use eframe::egui::{Event, Id, Pos2, Response, TouchPhase};

/// Knopf, auf dem gerade gedrückt wird, und das Bild, in dem er zuletzt gezeichnet wurde
#[derive(Clone, Copy)]
struct Press(Id, u64);

fn slot() -> Id {
    Id::unique("press-track")
}

/// Maus (oder Finger) auf diesem Knopf, und er ist bedienbar (graue Knöpfe haben keinen Klick)
fn on(r: &Response) -> bool {
    r.enabled() && r.sense.senses_click() && r.contains_pointer()
}

/// Jetzt auslösen? Einmal je Druck: beim Drücken der Maus (oder des Fingers), sonst beim Klick ohne Maus (Tastatur,
/// Bedienungshilfen). Das Loslassen danach zählt nicht noch einmal: ein zweiter Stopp im Bremsen wäre ein Reset und die
/// Lage ginge verloren.
pub fn now(r: &Response) -> bool {
    let (down, up) = r.ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_released()));
    if down && on(r) {
        return true;
    }
    finger(r) || (!down && r.clicked() && !up)
}

/// Setzt in diesem Bild ein Finger auf dem Knopf auf? Der erste Finger kommt im selben Bild auch als Maus: `now` zählt
/// beides nur einmal. Liegt ein Fenster über dem Knopf, gilt der Finger dem Fenster
fn finger(r: &Response) -> bool {
    if !r.enabled() || !r.sense.senses_click() {
        return false;
    }
    let at: Vec<Pos2> = r.ctx.input(|i| i.events.iter().filter_map(|e| match e {
        Event::Touch { phase: TouchPhase::Start, pos, .. } if r.interact_rect.contains(*pos) => Some(*pos),
        _ => None,
    }).collect());
    at.into_iter().any(|p| r.ctx.layer_id_at(p).is_none_or(|l| l == r.layer_id))
}

/// (noch gedrückt, gerade auf dem Knopf losgelassen) – jedes Bild einmal je Knopf aufrufen
fn track(r: &Response) -> (bool, bool) {
    // has_pointer: hat die Maus das Fenster verlassen, meldet egui sie noch ein Bild lang auf dem Knopf
    let (pressed, released, down) = r.ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_released(), i.pointer.primary_down() && i.pointer.has_pointer()));
    let pass = r.ctx.cumulative_pass_nr();
    let mine = r.ctx.data(|d| d.get_temp::<Press>(slot())).filter(|p| p.0 == r.id);
    let on = on(r);
    // gedrückt auf diesem Knopf begonnen, seitdem jedes Bild gezeichnet und nie verlassen
    let go = on && (pressed || mine.is_some_and(|p| p.1 + 1 >= pass));
    if go && down {
        r.ctx.data_mut(|d| d.insert_temp(slot(), Press(r.id, pass)));
    } else if mine.is_some() {
        r.ctx.data_mut(|d| d.remove::<Press>(slot()));
    }
    (go && down, go && released)
}

/// Wird dieser Knopf gehalten?
pub fn held(r: &Response) -> bool {
    track(r).0
}

/// Ein Druck fertig? Auch nach langem Drücken, genau einmal; Tastatur und Bedienungshilfen wie beim Klick
pub fn tap(r: &Response) -> bool {
    let up = r.ctx.input(|i| i.pointer.primary_released());
    let done = track(r).1;
    // langer Druck mit dem Finger: egui klickt schon nach 0,8 s – hier zählt nur das Loslassen
    done || (r.clicked() && !up && !r.long_touched())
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

    /// Ein Knopf 100 × 40 über 24 Bilder (je 0,1 s) mit diesen Ereignissen je Bild: Bilder mit „gehalten“ und mit „Schritt“.
    /// `state` = (gezeichnet, bedienbar) je Bild
    fn play(events: &dyn Fn(usize) -> Vec<Event>, state: &dyn Fn(usize) -> (bool, bool)) -> (Vec<usize>, Vec<usize>) {
        let mut out = (vec![], vec![]);
        for tapping in [false, true] {
            let ctx = egui::Context::default();
            for k in 0..24 {
                let inp = RawInput { time: Some(k as f64 * 0.1), screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 200.0))), events: events(k), ..Default::default() };
                let _ = ctx.run_ui(inp, |ui| {
                    let (drawn, enabled) = state(k);
                    if !drawn {
                        return;
                    }
                    let sense = if enabled { Sense::click() } else { Sense::hover() };
                    let r = ui.interact(Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 40.0)), egui::Id::unique("key"), sense);
                    if tapping && tap(&r) {
                        out.1.push(k);
                    }
                    if !tapping && held(&r) {
                        out.0.push(k);
                    }
                });
            }
        }
        out
    }
    fn btn(pos: egui::Pos2, button: PointerButton, pressed: bool) -> Event {
        Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE }
    }
    const IN: egui::Pos2 = pos2(20.0, 20.0);
    const OUT: egui::Pos2 = pos2(150.0, 150.0);
    const LEFT: PointerButton = PointerButton::Primary;

    /// Maus auf den Knopf (Bild 2), drücken (4), loslassen (`up`), dazwischen `mid`
    fn mouse(button: PointerButton, up: usize, mid: &[(usize, egui::Pos2)], k: usize) -> Vec<Event> {
        let mut e = vec![];
        if k == 2 {
            e.push(Event::PointerMoved(IN));
        }
        if k == 4 {
            e.push(btn(IN, button, true));
        }
        e.extend(mid.iter().filter(|m| m.0 == k).map(|m| Event::PointerMoved(m.1)));
        if k == up {
            let at = mid.iter().rev().find(|m| m.0 <= k).map_or(IN, |m| m.1);
            e.push(btn(at, button, false));
        }
        e
    }
    fn frames(a: usize, b: usize) -> Vec<usize> {
        (a..b).collect()
    }
    const ON: fn(usize) -> (bool, bool) = |_| (true, true);

    #[test]
    fn hold_lasts_until_release_and_tap_counts_long_presses() {
        // 1,6 s gehalten, dabei im Knopf verrutscht: läuft bis zum Loslassen, ein Schritt
        assert_eq!(play(&|k| mouse(LEFT, 20, &[(8, pos2(60.0, 30.0))], k), &ON), (frames(4, 20), vec![20]));
        // kurzer Klick
        assert_eq!(play(&|k| mouse(LEFT, 5, &[], k), &ON), (vec![4], vec![5]));
        // Drücken und Loslassen im selben Bild: kein Fahren, aber ein Schritt
        assert_eq!(play(&|k| mouse(LEFT, 4, &[], k), &ON), (vec![], vec![4]));
        // rechte Maustaste: nichts
        assert_eq!(play(&|k| mouse(PointerButton::Secondary, 20, &[], k), &ON), (vec![], vec![]));
    }

    #[test]
    fn hold_ends_for_good_when_the_button_is_left_hidden_or_grey() {
        // verlassen und zurück: hält an und geht nicht von selbst weiter, auch kein Schritt
        assert_eq!(play(&|k| mouse(LEFT, 20, &[(8, OUT), (12, IN)], k), &ON), (frames(4, 8), vec![]));
        // Maus verlässt das Fenster
        let gone = |k| if k == 8 { vec![Event::PointerGone] } else { mouse(LEFT, 20, &[(12, IN)], k) };
        assert_eq!(play(&gone, &ON), (frames(4, 8), vec![]));
        // anderer Reiter für einige Bilder
        assert_eq!(play(&|k| mouse(LEFT, 20, &[], k), &|k| (!(8..12).contains(&k), true)), (frames(4, 8), vec![]));
        // Knopf wird grau
        assert_eq!(play(&|k| mouse(LEFT, 20, &[], k), &|k| (true, k < 8)), (frames(4, 8), vec![]));
        assert_eq!(play(&|k| mouse(LEFT, 20, &[], k), &|_| (true, false)), (vec![], vec![]));
        // daneben gedrückt und hineingezogen
        let pulled = |k| match k {
            2 => vec![Event::PointerMoved(OUT)],
            4 => vec![btn(OUT, LEFT, true)],
            6 => vec![Event::PointerMoved(IN)],
            20 => vec![btn(IN, LEFT, false)],
            _ => vec![],
        };
        assert_eq!(play(&pulled, &ON), (vec![], vec![]));
    }

    #[test]
    fn long_press_with_a_finger_holds_and_steps_once() {
        let touch = |k: usize| {
            let t = |phase| Event::Touch { device_id: egui::TouchDeviceId(1), id: egui::TouchId(1), phase, pos: IN, force: None };
            match k {
                4 => vec![t(egui::TouchPhase::Start), Event::PointerMoved(IN), btn(IN, LEFT, true)],
                20 => vec![t(egui::TouchPhase::End), btn(IN, LEFT, false), Event::PointerGone],
                _ => vec![],
            }
        };
        let (h, t) = play(&touch, &ON);
        assert_eq!(h, frames(4, 20));
        assert_eq!(t, vec![20]);
    }

    #[test]
    fn grey_stop_button_does_nothing() {
        let ctx = egui::Context::default();
        for k in 0..8 {
            let inp = RawInput { time: Some(k as f64 * 0.1), screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 200.0))), events: mouse(LEFT, 6, &[], k), ..Default::default() };
            let _ = ctx.run_ui(inp, |ui| {
                assert!(!now(&ui.interact(Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 40.0)), egui::Id::unique("grey"), Sense::hover())));
            });
        }
    }
}
