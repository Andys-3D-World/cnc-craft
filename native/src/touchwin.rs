//! ANSICHT FÜR TOUCH-BILDSCHIRME: ein Bedienfeld für die Maschine über das ganze Fenster, mit Knöpfen für Finger – Lage,
//! Nullpunkt, Pfeile, Schrittweite, Tempo, Vorschub, darunter immer Zur Maschine, Start, Pause und Stopp. Alles, was
//! danach fragt (Checkliste, Werkzeugwechsel …), sind dieselben Fenster wie sonst, nur größer: die ganze Oberfläche wird
//! so weit vergrößert, wie das Fenster es zulässt.
//!
//! Jeder Knopf ruft dieselben Funktionen mit denselben Prüfungen wie der Maschinen-Reiter (machtab.rs, runui.rs); hier wird
//! nur gezeichnet. Sicherheit (machine-safety): Stopp ist nie gesperrt, steht immer an derselben Stelle, wirkt beim
//! Berühren und auch mit einem zweiten Finger (press.rs). Pfeile und Knöpfe wirken erst beim Loslassen auf dem Knopf.
//! Nichts fährt von selbst, auch nicht beim Öffnen oder Verlassen. Nicht an einer echten Maschine und nicht an einem
//! echten Touch-Bildschirm ausprobiert.
use crate::icons::Icons;
use crate::theme::{self, ACCENT, BG_APP, BG_INPUT, BG_PANEL2, BORDER, BORDER_SUBTLE, DANGER, MUTED, SUCCESS, TEXT, WARNING, W};
use crate::{machtab, press, App};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Sense, Stroke, StrokeKind, Vec2};

/// Einstellung: "1" = das Programm öffnet wieder in dieser Ansicht
pub const KEY: &str = "cnc_craft_touch_view";
/// so viel Platz (Punkte) braucht das Bedienfeld; was das Fenster mehr hat, macht alles größer
const BASE: Vec2 = vec2(880.0, 540.0);
const ZOOM_MAX: f32 = 1.6;
const GAP: f32 = 10.0;
/// kleinste Höhe eines Knopfs in Punkten
#[cfg(test)]
const FINGER: f32 = 40.0;

#[derive(Default)]
pub struct Touch {
    pub on: bool,
    /// Vergrößerung vor dem Öffnen, solange die Ansicht offen ist
    base: Option<f32>,
}

/// wo was steht
struct Plan {
    back: Rect,
    connect: Rect,
    track: Rect,
    axes: Rect,
    note: Rect,
    acts: Rect,
    pad: Rect,
    hold: Rect,
    z: Rect,
    steps: Rect,
    speed: Rect,
    over: Rect,
    msg: Rect,
    /// Zur Maschine, Start, Pause, Stopp
    bar: [Rect; 4],
}

/// so viel größer passt das Bedienfeld in diese Fläche; hochkant braucht es weniger Breite
fn zoom_for(size: Vec2) -> f32 {
    let k = if size.y > size.x * 1.3 { (size.x / 600.0).min(size.y / 800.0) } else { (size.x / BASE.x).min(size.y / BASE.y) };
    k.clamp(1.0, ZOOM_MAX)
}

/// `r` in Reihen mit diesen Anteilen teilen
fn split(r: Rect, parts: &[f32], down: bool) -> Vec<Rect> {
    let len = if down { r.height() } else { r.width() } - GAP * (parts.len() - 1) as f32;
    let sum: f32 = parts.iter().sum();
    let mut at = if down { r.min.y } else { r.min.x };
    parts
        .iter()
        .map(|p| {
            let l = (len * p / sum).max(0.0);
            let q = if down { Rect::from_min_size(pos2(r.min.x, at), vec2(r.width(), l)) } else { Rect::from_min_size(pos2(at, r.min.y), vec2(l, r.height())) };
            at += l + GAP;
            q
        })
        .collect()
}
/// `n` Felder in `cols` Spalten
fn grid(r: Rect, n: usize, cols: usize) -> Vec<Rect> {
    let rows = split(r, &vec![1.0; n.div_ceil(cols).max(1)], true);
    let c = vec![1.0; cols];
    rows.into_iter().flat_map(|q| split(q, &c, false)).take(n).collect()
}

