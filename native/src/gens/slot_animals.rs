//! STECKTIERE – Fenster zur Rechnung aus core/src/animals.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::animals::{animal, least_size, zoo, Opts, Zoo, KINDS};
use crate::jsmath::to_fixed;
use eframe::egui;
use serde_json::{json, Value};

const SIZE: [f64; 2] = [60.0, 1200.0];

pub struct SlotAnimals {
    pub o: Opts,
    words: Words,
}
fn preset(kind: &str) -> Opts {
    Opts { kind: kind.into(), size: animal(kind).size, n: 1, young: 0, detail: true, named: false, t: 4.0, play: 0.15, tool: 0.0 }
}
impl Default for SlotAnimals {
    fn default() -> Self {
        SlotAnimals { o: preset(KINDS[0]), words: Words { bold: true, ..Words::new("") } }
    }
}
impl SlotAnimals {
    fn opts(&self, tool: f64) -> Opts {
        Opts { tool, named: !self.words.text.trim().is_empty(), ..self.o.clone() }
    }
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Zoo> {
        let o = self.opts(tool);
        let mut z = zoo(&o).ok()?;
        if let (true, Some((i, b))) = (o.named, z.text) {
            let (marks, lines) = self.words.fit(c.tx, b, warn);
            z.pieces[i].marks = marks;
            z.pieces[i].lines.extend(lines);
        }
        Some(z)
    }
}

impl Generator for SlotAnimals {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "animals"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_animals"
    }
    fn title_key(&self) -> &'static str {
        "anm.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("anm.desc")
    }
    fn place_key(&self) -> &'static str {
        "shelf.place"
    }
    fn reset(&mut self) {
        *self = Self::default();
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "gen.3d.hint"
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        *self = Self::default();
        take_enum(&s, "kind", &mut self.o.kind, &KINDS);
        self.o = preset(&self.o.kind);
        let o = &mut self.o;
        take_count(&s, "n", &mut o.n, 1, 12);
        take_count(&s, "young", &mut o.young, 0, 12);
        for (k, v, lo, hi) in [("size", &mut o.size, SIZE[0], SIZE[1]), ("t", &mut o.t, 2.0, 20.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_bool(&s, "detail", &mut o.detail);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": o.kind, "size": o.size, "n": o.n, "young": o.young, "detail": o.detail, "t": o.t, "play": o.play });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        if pick(ui, tx, "anm-kind", tx.t("anm.kind"), &mut self.o.kind, &KINDS, "anm.kind.") {
            self.o = Opts { size: animal(&self.o.kind).size, ..self.o.clone() };
        }
        let o = &mut self.o;
        count(ui, tx.t("anm.n"), &mut o.n, 1, 12);
        count(ui, tx.t("anm.young"), &mut o.young, 0, 12);
        hint(ui, tx.t("anm.youngHint"));
        super::form::card(ui, tx, "size");
        num(ui, tx.t("anm.size"), &mut o.size, SIZE[0], SIZE[1], 5.0, "mm");
        hint(ui, tx.t("anm.sizeHint"));
        super::form::card(ui, tx, "text");
        self.words.fields(ui, tx, "anm", tx.t("ds.text"));
        check(ui, tx.t("anm.detail"), &mut self.o.detail);
        hint(ui, tx.t("anm.detailHint"));
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 20.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        // der Kopf ist rechts und schaut nach vorn
        // mit Namen mehr von der Seite, sonst verdeckt das vordere Bein die letzten Buchstaben
        let yaw = if self.words.text.trim().is_empty() { -0.65 } else { -0.3 };
        super::box3d::Cam { yaw, elev: 0.3, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(c, 0.0, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let least = |young: usize| f(least_size(&Opts { young, ..self.opts(tool) }));
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![tx.tv("anm.warnSmall", &[("v", least(0))])], ..Out::default() };
        };
        if !m.young_ok {
            warn.push(tx.tv("anm.warnYoung", &[("v", least(1))]));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let a = animal(&o.kind);
        let head = a.cross.iter().any(|c| !matches!(c.name, "anmBack" | "anmFront"));
        let info = vec![
            tx.tv(if o.n + o.young > 1 { "anm.info" } else { "sto.info" }, &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]),
            tx.t(if a.beside.is_some() { "anm.build.bars" } else if head { "anm.build" } else { "anm.build.legs" }),
            tx.t("anm.safe"),
        ];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_animal_can_be_cut() {
        let tx = Texts::new("de");
        std::thread::scope(|s| {
            for (i, kind) in KINDS.iter().enumerate() {
                let tx = &tx;
                s.spawn(move || {
                    for k in 0..2 {
                        let set = json!({ "kind": kind, "size": 260 + 90 * k, "n": 1 + k, "young": k, "text": if (i + k) % 2 == 0 { "Emma" } else { "" }, "t": 3 + (i + k) % 3, "detail": i % 3 > 0 }).to_string();
                        let (mode, tool) = if k == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                        let c = Ctx { tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
                        let mut g = SlotAnimals::default();
                        g.load(&set);
                        let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap_or_else(|| panic!("{set}"));
                        super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                        assert_eq!(m.pieces.iter().any(|p| !p.marks.is_empty()), (i + k) % 2 == 0, "{set}");
                        let o = g.build(&c);
                        assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                        assert_eq!(o.parts.len(), m.pieces.iter().map(|p| p.at.len()).sum::<usize>());
                        let mut h = SlotAnimals::default();
                        h.load(&g.save());
                        assert_eq!(h.save(), g.save());
                    }
                });
            }
        });
    }
    #[test]
    fn every_limit_is_named_and_the_start_fits_a_small_bed() {
        let tx = Texts::new("en");
        let small = Ctx { tx: &tx, bed: [300.0, 300.0], mode: "laser", tool_d: None };
        for kind in KINDS {
            let mut g = SlotAnimals::default();
            g.load(&json!({ "kind": kind }).to_string());
            assert_eq!(g.o.size, animal(kind).size);
            assert!(g.build(&small).warn.is_empty(), "{kind}: {:?}", g.build(&small).warn);
        }
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(3.0) };
        for (set, key) in [(r#"{"kind":"giraffe","size":70}"#, "anm.warnSmall"), (r#"{"kind":"giraffe","size":140,"young":1}"#, "anm.warnYoung"), (r#"{"t":2}"#, "sw.warn.tool")] {
            let mut g = SlotAnimals::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
