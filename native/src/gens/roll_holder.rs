//! ROLLENHALTER – Fenster zur Rechnung aus core/src/rollholder.rs
use super::boxkit::hint;
use super::build3d::{dowel, extra, laid, tiles, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::wall_clock::WREATH;
use super::{num, pick, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::flatkit::circle;
use crate::jsmath::to_fixed;
use crate::kit::Place;
use crate::rollholder::{defaults, holder, Holder, Opts, KINDS};
use eframe::egui;
use serde_json::{json, Value};

pub struct RollHolder {
    pub o: Opts,
    /// Breite einer Rolle: für die Zahl der Rollen und die 3D-Ansicht
    band: f64,
    theme: String,
    words: Words,
}
/// Breite einer Rolle in der Vorlage: Klebeband oder Küchenrolle
fn band(kind: &str) -> f64 {
    if matches!(kind, "kitchen" | "upright") { 230.0 } else { 18.0 }
}
impl Default for RollHolder {
    fn default() -> Self {
        RollHolder { o: defaults("steps"), band: band("steps"), theme: "none".into(), words: Words { bold: true, ..Words::new("") } }
    }
}
impl RollHolder {
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Holder> {
        let w = if self.upright() { self.band * self.o.rows as f64 } else { self.o.w };
        let mut r = holder(&Opts { tool, w, ..self.o.clone() }).ok()?;
        if let Some((i, b)) = r.text {
            (r.pieces[i].marks, r.pieces[i].lines) = self.words.banner(c.tx, b, &tiles(&self.theme), warn);
        }
        Some(r)
    }
    /// stehendes Rundholz: die Rollen stecken übereinander
    fn upright(&self) -> bool {
        self.o.kind == "upright"
    }
    /// Rollen je Reihe, dazwischen und an den Seiten 1 mm Luft
    fn per_row(&self) -> usize {
        ((self.o.w - 1.0) / (self.band + 1.0) + 1e-9).floor().max(0.0) as usize
    }
}

impl Generator for RollHolder {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "rollHolder"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_roll_holder"
    }
    fn title_key(&self) -> &'static str {
        "rol.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("rol.desc")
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
        (self.o, self.band) = (defaults(&self.o.kind), band(&self.o.kind));
        let o = &mut self.o;
        take_enum(&s, "theme", &mut self.theme, &WREATH);
        take_count(&s, "rows", &mut o.rows, 1, 8);
        for (k, v, lo, hi) in [("w", &mut o.w, 50.0, 700.0), ("dia", &mut o.dia, 20.0, 250.0), ("core", &mut o.core, 6.0, 120.0), ("rod", &mut o.rod, 4.0, 40.0), ("air", &mut o.air, 2.0, 40.0), ("head", &mut o.head, 5.0, 14.0), ("band", &mut self.band, 3.0, 300.0), ("t", &mut o.t, 3.0, 20.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": o.kind, "theme": self.theme, "rows": o.rows, "w": o.w, "dia": o.dia, "core": o.core, "rod": o.rod, "air": o.air, "head": o.head, "band": self.band, "t": o.t, "play": o.play });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        let old = band(&self.o.kind);
        if pick(ui, tx, "rol-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "rol.kind.") && (band(&self.o.kind) != old || self.upright()) {
            // andere Rollen, andere Maße
            (self.o, self.band) = (Opts { t: self.o.t, play: self.o.play, ..defaults(&self.o.kind) }, band(&self.o.kind));
        }
        let upright = self.upright();
        let o = &mut self.o;
        count(ui, tx.t(if upright { "rol.stack" } else { "rol.rows" }), &mut o.rows, 1, if upright { 4 } else { 8 });
        super::form::card(ui, tx, "content");
        num(ui, tx.t("rol.dia"), &mut o.dia, 20.0, 250.0, 1.0, "mm");
        num(ui, tx.t("rol.core"), &mut o.core, 6.0, 120.0, 1.0, "mm");
        num(ui, tx.t("rol.band"), &mut self.band, 3.0, 300.0, 1.0, "mm");
        hint(ui, tx.t("rol.dimHint"));
        super::form::card(ui, tx, "size");
        if !upright {
            num(ui, tx.t("rol.w"), &mut o.w, 50.0, 700.0, 5.0, "mm");
        }
        num(ui, tx.t("rod.d"), &mut o.rod, 4.0, 40.0, 0.5, "mm");
        num(ui, tx.t(if upright { "rol.edge" } else { "rol.air" }), &mut o.air, 2.0, 40.0, 1.0, "mm");
        if matches!(o.kind.as_str(), "wall" | "kitchen") {
            num(ui, tx.t("rol.head"), &mut o.head, 5.0, 14.0, 0.5, "mm");
        }
        if !upright {
            super::form::card(ui, tx, "text");
            self.words.fields(ui, tx, "rol", tx.t("ds.text"));
            pick(ui, tx, "rol-theme", tx.t("cst.theme"), &mut self.theme, &WREATH, "box.pat.");
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 3.0, 20.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.55, elev: 0.4, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        const COLORS: [[u8; 3]; 6] = [[214, 84, 74], [70, 130, 190], [240, 200, 84], [110, 170, 100], [200, 110, 160], [120, 100, 180]];
        let o = &self.o;
        let m = self.made(c, 0.0, &mut vec![]).unwrap_or_default();
        let mut v = view(&m.pieces);
        let list = v.as_array_mut()?;
        // quer: x nach hinten, y nach oben, die Dicke nach rechts
        let at = |x: f64, q: super::XY| Place::side([x, q[0], q[1]]);
        let ring = vec![vec![circle([0.0; 2], o.dia / 2.0), circle([0.0; 2], o.core / 2.0).into_iter().rev().collect()]];
        if self.upright() {
            if m.pieces.is_empty() {
                return Some((v, o.t));
            }
            let (z, h) = (2.0 * o.t, self.band * o.rows as f64);
            let up = |z: f64| Place::flat([0.0, 0.0, z]);
            list.extend(dowel(&up(o.t), o.rod, o.t));
            for k in 0..o.rows {
                list.extend(extra("rolRoll", &ring, &up(z + k as f64 * self.band), self.band, [236, 232, 222]));
            }
            list.extend(dowel(&up(z + h), o.rod, o.t + m.rod_len - z - h));
            return Some((v, o.t));
        }
        let n = self.per_row();
        for (i, q) in m.rods.iter().enumerate() {
            // die Reihe steht in der Mitte
            let n = n.min(40);
            let x0 = -(n as f64 * (self.band + 1.0) - 1.0) / 2.0;
            for k in 0..n {
                list.extend(extra("rolRoll", &ring, &at(x0 + k as f64 * (self.band + 1.0), Holder::roll(o, *q)), self.band, if o.kind == "kitchen" { [236, 232, 222] } else { COLORS[(i * 2 + k) % 6] }));
            }
            // vom Rundstab nur, was man sieht: außen durch die Seite und innen bis zur ersten Rolle. In einem Stück malten die
            // kleinen Bilder (Teil für Teil) ihn vor die Rollen oder hinter die Seite
            let (end, side, roll) = (m.rod_len / 2.0, o.w / 2.0, if n == 0 { 0.0 } else { -x0 });
            for (from, to) in [(-end, -side), (-side, -roll), (roll, side), (side, end)] {
                list.extend(dowel(&at(from, *q), o.rod, to - from));
            }
        }
        Some((v, o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let Some(m) = self.made(c, tool, &mut warn) else {
            let key = if o.core < o.rod + 0.5 || o.dia < o.core + 4.0 { "rol.warnRoll" } else { "rol.warnSmall" };
            return Out { warn: vec![tx.t(key)], ..Out::default() };
        };
        let (n, upright) = (self.per_row(), self.upright());
        if n == 0 && !upright {
            warn.push(tx.t("rol.warnBand"));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        if tool > o.rod {
            warn.push(tx.t("rod.warnTool"));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let parts = l.parts.len().to_string();
        let build = if o.kind == "kitchen" { "wall" } else { o.kind.as_str() };
        let mut info = vec![
            tx.tv("sto.info", &[("n", parts.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]),
            tx.tv("rol.fits", &[("n", n.to_string()), ("m", (n * o.rows).to_string())]),
            tx.tv("rod.need", &[("n", m.rods.len().max(1).to_string()), ("d", to_fixed(o.rod, 1)), ("l", f(m.rod_len))]),
            tx.t(&format!("rol.build.{build}")),
            tx.t("rol.load"),
        ];
        if upright {
            info.remove(4);
            info.remove(1);
        }
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", parts)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_roll_holder_can_be_cut() {
        let tx = Texts::new("de");
        for (i, theme) in WREATH.iter().enumerate() {
            for kind in KINDS {
                let (rows, w) = if band(kind) > 100.0 { (1 + i % 3, 240 + 10 * i) } else { (1 + i % 5, 120 + 20 * i) };
                let set = format!(r#"{{"kind":"{kind}","theme":"{theme}","text":"{}","rows":{rows},"w":{w},"t":{}}}"#, if i % 2 == 0 { "Emma" } else { "" }, 3 + i % 5);
                let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
                let mut g = RollHolder::default();
                g.load(&set);
                let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap_or_else(|| panic!("{set}"));
                super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                // Rundhölzer und Rollen sind nur in der 3D-Ansicht; die Rollen stehen zwischen den Seiten
                let v = g.panels3d(&c).unwrap().0;
                assert_eq!(v.as_array().unwrap().len(), o.parts.len() + if kind == "upright" { 2 + rows } else { rows * (4 + g.per_row()) }, "{set}");
                for p in v.as_array().unwrap().iter().filter(|p| p["name"] == "rolRoll" && kind != "upright") {
                    let x = p["at"]["o"][0].as_f64().unwrap();
                    assert!(x >= -g.o.w / 2.0 + 0.9 && x + g.band <= g.o.w / 2.0 - 0.9, "{set}: {x}");
                }
                let mut h = RollHolder::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    #[test]
    fn every_limit_is_named_and_the_start_fits_a_small_bed() {
        let tx = Texts::new("en");
        let small = Ctx { tx: &tx, bed: [400.0, 400.0], mode: "laser", tool_d: None };
        assert!(RollHolder::default().build(&small).warn.is_empty());
        for kind in KINDS {
            let mut g = RollHolder::default();
            g.load(&json!({ "kind": kind }).to_string());
            assert!(g.build(&small).warn.iter().all(|w| w.starts_with(tx.t("sw.warn.bed").split('{').next().unwrap())), "{kind}: {:?}", g.build(&small).warn);
        }
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(6.0) };
        for (set, key) in [(r#"{"core":12}"#, "rol.warnRoll"), (r#"{"kind":"wall","dia":30,"head":14}"#, "rol.warnSmall"), (r#"{"band":300}"#, "rol.warnBand"), (r#"{"rod":5,"t":8}"#, "rod.warnTool"), ("{}", "sw.warn.tool")] {
            let mut g = RollHolder::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