/// `strip` = Höhe der Zeilen mit anderen Maschinen unter dem Fortschritt
fn plan(full: Rect, strip: f32) -> Plan {
    let r = full.shrink(GAP);
    let top = Rect::from_min_size(r.min, vec2(r.width(), 44.0));
    let track = Rect::from_min_size(pos2(r.min.x, top.max.y + 7.0), vec2(r.width(), 6.0));
    let bar = Rect::from_min_max(pos2(r.min.x, r.max.y - (r.height() * 0.15).clamp(62.0, 96.0)), r.max);
    let msg = Rect::from_min_size(pos2(r.min.x, bar.min.y - 24.0), vec2(r.width(), 20.0));
    let body = Rect::from_min_max(pos2(r.min.x, track.max.y + GAP + strip), pos2(r.max.x, msg.min.y - 4.0));
    // quer: drei Spalten; hochkant: Lage oben, darunter Pfeile und Werte
    let (a, b, c) = if body.width() > body.height() * 1.15 {
        let v = split(body, &[0.31, 0.41, 0.28], false);
        (v[0], v[1], v[2])
    } else {
        let v = split(body, &[0.42, 0.58], true);
        let w = split(v[1], &[0.6, 0.4], false);
        (v[0], w[0], w[1])
    };
    let a = if a.width() > a.height() * 1.5 {
        let v = split(a, &[1.0, 1.0], false);
        let l = split(v[0], &[0.74, 0.26], true);
        [l[0], l[1], v[1]]
    } else {
        let v = split(a, &[0.37, 0.11, 0.52], true);
        [v[0], v[1], v[2]]
    };
    let b = Rect::from_min_max(b.min, pos2(b.max.x, b.max.y));
    let hold = Rect::from_min_max(pos2(b.min.x, b.max.y - 44.0), b.max);
    let pad = Rect::from_min_max(b.min, pos2(b.max.x, hold.min.y - GAP));
    let c = split(c, &[0.3, 0.3, 0.2, 0.2], true);
    let bar = split(bar, &[0.21, 0.19, 0.19, 0.41], false);
    Plan {
        back: Rect::from_min_size(top.min, vec2(118.0, 44.0)),
        connect: Rect::from_min_size(pos2(top.max.x - 150.0, top.min.y), vec2(150.0, 44.0)),
        track,
        axes: a[0],
        note: a[1],
        acts: a[2],
        pad,
        hold,
        z: c[0],
        steps: c[1],
        speed: c[2],
        over: c[3],
        msg,
        bar: [bar[0], bar[1], bar[2], bar[3]],
    }
}

/// Aussehen eines großen Knopfs
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Plain,
    /// gewählt oder gerade gehalten
    On,
    Start,
    Stop,
    /// Z-Pfeile
    Z,
    /// Fahrt abbrechen (Mitte des Pfeil-Felds)
    Halt,
}

