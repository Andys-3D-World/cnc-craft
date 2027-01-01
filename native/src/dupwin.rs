//! DUPLIZIEREN WIE IN DER APP – Fenster „Duplizieren“ (src-ui/cmdw.rs dup_open), das Kopieren dahinter (duplicate_many in
//! src-ui/edcmd.rs) und die kleinen Befehle des Rechtsklick-Menüs, die nur Formen umstellen: Duplizieren (Strg+D),
//! Ausschneiden, ganz nach vorn/hinten (reorder) und „Auf freie Stelle“ (stock_place in src-ui/stockh.rs, die Suche
//! selbst in core/src/stockgrid.rs). Kopien macht make_copies aus editcmd.rs (wie makeCopies der App).
//! Verknüpfte Kopien wie die App (linked.rs, Haken gemerkt unter cnc_craft_dup_linked); „Danach automatisch
//! verschachteln“ wie die App mit nestwin::nest_sets (Sätze: Original + Kopien übereinander, nestShapesAsync mit sets).
use crate::edgerows::Outline;
use crate::editcmd::{self as ec, Msg, Sel};
use crate::jsmath;
use crate::nestwin;
use crate::project::MM_TO_PX;
use crate::settings::Settings;
use crate::shapes::{self, Pt};
use crate::stockgrid;
use crate::theme;
use crate::App;
use eframe::egui::{self, RichText};
use serde_json::{json, Value};

/// Belegte Fläche eines Satzes in Welt-Pixeln² (occupied_area in src-ui/edcmd.rs): Flächen der geschlossenen Pfade
/// (Löcher abgezogen) plus Umfang × Abstand / 4
pub fn occupied_area(sel: &[Value], gap_px: f64) -> f64 {
    let paths: Vec<shapes::Path> = sel.iter().flat_map(shapes::shape_to_paths).collect();
    let closed: Vec<&shapes::Path> = paths.iter().filter(|p| p.closed && p.pts.len() >= 3).collect();
    let outlines: Vec<Outline> = closed.iter().map(|p| Outline::of(&p.pts)).collect();
    let mut area = 0.0;
    let mut perim = 0.0;
    for (i, p) in closed.iter().enumerate() {
        let p0 = p.pts[0];
        let depth = outlines.iter().enumerate().filter(|(j, q)| *j != i && q.holds(p0.x, p0.y)).count();
        area += (if depth % 2 == 1 { -1.0 } else { 1.0 }) * shapes::path_area(&p.pts).abs();
    }
    for p in &paths {
        for i in 1..p.pts.len() {
            perim += (p.pts[i].x - p.pts[i - 1].x).hypot(p.pts[i].y - p.pts[i - 1].y);
        }
    }
    area.max(0.0) + (perim * gap_px) / 4.0
}

/// Anzahl Kopien für „bis das Bett voll ist“ (freie Fläche ÷ Fläche eines Satzes, höchstens 999)
pub fn fill_count(sel: &[Value], bed: [f64; 2], gap_mm: f64, margin_mm: f64) -> f64 {
    let m = MM_TO_PX;
    let mg = 2.0 * margin_mm;
    let free = (bed[0] - mg).max(0.0) * (bed[1] - mg).max(0.0) * m * m;
    let one = occupied_area(sel, gap_mm * m);
    999f64.min(if one > 0.0 { (free / one).floor() } else { 999.0 })
}

/// Die Kopien (ohne Verschachteln): Satz i liegt 5 mm × i nach rechts und unten (make_copies mit offset 5·m·i)
pub fn copies(sel: &[Value], want: f64, seed: &mut u64) -> Vec<Value> {
    copy_sets(sel, want, seed, false, false).into_iter().flatten().collect()
}

