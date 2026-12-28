//! HANDY- UND TABLET-HALTER – Fenster zu den Rechnungen aus core/src/phonestand.rs und phonewall.rs (Tasche für die Wand)
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::jsmath::to_fixed;
use crate::phonestand::{cross, stand, Opts, Stand, LOW};
use crate::phonewall;
use eframe::egui;
use serde_json::{json, Value};

/// Vorgaben: Kennung und Breite, Höhe der Lehne, Höhe und Dicke des Geräts, Materialstärke. Ungefähre Maße, alle änderbar
const DEVICES: [&str; 4] = ["phone", "phoneBig", "tablet", "own"];
const SIZES: [[f64; 5]; 3] = [[80.0, 110.0, 150.0, 13.0, 4.0], [85.0, 120.0, 170.0, 15.0, 4.0], [170.0, 160.0, 250.0, 14.0, 5.0]];
/// Tasche: innen so breit, Vorderwand so hoch
const POCKETS: [[f64; 2]; 3] = [[84.0, 80.0], [90.0, 90.0], [182.0, 130.0]];
const PLACES: [&str; 2] = ["lip", "rest"];
/// mit Sitz und Lehne, zwei gekreuzte Platten zum Mitnehmen oder eine Tasche für die Wand
const KINDS: [&str; 3] = ["plates", "cross", "wall"];

pub struct PhoneStand {
    pub o: Opts,
    kind: String,
    device: String,
    words: Words,
    place: String,
    /// Tasche: innen breit, Vorderwand hoch, Rückwand darüber, Fächer, Schraube
    inner: f64,
    front: f64,
    over: f64,
    n: usize,
    screw: f64,
}
impl Default for PhoneStand {
    fn default() -> Self {
        let mut g = PhoneStand {
            o: Opts { w: 80.0, h: 110.0, dev_h: 150.0, dev_t: 13.0, angle: 68.0, lip: 12.0, lift: 32.0, t: 4.0, play: 0.15, cable: 16.0, puck: 0.0, light: true, radius: 6.0, tool: 0.0 },
            kind: "plates".into(),
            device: "phone".into(),
            words: Words::new(""),
            place: "lip".into(),
            inner: 84.0,
            front: 80.0,
            over: 50.0,
            n: 1,
            screw: 4.5,
        };
        g.preset_size();
        g
    }
}
impl PhoneStand {
    fn preset_size(&mut self) {
        if let Some(s) = DEVICES.iter().position(|d| *d == self.device).and_then(|i| SIZES.get(i)) {
            (self.o.w, self.o.h, self.o.dev_h, self.o.dev_t, self.o.t) = (s[0], s[1], s[2], s[3], s[4]);
        }
        if let Some(s) = DEVICES.iter().position(|d| *d == self.device).and_then(|i| POCKETS.get(i)) {
            (self.inner, self.front) = (s[0], s[1]);
        }
    }
    /// Tasche: 2 mm Luft vor und hinter dem Gerät zusammen
    fn pocket(&self, tool: f64, c: &Ctx, warn: &mut Vec<String>) -> Option<phonewall::Made> {
        let o = &self.o;
        let mut m = phonewall::build(&phonewall::Opts { w: self.inner, d: o.dev_t + 2.0, n: self.n, pocket: self.front, over: self.over, cable: o.cable, screw: self.screw, radius: o.radius, t: o.t, play: o.play, tool }).ok()?;
        // ein Name je Fach, alle gleich groß; sind es weniger Namen, stehen sie in der Mitte
        let names: Vec<Words> = self.words.text.split(super::COMMAS).map(str::trim).filter(|n| !n.is_empty()).take(self.n).map(|n| Words { text: n.into(), ..self.words.clone() }).collect();
        let b = m.text[0];
        let room = [b[2] - b[0], (b[3] - b[1]).min((b[2] - b[0]) * 0.34)];
        let sizes: Vec<_> = names.iter().map(|n| n.area(c.tx, &n.text, warn)).filter(|a| !a.is_empty()).map(|a| crate::flatkit::span(&a)).map(|s| [s[2] - s[0], s[3] - s[1]]).collect();
        let k = sizes.iter().map(|s| (room[0] / s[0]).min(room[1] / s[1])).fold(f64::MAX, f64::min);
        let first = (self.n - names.len()) / 2;
        for (i, n) in names.iter().enumerate() {
            // Schriften nur aus Strichen haben keine Fläche: jede füllt ihr Feld
            let [w, h] = if sizes.len() == names.len() { [sizes[i][0] * k, sizes[i][1] * k] } else { room };
            let b = m.text[first + i];
            let (x, y) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
            let (marks, lines) = n.fit(c.tx, [x - w / 2.0, y - h / 2.0, x + w / 2.0, y + h / 2.0], warn);
            m.pieces[1].marks.extend(marks);
            m.pieces[1].lines.extend(lines);
        }
        Some(m)
    }
    fn made(&self, tool: f64, c: &Ctx, warn: &mut Vec<String>) -> Option<Stand> {
        if self.kind == "cross" {
            return cross(&Opts { tool, ..self.o.clone() }).ok();
        }
        let mut s = stand(&Opts { tool, ..self.o.clone() }).ok()?;
        let (i, b) = if self.place == "rest" { (1, s.rest_box) } else { (3, s.lip_box) };
        // auf der Lehne nicht höher als ein Drittel der Breite, sonst wirkt ein kurzer Name riesig
        let high = (b[3] - b[1]).min((b[2] - b[0]) * 0.34);
        let mid = (b[1] + b[3]) / 2.0;
        (s.pieces[i].marks, s.pieces[i].lines) = self.words.fit(c.tx, [b[0], mid - high / 2.0, b[2], mid + high / 2.0], warn);
        Some(s)
    }
}