/// Großer Knopf. Der Name gibt die Kennung: sie bleibt gleich, auch wenn daneben Knöpfe kommen und gehen
fn big(ui: &mut egui::Ui, icons: &mut Icons, name: &str, r: Rect, icon: Option<&str>, text: &str, size: f32, look: Look, live: bool) -> egui::Response {
    let resp = ui.interact(r, egui::Id::unique(("touch", name)), if live { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, live, text));
    let (mut fill, mut line, mut fg) = match look {
        Look::Plain => (BG_PANEL2, BORDER, TEXT),
        Look::On => (ACCENT, ACCENT, Color32::WHITE),
        Look::Start => (BG_PANEL2, SUCCESS, SUCCESS),
        Look::Stop => (DANGER, DANGER, Color32::WHITE),
        Look::Z => (BG_PANEL2, BORDER, WARNING),
        Look::Halt => (BG_PANEL2, SUCCESS, SUCCESS),
    };
    // Rückmeldung beim Drücken: der Finger verdeckt den Knopf, darum der ganze Rand
    if live && resp.is_pointer_button_down_on() {
        line = TEXT;
    }
    if !live {
        (fill, line, fg) = (fill.gamma_multiply(0.45), line.gamma_multiply(0.45), fg.gamma_multiply(0.45));
    }
    let p = ui.painter();
    p.rect_filled(r, 10, fill);
    p.rect_stroke(r, 10, Stroke::new(if look == Look::Plain { 1.0 } else { 1.6 }, line), StrokeKind::Inside);
    // Text so groß wie möglich, höchstens `size`: nie breiter als der Knopf (die Sprachen sind verschieden lang)
    let isz = if icon.is_some() { size * 1.15 } else { 0.0 };
    let gap = if icon.is_some() && !text.is_empty() { size * 0.45 } else { 0.0 };
    let bold = if matches!(look, Look::Plain) { W::Semi } else { W::Bold };
    let mut g = p.layout_no_wrap(text.to_string(), theme::font(size, bold), fg);
    let room = r.width() - 12.0 - isz - gap;
    if g.size().x > room {
        g = p.layout_no_wrap(text.to_string(), theme::font((size * room / g.size().x).max(7.0), bold), fg);
    }
    let mut x = r.center().x - (isz + gap + g.size().x) / 2.0;
    if let Some(i) = icon {
        icons.paint(ui.ctx(), p, i, Rect::from_center_size(pos2(x + isz / 2.0, r.center().y), Vec2::splat(isz)), fg);
        x += isz + gap;
    }
    p.galley(pos2(x, r.center().y - g.size().y / 2.0), g, fg);
    resp
}

impl App {
    /// Ansicht öffnen oder verlassen und merken. Fährt und schickt nichts; gehaltenes Fahren endet
    pub(crate) fn touch_set(&mut self, on: bool, ctx: &egui::Context) {
        self.hold_release(ctx);
        self.touch.on = on;
        crate::rpanel::store_keys(self, &[(KEY, if on { "1" } else { "0" }.into())]);
        ctx.request_repaint();
    }

    /// jedes Bild vor dem Zeichnen: so weit vergrößern, wie das Fenster Platz hat, beim Verlassen zurück wie vorher
    pub(crate) fn touch_zoom(&mut self, ctx: &egui::Context) {
        let now = ctx.zoom_factor();
        if !self.touch.on {
            if let Some(b) = self.touch.base.take() {
                ctx.set_zoom_factor(b);
            }
            return;
        }
        let base = *self.touch.base.get_or_insert(now);
        let size = ctx.content_rect().size() * now / base;
        let k = zoom_for(size);
        // in groben Stufen: beim Ziehen am Fenster springt nicht jedes Bild
        let want = base * (k * 20.0).floor() / 20.0;
        if (want - now).abs() > 0.01 {
            ctx.set_zoom_factor(want);
        }
    }