/// Kopie-Sätze wie die Schleife in duplicate_many: Satz i liegt 5 mm × i daneben, beim Verschachteln genau auf dem
/// Original (Versatz 0); verknüpfte Kopien bekommen ihr link-Feld (make_copies mit linked)
pub fn copy_sets(src: &[Value], want: f64, seed: &mut u64, nest: bool, linked: bool) -> Vec<Vec<Value>> {
    let mut sets = Vec::new();
    let mut i = 1.0;
    while i <= want {
        let off = if nest { 0.0 } else { 5.0 * MM_TO_PX * i };
        let mut set = ec::make_copies(src, seed);
        for c in set.iter_mut() {
            shapes::translate_shape(c, off, -off);
        }
        if linked {
            crate::linked::mark_linked(src, &mut set);
        }
        sets.push(set);
        i += 1.0;
    }
    sets
}

/// Ausführen wie duplicate_many: Kopien hinten anhängen, beim Verschachteln (nest = Einstellungen + Umgebung) die Sätze
/// verschachteln und Kopien, die nicht mehr aufs Bett passen, wieder entfernen (die Originale bleiben immer);
/// Originale + übrige Kopien auswählen. linked = verknüpfte Kopien (lose Formen der Auswahl werden vorher gruppiert, lk_prepare)
#[allow(clippy::too_many_arguments)]
pub fn duplicate_many(
    shapes_: &mut Vec<Value>,
    sel: &mut Sel,
    seed: &mut u64,
    fill: bool,
    count: f64,
    bed: [f64; 2],
    gap_mm: f64,
    margin_mm: f64,
    linked: bool,
    nest: Option<(&nestwin::Opts, &nestwin::Env)>,
) -> Vec<Msg> {
    if sel.iter().all(|&i| i >= shapes_.len()) {
        return vec![Msg::new("dup.selectFirst")];
    }
    let mut pre = Vec::new();
    if linked {
        let gid = format!("grp-{}", crate::edit::new_id(seed));
        pre = crate::linked::prepare(shapes_, sel, gid);
    }
    let sel_idx: Vec<usize> = sel.iter().copied().filter(|&i| i < shapes_.len()).collect();
    let src: Vec<Value> = sel_idx.iter().map(|&i| shapes_[i].clone()).collect();
    let want = if fill { fill_count(&src, bed, gap_mm, margin_mm) } else { count };
    let made_sets = copy_sets(&src, want, seed, nest.is_some(), linked);
    let start = shapes_.len();
    let mut sets: Vec<Vec<usize>> = vec![sel_idx.clone()];
    let mut at = start;
    for set in made_sets {
        sets.push((at..at + set.len()).collect());
        at += set.len();
        shapes_.extend(set);
    }
    let copy_ids: Vec<Value> = shapes_[start..].iter().map(|c| c["id"].clone()).collect();
    let mut made = want;
    if let Some((o, env)) = nest.filter(|_| !copy_ids.is_empty()) {
        let r = nestwin::nest_sets(shapes_, &sets, o, o.gap, None, false, env);
        // Kopien, die nicht mehr aufs Bett passen, wieder weg (die Originale bleiben immer)
        let failed: std::collections::HashSet<&Value> = r.failed_ids.iter().collect();
        let gone = copy_ids.iter().filter(|id| failed.contains(id)).count();
        if gone > 0 {
            let mut i = 0;
            shapes_.retain(|s| {
                i += 1;
                i <= start || !failed.contains(&s["id"])
            });
            made = 0f64.max(jsmath::js_round(want - gone as f64 / src.len() as f64));
        }
    }
    sel.clear();
    sel.extend(sel_idx);
    sel.extend(start..shapes_.len());
    let n = |v: f64| jsmath::js_num(v);
    let mut out = pre;
    out.push(if made == 0.0 || made.is_nan() {
        Msg::new("dup.none")
    } else if fill {
        Msg::new("dup.full").var("n", n(made))
    } else if made < count {
        Msg::new("dup.partial").var("n", n(made)).var("want", n(count))
    } else {
        Msg::new("dup.done").var("n", n(made))
    });
    if linked && made != 0.0 && !made.is_nan() {
        out.push(Msg::new("link.made").var("n", n(made)));
    }
    out
}

