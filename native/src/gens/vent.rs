//! LÜFTUNGSGITTER / LOCHMUSTER – Felder und Vorgaben wie src-ui/vent.rs + gens1.rs (vent_def, vent_load, vent_place),
//! Rechnung `vent()` aus src-tauri/src/generators.rs.
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Line, Out, Part};
use crate::generators::{vent, VentOptions};
use crate::jsmath::to_fixed;
use eframe::egui;
use serde_json::{json, Value};

const SHAPES: [&str; 2] = ["rect", "circle"];
const PATTERNS: [&str; 4] = ["hex", "round", "square", "slot"];

pub struct Vent {
    o: VentOptions,
}

fn defaults() -> VentOptions {
    VentOptions {
        shape: "rect".into(),
        width: 120.0,
        height: 80.0,
        radius: 6.0,
        margin: 6.0,
        pattern: "hex".into(),
        size: 6.0,
        web: 1.5,
        slot_length: 20.0,
        plate: true,
        mount_d: 4.0,
        mount_inset: 6.0,
    }
}

impl Default for Vent {
    fn default() -> Self {
        Vent { o: defaults() }
    }
}

impl Generator for Vent {
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        // wie vent.rs der App: Blech grau, Kante hell
        super::look::Look::metal()
    }
    fn key(&self) -> &'static str {
        "vent"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_vent"
    }
    fn title_key(&self) -> &'static str {
        "vent.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("vent.desc")
    }
    fn place_key(&self) -> &'static str {
        "vent.place"
    }
    fn reset(&mut self) {
        self.o = defaults();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        let o = &mut self.o;
        // Grenzen wie num() im Fenster der App
        take_num(&s, "width", &mut o.width, 10.0, 3000.0);
        take_num(&s, "height", &mut o.height, 10.0, 3000.0);
        take_num(&s, "radius", &mut o.radius, 0.0, 1000.0);
        take_num(&s, "margin", &mut o.margin, 0.0, 500.0);
        take_num(&s, "size", &mut o.size, 0.3, 500.0);
        take_num(&s, "web", &mut o.web, 0.3, 100.0);
        take_num(&s, "slotLength", &mut o.slot_length, 1.0, 1000.0);
        take_num(&s, "mountD", &mut o.mount_d, 0.0, 50.0);
        take_num(&s, "mountInset", &mut o.mount_inset, 1.0, 500.0);
        take_enum(&s, "shape", &mut o.shape, &SHAPES);
        take_enum(&s, "pattern", &mut o.pattern, &PATTERNS);
        take_bool(&s, "plate", &mut o.plate);
    }
    fn save(&self) -> String {
        let o = &self.o;
        json!({
            "shape": o.shape, "width": o.width, "height": o.height, "radius": o.radius, "margin": o.margin,
            "pattern": o.pattern, "size": o.size, "web": o.web, "slotLength": o.slot_length, "plate": o.plate,
            "mountD": o.mount_d, "mountInset": o.mount_inset,
        })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, o) = (c.tx, &mut self.o);
        super::form::card(ui, c.tx, "shape");
        pick(ui, tx, "vt-shape", tx.t("vent.shape"), &mut o.shape, &SHAPES, "vent.shape.");
        num(ui, tx.t("vent.width"), &mut o.width, 10.0, 3000.0, 1.0, "mm");
        if o.shape == "rect" {
            num(ui, tx.t("vent.height"), &mut o.height, 10.0, 3000.0, 1.0, "mm");
            num(ui, tx.t("vent.radius"), &mut o.radius, 0.0, 1000.0, 0.5, "mm");
        }
        num(ui, tx.t("vent.margin"), &mut o.margin, 0.0, 500.0, 0.5, "mm");
        super::form::card(ui, c.tx, "pattern");
        pick(ui, tx, "vt-pat", tx.t("vent.pattern"), &mut o.pattern, &PATTERNS, "vent.pattern.");
        num(ui, tx.t("vent.size"), &mut o.size, 0.3, 500.0, 0.1, "mm");
        num(ui, tx.t("vent.web"), &mut o.web, 0.3, 100.0, 0.1, "mm");
        if o.pattern == "slot" {
            num(ui, tx.t("vent.slotLength"), &mut o.slot_length, 1.0, 1000.0, 0.5, "mm");
        }
        super::form::card(ui, c.tx, "mount");
        check(ui, tx.t("vent.plate"), &mut o.plate);
        num(ui, tx.t("vent.mountD"), &mut o.mount_d, 0.0, 50.0, 0.1, "mm");
        if o.mount_d > 0.0 {
            num(ui, tx.t("vent.mountInset"), &mut o.mount_inset, 1.0, 500.0, 0.5, "mm");
        }
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, &self.o);
        let r = vent(o);
        // erst die Löcher, dann der Umriss (vent_place)
        let mut lines: Vec<Line> = r.holes.iter().chain(r.mounts.iter()).map(|h| Line::closed(h.clone(), "inside")).collect();
        if let Some(ol) = &r.outline {
            lines.push(Line::closed(ol.clone(), "outside"));
        }
        let open = if r.open_area.is_finite() { r.open_area } else { 0.0 };
        let mut warn: Vec<String> = r.warnings.iter().map(|k| tx.t(k)).collect();
        if c.mode == "mill" {
            if let Some(d) = c.tool_d.filter(|d| *d > o.size) {
                warn.push(tx.tv("vent.warnTool", &[("tool", to_fixed(d, 2)), ("s", to_fixed(o.size, 1))]));
            }
        }
        let n = r.holes.len();
        Out {
            parts: if r.holes.is_empty() && r.mounts.is_empty() { Vec::new() } else { vec![Part { lines, label: tx.t("vent.title") }] },
            info: vec![tx.tv("vent.info", &[("n", n.to_string()), ("p", to_fixed(open, 0))])],
            warn,
            done: tx.tv("vent.done", &[("n", n.to_string())]),
            ..Default::default()
        }
    }
}