impl Generator for PhoneStand {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "phoneStand"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_phone_stand"
    }
    fn title_key(&self) -> &'static str {
        "phs.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("phs.desc")
    }
    fn place_key(&self) -> &'static str {
        "shelf.place"
    }
    fn reset(&mut self) {
        *self = Self::default();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        *self = Self::default();
        take_enum(&s, "kind", &mut self.kind, &KINDS);
        take_enum(&s, "device", &mut self.device, &DEVICES);
        self.preset_size();
        let o = &mut self.o;
        take_num(&s, "w", &mut o.w, 50.0, 400.0);
        take_num(&s, "h", &mut o.h, 40.0, 350.0);
        take_num(&s, "devH", &mut o.dev_h, 60.0, 450.0);
        take_num(&s, "devT", &mut o.dev_t, 8.0, 40.0);
        take_num(&s, "angle", &mut o.angle, 45.0, 82.0);
        take_num(&s, "lip", &mut o.lip, 4.0, 40.0);
        take_num(&s, "lift", &mut o.lift, 0.0, 120.0);
        take_num(&s, "t", &mut o.t, 2.5, 12.0);
        take_num(&s, "play", &mut o.play, 0.0, 1.0);
        take_num(&s, "cable", &mut o.cable, 0.0, 60.0);
        take_num(&s, "puck", &mut o.puck, 0.0, 120.0);
        take_bool(&s, "light", &mut o.light);
        take_num(&s, "radius", &mut o.radius, 0.0, 40.0);
        take_enum(&s, "place", &mut self.place, &PLACES);
        self.words.load(&s);
        for (k, v, lo, hi) in [("inner", &mut self.inner, 30.0, 400.0), ("front", &mut self.front, 30.0, 300.0), ("over", &mut self.over, 10.0, 300.0), ("screw", &mut self.screw, 2.0, 10.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_count(&s, "n", &mut self.n, 1, 6);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": self.kind, "device": self.device, "w": o.w, "h": o.h, "devH": o.dev_h, "devT": o.dev_t, "angle": o.angle, "lip": o.lip, "lift": o.lift, "t": o.t,
            "play": o.play, "cable": o.cable, "puck": o.puck, "light": o.light, "radius": o.radius, "place": self.place,
            "inner": self.inner, "front": self.front, "over": self.over, "n": self.n, "screw": self.screw });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        pick(ui, tx, "phs-kind", tx.t("crk.kind"), &mut self.kind, &KINDS, "phs.kind.");
        let (flat, wall) = (self.kind == "cross", self.kind == "wall");
        super::form::card(ui, tx, "content");
        let before = self.device.clone();
        pick(ui, tx, "phs-device", tx.t("phs.device"), &mut self.device, &DEVICES, "phs.device.");
        if before != self.device {
            self.preset_size();
        }
        let o = &mut self.o;
        if !wall {
            num(ui, tx.t("phs.devH"), &mut o.dev_h, 60.0, 450.0, 1.0, "mm");
        }
        num(ui, tx.t("phs.devT"), &mut o.dev_t, 8.0, 40.0, 0.5, "mm");
        hint(ui, tx.t("phs.devHint"));
        if wall {
            super::form::card(ui, tx, "size");
            count(ui, tx.t("phs.n"), &mut self.n, 1, 6);
            num(ui, tx.t("phs.inner"), &mut self.inner, 30.0, 400.0, 1.0, "mm");
            num(ui, tx.t("phs.front"), &mut self.front, 30.0, 300.0, 1.0, "mm");
            num(ui, tx.t("phs.back"), &mut self.over, 10.0, 300.0, 1.0, "mm");
            num(ui, tx.t("part.radius"), &mut o.radius, 0.0, 40.0, 1.0, "mm");
            super::form::card(ui, tx, "openings");
            num(ui, tx.t("phs.cable"), &mut o.cable, 0.0, 60.0, 1.0, "mm");
            super::form::card(ui, tx, "text");
            self.words.fields(ui, tx, "phs", tx.t("ds.text"));
            if self.n > 1 {
                hint(ui, tx.t("phs.namesHint"));
            }
            super::form::card(ui, tx, "mount");
            num(ui, tx.t("pgw.screw"), &mut self.screw, 2.0, 10.0, 0.5, "mm");
            super::form::card(ui, tx, "fit");
            num(ui, tx.t("box.t"), &mut o.t, 2.5, 12.0, 0.1, "mm");
            num(ui, tx.t("ds.play"), &mut o.play, 0.0, 1.0, 0.05, "mm");
            hint(ui, tx.t("gen.fitHint"));
            return;
        }
        super::form::card(ui, tx, "size");
        num(ui, tx.t("part.width"), &mut o.w, 50.0, 400.0, 1.0, "mm");
        num(ui, tx.t("phs.h"), &mut o.h, 40.0, 350.0, 1.0, "mm");
        num(ui, tx.t("phs.angle"), &mut o.angle, 45.0, 82.0, 1.0, "°");
        num(ui, tx.t("phs.lip"), &mut o.lip, 4.0, 40.0, 1.0, "mm");
        if flat {
            num(ui, tx.t("phs.over"), &mut o.lift, 0.0, 120.0, 1.0, "mm");
        } else {
            num(ui, tx.t("part.radius"), &mut o.radius, 0.0, 40.0, 1.0, "mm");
            check(ui, tx.t("phs.light"), &mut o.light);
            super::form::card(ui, tx, "openings");
            num(ui, tx.t("phs.cable"), &mut o.cable, 0.0, 60.0, 1.0, "mm");
            num(ui, tx.t("phs.lift"), &mut o.lift, 0.0, 120.0, 1.0, "mm");
            hint(ui, tx.t("phs.cableHint"));
            num(ui, tx.t("phs.puck"), &mut o.puck, 0.0, 120.0, 0.5, "mm");
            super::form::card(ui, tx, "text");
            self.words.fields(ui, tx, "phs", tx.t("ds.text"));
            pick(ui, tx, "phs-place", tx.t("phs.place"), &mut self.place, &PLACES, "phs.place.");
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.5, 12.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "gen.3d.hint"
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.65, elev: 0.3, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        if self.kind == "wall" {
            return Some((view(&self.pocket(0.0, c, &mut vec![]).unwrap_or_default().pieces), self.o.t));
        }
        Some((view(&self.made(0.0, c, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        if self.kind == "wall" {
            let Some(m) = self.pocket(tool, c, &mut warn) else {
                return Out { warn: vec![tx.t("phs.warnWall")], ..Out::default() };
            };
            let l = laid(tx, &m.pieces, c.bed);
            if !m.cable_ok {
                warn.push(tx.t("phs.warnFloor"));
            }
            if tool > self.o.t + self.o.play + 1e-6 {
                warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(self.o.t + self.o.play, 2))]));
            }
            warn.extend(bed_warnings(tx, &l));
            let n = l.parts.len().to_string();
            let f = |v: f64| to_fixed(v, 0);
            let info = vec![tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]), tx.t("phs.build.wall")];
            return Out { layout: Layout::Keep, info, warn, done: tx.tv("phs.done", &[("n", n)]), parts: l.parts };
        }
        let Some(s) = self.made(tool, c, &mut warn) else {
            return Out { warn: vec![tx.t(if self.kind == "cross" { "phs.warnCross" } else { "osg.warnCalc" })], ..Out::default() };
        };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let l = laid(tx, &s.pieces, c.bed);
        let flat = self.kind == "cross";
        if flat {
            // das Kabel kommt zwischen den Platten hindurch
        } else if o.cable > 0.0 && s.window.is_none() {
            warn.push(tx.t("phs.warnCable"));
        } else if o.cable > 0.0 && o.lift < 25.0 {
            warn.push(tx.tv("phs.warnLift", &[("h", f(o.lift))]));
        }
        if !s.puck_fits {
            warn.push(tx.t("phs.warnPuck"));
        }
        if o.h < o.dev_h * 0.45 {
            warn.push(tx.tv("phs.warnLow", &[("h", f(o.dev_h * 0.45))]));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        warn.extend(bed_warnings(tx, &l));
        let mut info = vec![tx.tv("phs.info", &[("n", l.parts.len().to_string()), ("d", f(s.depth)), ("s", f(s.safe))])];
        if flat {
            info.push(tx.tv("phs.infoCross", &[("a", f(s.apart)), ("h", f(o.lift.max(LOW).max(3.0 * o.t)))]));
        }
        info.push(tx.t(if flat { "lps.build.cross" } else { "phs.build" }));
        Out { layout: Layout::Keep, info, warn, done: tx.tv("phs.done", &[("n", l.parts.len().to_string())]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_device_gets_a_stand() {
        let tx = Texts::new("en");
        for device in DEVICES {
            for place in PLACES {
                for (mode, tool) in [("laser", None), ("mill", Some(3.0))] {
                    let c = Ctx { tx: &tx, bed: [600.0, 400.0], mode, tool_d: tool };
                    let mut g = PhoneStand::default();
                    g.load(&format!(r#"{{"device":"{device}","place":"{place}","text":"Werkstatt","puck":56,"w":100}}"#));
                    let s = g.made(tool.unwrap_or(0.0), &c, &mut vec![]).unwrap();
                    super::super::build3d::check_kit(&format!("{device} {place} {mode}"), &s.pieces, g.o.t);
                    let o = g.build(&c);
                    assert_eq!((o.parts.len(), g.panels3d(&c).unwrap().0.as_array().unwrap().len()), (5, 5));
                    assert!(o.parts.iter().any(|p| p.lines.iter().any(|l| l.mode == "engraveArea")));
                }
            }
        }
    }
    #[test]
    fn the_crossed_stand_fits_every_device() {
        let tx = Texts::new("de");
        for device in DEVICES {
            for (mode, tool) in [("laser", None), ("mill", Some(3.0))] {
                let c = Ctx { tx: &tx, bed: [600.0, 400.0], mode, tool_d: tool };
                let mut g = PhoneStand::default();
                g.load(&format!(r#"{{"kind":"cross","device":"{device}"}}"#));
                super::super::build3d::check_kit(device, &g.made(tool.unwrap_or(0.0), &c, &mut vec![]).unwrap().pieces, g.o.t);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{device} {mode}: {:?}", o.warn);
                assert_eq!((o.parts.len(), g.panels3d(&c).unwrap().0.as_array().unwrap().len()), (2, 2));
                let mut h = PhoneStand::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    #[test]
    fn the_wall_pocket_fits_every_device() {
        let tx = Texts::new("de");
        for (i, device) in DEVICES.iter().enumerate() {
            for (mode, tool) in [("laser", None), ("mill", Some(3.0))] {
                let c = Ctx { tx: &tx, bed: [800.0, 600.0], mode, tool_d: tool };
                let mut g = PhoneStand::default();
                g.load(&json!({ "kind": "wall", "device": device, "n": i + 1, "text": "Laden, Anna, Tablet" }).to_string());
                super::super::build3d::check_kit(device, &g.pocket(tool.unwrap_or(0.0), &c, &mut vec![]).unwrap().pieces, g.o.t);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{device} {mode}: {:?}", o.warn);
                // zwei Platten, Boden und je Fach eine Wand mehr als Fächer
                assert_eq!((o.parts.len(), g.panels3d(&c).unwrap().0.as_array().unwrap().len()), (5 + i, 5 + i));
                // je Fach ein Name, höchstens drei
                let made = g.pocket(tool.unwrap_or(0.0), &c, &mut vec![]).unwrap();
                let named = made.text.iter().filter(|b| made.pieces[1].marks.iter().any(|m| m[0].iter().all(|q| q[0] > b[0] && q[0] < b[2]))).count();
                assert_eq!(named, (i + 1).min(3), "{device}");
                let mut h = PhoneStand::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [600.0, 400.0], mode: "laser", tool_d: None };
        assert!(PhoneStand::default().build(&c).warn.is_empty(), "{:?}", PhoneStand::default().build(&c).warn);
        for (set, key) in [(r#"{"lift":10}"#, "phs.warnLift"), (r#"{"puck":90}"#, "phs.warnPuck"), (r#"{"h":50}"#, "phs.warnLow"), (r#"{"devT":8,"t":12,"cable":20}"#, "phs.warnCable"), (r#"{"kind":"cross","h":40,"angle":45}"#, "phs.warnCross"),
            (r#"{"kind":"wall","front":30,"t":8}"#, "phs.warnWall"), (r#"{"kind":"wall","devT":9,"t":6}"#, "phs.warnFloor")] {
            let mut g = PhoneStand::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