/// Strg+D: eine Kopie 5 mm daneben, die Kopie ausgewählt (insert_copies)
pub fn duplicate_once(shapes_: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64) -> Vec<Msg> {
    let src: Vec<Value> = sel.iter().filter_map(|&i| shapes_.get(i).cloned()).collect();
    if src.is_empty() {
        return vec![];
    }
    let made = copies(&src, 1.0, seed);
    let k = made.len();
    let start = shapes_.len();
    shapes_.extend(made);
    *sel = (start..shapes_.len()).collect();
    vec![Msg::new("edit.pasted").var("n", k.to_string())]
}

/// Ganz nach vorn (ans Ende der Liste) bzw. ganz nach hinten (reorder)
pub fn reorder(shapes_: &mut Vec<Value>, sel: &mut Sel, front: bool) {
    if sel.is_empty() {
        return;
    }
    let all = std::mem::take(shapes_);
    let (picked, rest): (Vec<(usize, Value)>, Vec<(usize, Value)>) = all.into_iter().enumerate().partition(|(i, _)| sel.contains(i));
    let k = picked.len();
    let order: Vec<Value> = if front { rest.into_iter().chain(picked).map(|x| x.1).collect() } else { picked.into_iter().chain(rest).map(|x| x.1).collect() };
    *shapes_ = order;
    let n = shapes_.len();
    *sel = if front { (n - k..n).collect() } else { (0..k).collect() };
}

/// Werkzeug-Radius einer Form für den Rand (shapeToolRadius in stock.ts): Laser 0,15; Plasma Fuge/2; Fräse Fräser/2
pub(crate) fn tool_radius(st: &Settings, mode: &str, s: &Value) -> f64 {
    let pick = |lib: &str, active: &str, field: &str| -> Option<f64> {
        let list = st.json(lib).and_then(|v| v.as_array().cloned()).unwrap_or_default();
        let id = s.get(field).and_then(Value::as_str);
        let act = st.get(active);
        let t = id
            .and_then(|i| list.iter().find(|t| t.get("id").and_then(Value::as_str) == Some(i)))
            .or_else(|| act.as_deref().and_then(|a| list.iter().find(|t| t.get("id").and_then(Value::as_str) == Some(a))))
            .or(list.first())?;
        Some(t.clone().get(if lib.contains("plasma") { "kerf" } else { "diameter" })?.as_f64().filter(|v| *v != 0.0 && v.is_finite()).unwrap_or(f64::NAN))
    };
    match mode {
        "laser" => 0.15,
        "plasma" => pick("cnc_craft_plasma_cuts", "cnc_craft_active_plasma_cut", "plasmaCutId").filter(|v| v.is_finite()).unwrap_or(1.5) / 2.0,
        _ => pick("cnc_craft_tool_library", "cnc_craft_active_tool_id", "toolId").filter(|v| v.is_finite()).unwrap_or(3.0) / 2.0,
    }
}

/// „Auf freie Stelle“: Verschiebung der Auswahl (Welt-Pixel) auf den nächsten freien Platz der Platte; None = kein Platz
pub fn free_spot(st: &Settings, mode: &str, bed_i: usize, bed: [f64; 2], shapes_: &[Value], sel: &Sel) -> Option<(f64, f64)> {
    let key = format!("cnc_craft_stock_{mode}{}", if bed_i > 0 { format!("_bed{bed_i}") } else { String::new() });
    let plate = st.get(&key).map(|t| stockgrid::plate_read(&t, 20)).filter(|d| d.get("cols").is_some()).unwrap_or_else(|| stockgrid::plate_new(bed[0], bed[1]));
    let margin = st.json("cnc_craft_stock_options").and_then(|o| o.get("margin").and_then(Value::as_f64)).filter(|m| m.is_finite() && *m >= 0.0).unwrap_or(2.0);
    let plain = |s: &Value| -> Value {
        if s.get("type").and_then(Value::as_str) == Some("image") {
            let mut o = serde_json::Map::new();
            for k in ["id", "type", "x", "y", "w", "h"] {
                if let Some(v) = s.get(k) {
                    o.insert(k.into(), v.clone());
                }
            }
            Value::Object(o)
        } else {
            s.clone()
        }
    };
    let with_r = |s: &Value| json!({ "shape": plain(s), "R": 2.0 * tool_radius(st, mode, s) + margin });
    let (mut a, mut b) = (Vec::new(), Vec::new());
    for (i, s) in shapes_.iter().enumerate() {
        if sel.contains(&i) {
            a.push(with_r(s));
        } else {
            b.push(with_r(s));
        }
    }
    let used = plate.get("used").cloned().unwrap_or_else(|| json!(stockgrid::encode(&vec![0u8; 0])));
    let job = json!({
        "grid": { "cols": plate["cols"], "rows": plate["rows"], "cell": plate["cell"], "x": plate["x"], "y": plate["y"] },
        "used": used, "selected": a, "others": b,
    });
    let job: stockgrid::SpotJob = serde_json::from_value(job).ok()?;
    let r = stockgrid::spot(&job);
    Some((r.get("dx")?.as_f64()?, r.get("dy")?.as_f64()?))
}