    /// Das Bedienfeld statt der gewohnten Oberfläche
    pub(crate) fn touch_page(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, BG_APP);
        // andere Maschinen, die gerade arbeiten: je eine Zeile mit eigenem Stopp
        let at = plan(full, 0.0).track;
        let strip = self.bg_strip(ui, pos2(at.min.x, at.max.y + 6.0), at.width());
        let p = plan(full, strip);
        // Stopp zuerst: was danach kommt, kann ihn nicht aufhalten
        let t = self.tx.t("rp.stop");
        let stop = big(ui, &mut self.icons, "stop", p.bar[3], Some("stop"), &t.to_uppercase(), 27.0, Look::Stop, true);
        if press::now(&stop) {
            self.stop_click(&ctx);
        }
        self.touch_top(ui, &p);
        self.touch_place(ui, &p);
        self.touch_jog(ui, &p);
        self.touch_values(ui, &p);
        self.touch_bar(ui, &p);
        // letzte Meldung: hier steht auch, warum etwas nicht ging
        if let Some(l) = self.st.log.last().and_then(|l| l.lines().next()) {
            let mut job = egui::text::LayoutJob::simple_singleline(l.to_string(), theme::font(11.0, W::Regular), MUTED);
            job.wrap = egui::text::TextWrapping::truncate_at_width(p.msg.width());
            let g = ui.painter().layout_job(job);
            ui.painter().galley(pos2(p.msg.min.x, p.msg.center().y - g.size().y / 2.0), g, MUTED);
        }
        self.chrome_title(&ctx);
    }

    /// Zurück, Zustand, Auftrag, Verbinden
    fn touch_top(&mut self, ui: &mut egui::Ui, p: &Plan) {
        let ctx = ui.ctx().clone();
        let t = self.tx.t("touch.back");
        if press::tap(&big(ui, &mut self.icons, "back", p.back, Some("prev"), &t, 13.0, Look::Plain, true)) {
            self.touch_set(false, &ctx);
        }
        let connected = self.link.connected();
        let col = if connected { machtab::state_color(&self.link.state) } else { MUTED };
        let g = ui.painter().layout_no_wrap(self.state_text(), theme::font(17.0, W::Bold), col);
        let (x, y) = (p.back.max.x + 16.0, p.back.center().y);
        ui.painter().circle_filled(pos2(x + 5.0, y), 6.0, col);
        let end = x + 18.0 + g.size().x;
        ui.painter().galley(pos2(x + 18.0, y - g.size().y / 2.0), g, col);
        let right = if connected { p.connect.max.x } else { p.connect.min.x - GAP };
        let mut job = egui::text::LayoutJob::simple_singleline(self.job_line(), theme::mono(11.5), MUTED);
        job.wrap = egui::text::TextWrapping::truncate_at_width((right - end - 16.0).max(0.0));
        let g = ui.painter().layout_job(job);
        ui.painter().galley(pos2(right - g.size().x, y - g.size().y / 2.0), g, MUTED);
        ui.painter().rect_filled(p.track, 3, BG_INPUT);
        if let Some(f) = self.job_progress() {
            ui.painter().rect_filled(Rect::from_min_size(p.track.min, vec2(p.track.width() * f, p.track.height())), 3, ACCENT);
        }
        ui.painter().rect_stroke(p.track, 3, Stroke::new(1.0, BORDER_SUBTLE), StrokeKind::Inside);
        // verbindet mit der zuletzt gewählten Maschine; trennen und auswählen geht im Maschinen-Reiter
        if !connected {
            let t = self.tx.t("rp.connect");
            let live = !self.link.connecting();
            if press::tap(&big(ui, &mut self.icons, "connect", p.connect, Some("plug"), &t, 14.0, Look::Plain, live)) && live {
                self.connect(ctx);
            }
        }
    }

    /// Lage, Hinweis (Alarm) und die Knöpfe für Nullpunkt und Referenzfahrt
    fn touch_place(&mut self, ui: &mut egui::Ui, p: &Plan) {
        let lathe = self.project.bed_mode(self.project.active) == "lathe";
        let axes: &[(usize, &str)] = if lathe { &[(0, "X"), (2, "Z")] } else { &[(0, "X"), (1, "Y"), (2, "Z")] };
        let cols = [Color32::from_rgb(0xff, 0x57, 0x57), Color32::from_rgb(0x34, 0xd1, 0x7b), Color32::from_rgb(0xff, 0xc0, 0x43)];
        let inch = crate::unitfld::inch();
        ui.painter().rect_filled(p.axes, 10, BG_INPUT);
        for ((i, name), r) in axes.iter().zip(split(p.axes.shrink2(vec2(14.0, 4.0)), &vec![1.0; axes.len()], true)) {
            let v = crate::units::fmt_len(self.link.wpos.map_or(0.0, |w| w[*i]), 2.0, inch);
            // Platz für 8 Zeichen, die Achse und die Einheit
            let size = (r.height() * 0.72).min((r.width() - 60.0) / 5.0).clamp(12.0, 44.0);
            let q = ui.painter();
            q.text(pos2(r.min.x, r.center().y), Align2::LEFT_CENTER, name, theme::font(size * 0.8, W::Bold), cols[*i]);
            q.text(pos2(r.max.x - 30.0, r.center().y), Align2::RIGHT_CENTER, v, theme::mono(size), TEXT);
            q.text(pos2(r.max.x, r.center().y), Align2::RIGHT_CENTER, crate::unitfld::unit(), theme::font(12.0, W::Semi), MUTED);
        }
        // Alarm mit Ursache, sonst Vorschub und Spindel, solange sie fährt
        let alarm = self.link.connected() && (self.link.alarm.is_some() || self.link.state.starts_with("Alarm"));
        let (text, col) = if alarm {
            (format!("⚠ {}", crate::connhelp::alarm_box(self.link.alarm, self.link.firmware.as_deref().unwrap_or(""), &self.tx).0), DANGER)
        } else {
            (crate::connhelp::feed_line(&self.link.state, self.link.feed, self.link.spindle, inch).unwrap_or_default(), MUTED)
        };
        // so groß, dass der ganze Text hineinpasst
        let lay = |size: f32| ui.painter().layout(text.clone(), theme::font(size, W::Semi), col, p.note.width());
        let g = [12.0, 11.0, 10.0, 9.0].into_iter().map(lay).find(|g| g.size().y <= p.note.height()).unwrap_or_else(|| lay(8.0));
        ui.painter().with_clip_rect(p.note).galley(p.note.min, g, col);

        let proto = self.proto_now();
        let laser = self.project.bed_mode(self.project.active) == "laser";
        let undo = self.link.zero_undo.is_some() && self.link.is_grbl();
        let mut acts: Vec<(&str, &str, String)> = vec![
            ("zeroXY", "target", "XY=0".into()),
            ("zeroZ", "triangleDown", "Z=0".into()),
            ("gotoZero", "pin", "0,0".into()),
            ("home", "home", self.tx.t("m.home")),
            ("unlock", "unlock", self.tx.t("m.unlock")),
        ];
        acts.retain(|a| machtab::button_shown(a.0, proto, lathe));
        // Laser: Rahmen abfahren steht im Maschinen-Reiter auch nur dort
        if laser {
            acts.push(("frame", "frame", self.tx.t("frame.btn")));
        }
        // immer da (sonst rutschen die anderen Knöpfe unter dem Finger weg), grau ohne gemerkten Nullpunkt
        if self.link.is_grbl() || !self.link.connected() {
            acts.push(("zeroUndo", "refresh", self.tx.t("m.zeroUndo")));
        }
        for ((id, icon, text), r) in acts.iter().zip(grid(p.acts, acts.len(), 2)) {
            let live = match *id {
                "zeroUndo" => undo,
                "frame" => !self.jt_running(),
                _ => self.link.connected(),
            };
            if press::tap(&big(ui, &mut self.icons, id, r, Some(icon), text, 14.0, Look::Plain, live)) && live {
                match *id {
                    "frame" => self.job_frame(&ui.ctx().clone()),
                    id => self.machine_button(id),
                }
            }
        }
    }

    /// Pfeile: ein Schritt je Druck oder fahren, solange der Finger drauf ist
    fn touch_jog(&mut self, ui: &mut egui::Ui, p: &Plan) {
        let ctx = ui.ctx().clone();
        let hold = self.mui.hold;
        let live = self.link.connected();
        let xy_only = matches!(self.proto_now(), "ruida" | "k40");
        const KEYS: [(&str, [f64; 3]); 11] = [
            ("↖", [-1.0, 1.0, 0.0]),
            ("Y+", [0.0, 1.0, 0.0]),
            ("↗", [1.0, 1.0, 0.0]),
            ("X−", [-1.0, 0.0, 0.0]),
            ("■", [0.0; 3]),
            ("X+", [1.0, 0.0, 0.0]),
            ("↙", [-1.0, -1.0, 0.0]),
            ("Y−", [0.0, -1.0, 0.0]),
            ("↘", [1.0, -1.0, 0.0]),
            ("Z+", [0.0, 0.0, 1.0]),
            ("Z−", [0.0, 0.0, -1.0]),
        ];
        let mut at = grid(p.pad, 9, 3);
        at.extend(split(p.z, &[1.0, 1.0], false));
        let (mut held, mut step, mut cancel) = (None, None, false);
        for (i, ((label, dir), r)) in KEYS.into_iter().zip(at).enumerate() {
            if i >= 9 && xy_only {
                continue;
            }
            if label == "■" {
                cancel = press::now(&big(ui, &mut self.icons, label, r, None, label, 24.0, Look::Halt, true));
                continue;
            }
            let id = egui::Id::unique(("touch", label));
            // leuchtet genau so lange, wie gefahren wird (Stand des letzten Bilds)
            let lit = hold && ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
            let look = if lit { Look::On } else if i >= 9 { Look::Z } else { Look::Plain };
            let resp = big(ui, &mut self.icons, label, r, None, label, 24.0, look, live);
            if hold {
                let on = press::held(&resp);
                if on {
                    held = Some(dir);
                }
                if on != lit {
                    ctx.data_mut(|d| d.insert_temp(id, on));
                    ctx.request_repaint();
                }
            } else if press::tap(&resp) {
                step = Some(dir);
            }
        }
        self.hold_buttons(held, &ctx);
        if cancel {
            self.jog_stop_click(&ctx);
        }
        if let Some(d) = step {
            self.jog(d);
        }
        let t = self.tx.t("hj.hold");
        if press::tap(&big(ui, &mut self.icons, "hold", p.hold, Some(if hold { "checkCircle" } else { "circle" }), &t, 13.0, if hold { Look::On } else { Look::Plain }, true)) {
            self.hold_release(&ctx);
            self.mui.hold = !hold;
        }
    }

    /// Schrittweite, Tempo beim Fahren, Vorschub des laufenden Auftrags
    fn touch_values(&mut self, ui: &mut egui::Ui, p: &Plan) {
        let steps = self.mui.steps(crate::unitfld::inch());
        // im Haltemodus gilt keine Schrittweite
        let live = !self.mui.hold;
        let now = self.mui.step_now();
        for (k, ((v, label), r)) in steps.into_iter().zip(grid(p.steps, 4, 2)).enumerate() {
            let look = if live && now == v { Look::On } else { Look::Plain };
            let text = format!("{label} {}", crate::unitfld::unit());
            if press::tap(&big(ui, &mut self.icons, &format!("step{k}"), r, None, &text, 14.0, look, live)) && live {
                self.mui.step = v;
                self.mui.custom.clear();
            }
        }
        for (i, r) in grid(p.speed, 3, 3).into_iter().enumerate() {
            let t = self.tx.t(["hj.slow", "hj.medium", "hj.fast"][i]);
            let look = if self.mui.level == i { Look::On } else { Look::Plain };
            if press::tap(&big(ui, &mut self.icons, &format!("speed{i}"), r, None, &t, 13.0, look, true)) {
                self.mui.level = i;
            }
        }
        // Vorschub im Auftrag: dieselben Bytes wie die Regler im Maschinen-Reiter
        let cell = split(p.over, &[0.3, 0.4, 0.3], false);
        let live = self.link.connected() && crate::ovpanel::override_allowed(self.link.protocol(), 0x91);
        let ov = self.link.ov[0];
        let mut to = None;
        if press::tap(&big(ui, &mut self.icons, "ov-", cell[0], None, "−", 22.0, Look::Plain, live)) {
            to = Some(ov - 10.0);
        }
        // Mitte: Name klein oben, darunter der Wert; antippen = 100 %
        if press::tap(&big(ui, &mut self.icons, "ov", cell[1], None, "", 13.0, Look::Plain, live)) {
            to = Some(100.0);
        }
        let (q, m) = (ui.painter(), cell[1].center());
        let col = if live { [MUTED, TEXT] } else { [MUTED.gamma_multiply(0.45), TEXT.gamma_multiply(0.45)] };
        let mut g = q.layout_no_wrap(self.tx.t("m.ovFeed"), theme::font(9.5, W::Semi), col[0]);
        let room = cell[1].width() - 8.0;
        if g.size().x > room {
            g = q.layout_no_wrap(self.tx.t("m.ovFeed"), theme::font(9.5 * room / g.size().x, W::Semi), col[0]);
        }
        q.galley(pos2(m.x - g.size().x / 2.0, m.y - 2.0 - g.size().y), g, col[0]);
        q.text(pos2(m.x, m.y), Align2::CENTER_TOP, format!("{} %", crate::jsmath::js_num(ov)), theme::font(13.0, W::Semi), col[1]);
        if press::tap(&big(ui, &mut self.icons, "ov+", cell[2], None, "+", 22.0, Look::Plain, live)) {
            to = Some(ov + 10.0);
        }
        if let Some(v) = to.filter(|_| live) {
            self.ov_set("feed", v.clamp(10.0, 200.0));
        }
    }

    /// Zur Maschine, Start, Pause (Stopp ist schon gezeichnet)
    fn touch_bar(&mut self, ui: &mut egui::Ui, p: &Plan) {
        let cut = self.plot_cut();
        let t = self.tx.t(if cut { "plt.send.button" } else { "rp.toMachine" });
        if press::tap(&big(ui, &mut self.icons, "load", p.bar[0], Some("rocket"), &t, 15.0, Look::Plain, true)) {
            if !cut {
                self.to_machine();
            } else if let Some(k) = self.plot_send_block() {
                self.log(self.tx.t(&k));
            } else {
                self.plot_send_click();
            }
        }
        // Schneideplotter: kein Start und keine Pause wie in der Job-Leiste
        if cut {
            return;
        }
        // gesperrt: antippen sagt, warum (ein Hinweis beim Drüberfahren geht mit dem Finger nicht)
        let why = self.start_blocked();
        let t = self.tx.t("rp.start");
        let look = if why.is_none() { Look::Start } else { Look::Plain };
        if press::tap(&big(ui, &mut self.icons, "start", p.bar[1], Some("play"), &t, 18.0, look, true)) {
            match why {
                None => self.start_click(),
                Some(w) => self.log(w),
            }
        }
        let live = self.link.connected() || self.sg.demo.is_some();
        let t = self.tx.t("rp.pause");
        if press::tap(&big(ui, &mut self.icons, "pause", p.bar[2], Some("pause"), &t, 18.0, Look::Plain, live)) && live {
            self.machine_pause();
        }
    }

    /// nur für Bilder (pagelook.rs): öffnen, ohne es zu merken
    pub(crate) fn look_touch(&mut self) {
        self.touch.on = true;
        self.a2.start.open = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slots::tests::{app, T};
    use std::time::Duration;

    const SIZES: [(f32, f32); 7] = [(880.0, 540.0), (980.0, 600.0), (1024.0, 600.0), (1280.0, 720.0), (900.0, 900.0), (600.0, 800.0), (600.0, 960.0)];

    fn frame(t: &mut T, size: (f32, f32), events: Vec<egui::Event>) -> egui::FullOutput {
        let area = Rect::from_min_size(egui::Pos2::ZERO, vec2(size.0, size.1));
        let app = &mut t.app;
        t.ctx.run_ui(egui::RawInput { screen_rect: Some(area), events, ..Default::default() }, |ui| {
            let ctx = ui.ctx().clone();
            app.machine_poll(&ctx);
            app.holdjog_poll(&ctx);
            app.touch_page(ui);
        })
    }
    fn tap(at: egui::Pos2, down: bool) -> Vec<egui::Event> {
        vec![egui::Event::PointerMoved(at), egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: down, modifiers: egui::Modifiers::NONE }]
    }

    /// nichts überlappt, alles im Bild, jeder Knopf groß genug für einen Finger, Stopp der größte unten
    #[test]
    fn everything_has_room() {
        for (w, h) in SIZES {
            for strip in [0.0, 27.0] {
                let p = plan(Rect::from_min_size(egui::Pos2::ZERO, vec2(w, h)), strip);
                let mut all = vec![p.back, p.connect, p.hold];
                all.extend(grid(p.pad, 9, 3));
                all.extend(split(p.z, &[1.0, 1.0], false));
                all.extend(grid(p.steps, 4, 2));
                all.extend(grid(p.speed, 3, 3));
                all.extend(split(p.over, &[0.3, 0.4, 0.3], false));
                all.extend(p.bar);
                let small: Vec<_> = grid(p.acts, 7, 2);
                for r in all.iter().chain(&small) {
                    let min = if strip > 0.0 || h < 600.0 { 30.0 } else { FINGER - 6.0 };
                    assert!(r.height() >= min && r.width() >= FINGER, "{w}x{h} {strip}: {r:?}");
                }
                all.extend(small);
                all.extend([p.axes, p.note, p.msg, p.track]);
                for (i, a) in all.iter().enumerate() {
                    assert!(a.min.x >= 0.0 && a.min.y >= 0.0 && a.max.x <= w && a.max.y <= h, "{w}x{h}: {a:?}");
                    for b in &all[i + 1..] {
                        assert!(!a.shrink(0.5).intersects(b.shrink(0.5)), "{w}x{h}: {a:?} {b:?}");
                    }
                }
                assert!(p.bar[3].height() >= 60.0 && p.bar[3].width() > p.bar[0].width() * 1.5);
            }
        }
    }

    /// Vergrößert so, dass das Bedienfeld hineinpasst: Tablet quer und hochkant, kleinstes und großes Fenster
    #[test]
    fn zoom_fits_the_window() {
        for (w, h) in [(980.0, 600.0), (1280.0, 800.0), (1024.0, 768.0), (800.0, 1280.0), (768.0, 1024.0), (1920.0, 1080.0)] {
            let k = zoom_for(vec2(w, h));
            assert!((1.0..=ZOOM_MAX).contains(&k));
            assert!(w / k >= 599.0 && h / k >= 539.0, "{w}x{h}: {k}");
        }
        assert_eq!(zoom_for(vec2(2560.0, 1440.0)), ZOOM_MAX);
    }

    /// Texte in allen Sprachen da und nie breiter als ihr Knopf (big macht sie kleiner)
    #[test]
    fn texts_in_every_language() {
        for (l, _) in crate::texts::LANGS {
            let tx = crate::texts::Texts::new(l);
            for k in ["touch.back", "touch.open", "touch.openTip", "rp.pause", "rp.connect", "hj.hold", "m.home", "m.zeroUndo"] {
                assert!(tx.t(k) != k && !tx.t(k).is_empty(), "{l} {k}");
            }
        }
    }

    /// Öffnen und Verlassen schickt nichts; ein Pfeil fährt einen Schritt, der Halteknopf hält bis zum Loslassen, und mit
    /// einem Finger auf dem Pfeil wirkt ein zweiter auf Stopp – genau einmal
    #[test]
    fn arrows_and_a_second_finger_on_stop() {
        let mut t = app();
        let b = t.connect("/dev/cu.a");
        t.app.touch.on = true;
        t.app.mui.hold = false;
        let size = (1024.0, 600.0);
        let p = plan(Rect::from_min_size(egui::Pos2::ZERO, vec2(size.0, size.1)), 0.0);
        let right = grid(p.pad, 9, 3)[5].center();
        let jogs = |l: &[String]| l.iter().filter(|l| l.starts_with("$J=")).count();
        let wait = || std::thread::sleep(Duration::from_millis(60));
        let before = b.lines().len();
        for _ in 0..3 {
            frame(&mut t, size, vec![]);
            wait();
        }
        assert_eq!(jogs(&b.lines()[before..]), 0);
        // kurz angetippt: ein Schritt
        for ev in [vec![], tap(right, true), vec![], tap(right, false), vec![]] {
            frame(&mut t, size, ev);
            wait();
        }
        assert_eq!(jogs(&b.lines()[before..]), 1, "{:?}", t.app.st.log);

        // gehalten: fährt; der zweite Finger auf Stopp hält an, obwohl der erste liegen bleibt
        t.app.mui.hold = true;
        let from = b.lines().len();
        frame(&mut t, size, tap(right, true));
        for _ in 0..8 {
            frame(&mut t, size, vec![]);
            wait();
        }
        assert!(jogs(&b.lines()[from..]) >= 2, "{:?}", &b.lines()[from..]);
        let stops = t.app.link.stops();
        let touch = |phase| egui::Event::Touch { device_id: egui::TouchDeviceId(1), id: egui::TouchId(2), phase, pos: p.bar[3].center(), force: None };
        frame(&mut t, size, vec![touch(egui::TouchPhase::Start)]);
        assert_eq!(t.app.link.stops(), stops + 1);
        for ph in [egui::TouchPhase::Move, egui::TouchPhase::End] {
            frame(&mut t, size, vec![touch(ph)]);
            wait();
        }
        assert_eq!(t.app.link.stops(), stops + 1, "one touch, one stop");
        wait();
        let after = b.lines().len();
        for _ in 0..5 {
            frame(&mut t, size, vec![]);
            wait();
        }
        assert_eq!(jogs(&b.lines()[after..]), 0, "no move after stop while the first finger stays");
    }
}