/// Fenster „Duplizieren“
pub struct DupWin {
    pub open: bool,
    count: f64,
    fill: bool,
    gap: f64,
    margin: f64,
    n: usize,
    linked: bool,
    /// „Danach automatisch verschachteln“ (in der App ab Werk an; bei „Bett voll“ immer an)
    nest: bool,
}

/// Haken „verknüpfte Kopien“ gemerkt wie in der App (DUP_LINKED_KEY in src-ui/cmdw.rs)
const DUP_LINKED_KEY: &str = "cnc_craft_dup_linked";

impl Default for DupWin {
    fn default() -> Self {
        DupWin { open: false, count: 1.0, fill: false, gap: 3.0, margin: 3.0, n: 0, linked: false, nest: true }
    }
}

impl App {
    pub(crate) fn dup_open(&mut self) {
        if self.ed.sel.is_empty() {
            self.log(self.tx.t("dup.selectFirst"));
            return;
        }
        let st = Settings::load();
        let o = nestwin::load(st.get(nestwin::KEY).as_deref());
        let linked = st.get(DUP_LINKED_KEY).as_deref() == Some("1");
        let d = &mut self.a2.dup;
        *d = DupWin { open: true, count: 1.0, fill: false, gap: o.gap, margin: o.margin, n: self.ed.sel.len(), linked, nest: true };
    }

    pub(crate) fn dup_window(&mut self, ctx: &egui::Context) {
        if !self.a2.dup.open {
            return;
        }
        let mut open = true;
        let mut run = false;
        let mut cancel = false;
        let tx = &self.tx;
        let d = &mut self.a2.dup;
        crate::theme::window(tx.t("dup.title")).id(egui::Id::unique("dup-win")).open(&mut open).collapsible(false).resizable(false).default_width(360.0).show(ctx, |ui| {
            ui.label(RichText::new(tx.tv("dup.scope", &[("n", d.n.to_string())])).color(theme::MUTED));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                crate::controls::radio_value(ui, &mut d.fill, false, tx.t("dup.count"));
                // wie dup_sync: bei „Bett voll“ ist die Anzahl gesperrt
                let r = ui.add_enabled(!d.fill, crate::calcnum::dv(egui::DragValue::new(&mut d.count)).range(1.0..=999.0).speed(0.2).max_decimals(0));
                if r.gained_focus() || r.changed() {
                    d.fill = false;
                }
            });
            crate::controls::radio_value(ui, &mut d.fill, true, tx.t("dup.fill"));
            crate::controls::check(ui, &mut d.linked, tx.t("dup.linked")).on_hover_text(tx.t("dup.linkedHint"));
            // „Bett voll“ geht nur mit Verschachteln (dup_sync)
            if d.fill {
                d.nest = true;
            }
            ui.add_enabled(!d.fill, crate::controls::Check::new(&mut d.nest, tx.t("dup.nest")));
            ui.indent("dup-nest-opts", |ui| {
                // ohne Haken blass wie in der App (Deckkraft 0,4), bleibt aber einstellbar
                ui.scope(|ui| {
                    if !d.nest {
                        ui.multiply_opacity(0.4);
                    }
                    ui.horizontal(|ui| {
                        ui.label(tx.t("nest.gap"));
                        ui.add(crate::calcnum::dv(egui::DragValue::new(&mut d.gap)).range(0.0..=1000.0).speed(0.1));
                    });
                    ui.horizontal(|ui| {
                        ui.label(tx.t("nest.margin"));
                        ui.add(crate::calcnum::dv(egui::DragValue::new(&mut d.margin)).range(0.0..=1000.0).speed(0.1));
                    });
                    ui.label(RichText::new(tx.t("dup.nestHint")).small().color(theme::MUTED));
                });
            });
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &tx.t("dup.run"), true, |_| {});
            if c {
                cancel = true;
            }
            if k {
                run = true;
            }
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                run = true;
            }
        });
        if run {
            let d = &self.a2.dup;
            let (fill, count, gap, margin, linked, nest) = (d.fill, jsmath::js_round(d.count).clamp(1.0, 999.0), d.gap, d.margin, d.linked, d.nest || d.fill);
            let st = Settings::load();
            // Einstellungen des Verschachtelns mit Abstand und Rand aus diesem Fenster (gemerkt wie die App, nur im Probestück)
            let o = nestwin::Opts { gap, margin, ..nestwin::load(st.get(nestwin::KEY).as_deref()) };
            let mut keys = vec![(DUP_LINKED_KEY, if linked { "1" } else { "0" }.to_string())];
            if nest {
                keys.push((nestwin::KEY, nestwin::stored(&o)));
            }
            crate::rpanel::store_keys(self, &keys);
            let bed = self.project.bed;
            let mode = self.project.bed_mode(self.project.active).to_string();
            let stock_margin = st.json("cnc_craft_stock_options").and_then(|v| v.get("margin").and_then(Value::as_f64)).filter(|m| m.is_finite() && *m >= 0.0).unwrap_or(2.0);
            let plate = nestwin::plate(&st, &mode, self.project.active);
            self.edit_later_as(self.tx.t("dup.title"), move |s, sel, seed| {
                let clear = |mem: &[&Value]| 2.0 * mem.iter().map(|s| tool_radius(&st, &mode, s)).fold(0.0, f64::max) + stock_margin;
                let env = nestwin::Env { bed, plate, clearance: &clear };
                duplicate_many(s, sel, seed, fill, count, bed, gap, margin, linked, nest.then_some((&o, &env)))
            });
        }
        if !open || run || cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.a2.dup.open = false;
        }
    }

    /// „Auf freie Stelle“
    pub(crate) fn place_free(&mut self) {
        if self.ed.sel.is_empty() {
            self.log(self.tx.t("stock.placeSelectFirst"));
            return;
        }
        let mode = self.project.bed_mode(self.project.active).to_string();
        let (p, sel) = (self.project.clone(), self.ed.sel.clone());
        let label = crate::cmdsearch::label_of(&self.tx.t("stock.placeTip")).0;
        self.work(label, false, move || {
            let spot = free_spot(&Settings::load(), &mode, p.active, p.bed, p.shapes(), &sel);
            Box::new(move |app| {
                // was jetzt gewählt ist, hat vielleicht niemand mehr gemeint
                app.ed.sel = sel;
                app.place_at(spot);
            })
        });
    }

    fn place_at(&mut self, spot: Option<(f64, f64)>) {
        let Some((dx, dy)) = spot else {
            self.log(self.tx.t("stock.placeNoRoom"));
            return;
        };
        let n = self.ed.sel.len();
        self.ed.change(&mut self.project, |s, sel, _| {
            for &i in sel.iter() {
                shapes::translate_shape(&mut s[i], dx, dy);
            }
        });
        self.refresh(false);
        self.log(self.tx.tv("stock.placed", &[("n", n.to_string())]));
    }
}

#[allow(dead_code)]
fn _pt(_: Pt) {}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kennungen und Gruppen werden zu Nummern (die App würfelt sie, das Probestück auch)
    fn norm(list: &[Value]) -> Vec<Value> {
        let mut ids: Vec<String> = Vec::new();
        let mut map = |v: &str| -> String {
            match ids.iter().position(|x| x == v) {
                Some(i) => format!("#{i}"),
                None => {
                    ids.push(v.to_string());
                    format!("#{}", ids.len() - 1)
                }
            }
        };
        list.iter()
            .map(|s| {
                let mut c = s.clone();
                if let Some(o) = c.as_object_mut() {
                    for k in ["id", "groupId"] {
                        if let Some(v) = o.get(k).and_then(Value::as_str).map(String::from) {
                            o.insert(k.into(), map(&v).into());
                        }
                    }
                    if let Some(g) = o.get_mut("gen").and_then(|g| g.as_object_mut()) {
                        if let Some(v) = g.get("id").and_then(Value::as_str).map(String::from) {
                            g.insert("id".into(), map(&v).into());
                        }
                    }
                }
                crate::libdata::js_json(c)
            })
            .collect()
    }

    /// Zwilling: dieselben Kopien und dieselbe Anzahl wie die App (native/tests/dup-fixtures.ts)
    #[test]
    fn duplicate_twins_like_the_app() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/dup-twins.json")).expect("recorded results in native/tests/fixtures");
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 4);
        for c in &cases {
            let name = c["name"].as_str().unwrap();
            let mut shapes_: Vec<Value> = c["shapes"].as_array().unwrap().clone();
            let sel_idx: Sel = c["sel"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as usize).collect();
            let bed = [c["bed"][0].as_f64().unwrap(), c["bed"][1].as_f64().unwrap()];
            let (fill, count, gap, margin) = (c["fill"].as_bool().unwrap(), c["count"].as_f64().unwrap(), c["gap"].as_f64().unwrap(), c["margin"].as_f64().unwrap());
            let src: Vec<Value> = sel_idx.iter().map(|&i| shapes_[i].clone()).collect();
            if fill {
                assert_eq!(fill_count(&src, bed, gap, margin), c["want"].as_f64().unwrap(), "{name}: want");
            }
            let mut sel = sel_idx.clone();
            let mut seed = 99;
            let msgs = duplicate_many(&mut shapes_, &mut sel, &mut seed, fill, count, bed, gap, margin, false, None);
            let want_all: Vec<Value> = c["after"].as_array().unwrap().clone();
            assert_eq!(norm(&shapes_), norm(&want_all), "{name}: shapes");
            let want_sel: Vec<usize> = c["selAfter"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as usize).collect();
            assert_eq!(sel.iter().copied().collect::<Vec<_>>(), want_sel, "{name}: selection");
            let tx = crate::texts::Texts::new("en");
            assert_eq!(tx.tv(&msgs[0].key, &msgs[0].vars), c["log"].as_str().unwrap(), "{name}: log");
        }
    }

    /// Duplizieren mit Verschachteln (duplicate_many mit nest): Kopien liegen erst auf dem Original, werden je Satz
    /// verschachtelt; was nicht mehr passt, fliegt wieder raus (Originale bleiben), Meldung wie die App
    #[test]
    fn duplicate_with_nesting_like_the_app() {
        let mut seed = 3u64;
        let r = |seed: &mut u64, x: f64, y: f64, w: f64, h: f64| crate::edit::polyline(seed, &shapes::make_rect_points(x * MM_TO_PX, y * MM_TO_PX, (x + w) * MM_TO_PX, (y + h) * MM_TO_PX, 0.0), true, "outside");
        let no_clear = |_: &[&Value]| 2.0;
        let o = nestwin::Opts { gap: 4.0, margin: 5.0, rotate: "none".into(), ..nestwin::Opts::default() };
        let env = nestwin::Env { bed: [200.0, 150.0], plate: None, clearance: &no_clear };
        // drei Kopien eines Teils aus zwei Formen (Ring mit Loch): alle passen
        let mut list = vec![r(&mut seed, 60.0, 60.0, 40.0, 30.0), r(&mut seed, 70.0, 70.0, 10.0, 10.0)];
        let mut sel: Sel = [0, 1].into();
        let msgs = duplicate_many(&mut list, &mut sel, &mut seed, false, 3.0, [200.0, 150.0], 4.0, 5.0, false, Some((&o, &env)));
        assert_eq!(list.len(), 8);
        assert_eq!(sel.len(), 8);
        assert_eq!(msgs[0].key, "dup.done");
        // jedes Loch bleibt in seinem Teil (Sätze getrennt), die Teile überlappen nicht
        let outer: Vec<shapes::Bounds> = (0..4).map(|k| shapes::shape_bounds(&list[if k == 0 { 0 } else { 2 * k }]).unwrap()).collect();
        for k in 0..4 {
            let hole = shapes::shape_bounds(&list[if k == 0 { 1 } else { 2 * k + 1 }]).unwrap();
            let b = &outer[k];
            assert!(hole.min_x > b.min_x && hole.max_x < b.max_x && hole.min_y > b.min_y && hole.max_y < b.max_y, "set {k}");
            for c in outer.iter().skip(k + 1) {
                let dx = (c.min_x - b.max_x).max(b.min_x - c.max_x);
                let dy = (c.min_y - b.max_y).max(b.min_y - c.max_y);
                assert!(dx.max(dy) >= 4.0 * MM_TO_PX - 1e-6);
            }
        }
        // zu viele: nur ein Teil von 90 × 60 mm passt außer dem Original ins Bett → Rest entfernt, „nur n von want“
        let mut list = vec![r(&mut seed, 0.0, 0.0, 90.0, 60.0)];
        let mut sel: Sel = [0].into();
        let msgs = duplicate_many(&mut list, &mut sel, &mut seed, false, 6.0, [200.0, 150.0], 4.0, 5.0, false, Some((&o, &env)));
        let kept = list.len() - 1;
        assert!(kept < 6 && kept >= 1, "{kept}");
        assert_eq!(sel.len(), list.len());
        assert_eq!(msgs[0].key, "dup.partial");
        let tx = crate::texts::Texts::new("en");
        assert_eq!(tx.tv(&msgs[0].key, &msgs[0].vars), tx.tv("dup.partial", &[("n", kept.to_string()), ("want", "6".into())]));
        // Bett voll: verschachtelt immer, Meldung „voll“ mit der Zahl, die wirklich liegt
        let mut list = vec![r(&mut seed, 0.0, 0.0, 30.0, 30.0)];
        let mut sel: Sel = [0].into();
        let msgs = duplicate_many(&mut list, &mut sel, &mut seed, true, 1.0, [200.0, 150.0], 4.0, 5.0, false, Some((&o, &env)));
        assert_eq!(msgs[0].key, "dup.full");
        assert_eq!(msgs[0].vars[0].1, (list.len() - 1).to_string());
    }

    #[test]
    fn reorder_and_once() {
        let mk = |id: &str| json!({ "id": id, "type": "circle", "x": 0, "y": 0, "w": 2, "h": 2 });
        let mut s = vec![mk("a"), mk("b"), mk("c")];
        let mut sel: Sel = [0].into();
        reorder(&mut s, &mut sel, true);
        assert_eq!(s.iter().map(|v| v["id"].as_str().unwrap()).collect::<Vec<_>>(), ["b", "c", "a"]);
        assert_eq!(sel, [2].into());
        reorder(&mut s, &mut sel, false);
        assert_eq!(s[0]["id"], "a");
        assert_eq!(sel, [0].into());
        let mut seed = 5;
        let m = duplicate_once(&mut s, &mut sel, &mut seed);
        assert_eq!(s.len(), 4);
        assert_eq!(sel, [3].into());
        assert_eq!(s[3]["x"], json!(10.0));
        assert_eq!(s[3]["y"], json!(-10.0));
        assert_eq!(m[0].key, "edit.pasted");
    }

    #[test]
    fn free_spot_moves_into_the_plate() {
        let st = Settings::from_map(Default::default());
        let s = vec![json!({ "id": "a", "type": "circle", "x": -200, "y": -200, "w": 20, "h": 20, "rotation": 0 })];
        let sel: Sel = [0].into();
        let (dx, dy) = free_spot(&st, "mill", 0, [300.0, 200.0], &s, &sel).expect("room");
        let (x, y) = (-200.0 + dx, -200.0 + dy);
        assert!(x >= 20.0 && y >= 20.0 && x < 600.0 && y < 400.0, "{x} {y}");
    }
}
