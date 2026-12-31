//! MATERIALANSICHT IM PROBESTÜCK – wie src/materialView.ts (Auswahl in der Werkzeugleiste, `opt-material`) und die
//! Materialansicht der 2D-Ansicht (view2dRust.ts → View2d in src-ui/lib.rs, draw_material_bed in src-ui/images.rs):
//! - das Bett bekommt die Oberfläche des Materials als Kachel im echten Maßstab (512 × 512 Punkte = 200 mm, matlook.rs),
//!   statt Raster, Kamerabild, Bett-Rand und Lineal; dazu eine dunkle Plattenkante,
//! - Laser: Füll-Ebenen = Fläche in Brandfarbe (eigene Leistung des Testrasters: je mehr, desto dunkler), Linien-Ebenen =
//!   Linie in Brandfarbe, starke Linien (ab 70 %) = Schnittfuge; Fräse: Tasche = Farbe darunter (Kern), sonst Fuge;
//!   Plasma: alles Schnitt. Fuge auf dunklem Material hell, sonst fast schwarz. Bilder in Brandfarbe (imgview.rs).
//! - keine Fräserbreite, Haltestege und Sperrzonen-Farben (die App zeigt dann nur Oberfläche und Formen).
//! Gewählt wird mit derselben Kennung wie in der App (`cnc_craft_material_view`, "off" = normale Ansicht); gemerkt wird sie
//! in der Datei des Probestücks (natstore.rs). Nur Anzeige – am G-Code ändert sich nichts.
use crate::project::{Seg, MM_TO_PX};
use crate::shapes::shape_to_paths;
use eframe::egui;
use serde_json::Value;

/// Schlüssel wie in der App (localStorage)
pub const KEY: &str = "cnc_craft_material_view";
/// eine Kachel = 200 mm (in Welt-Pixeln)
pub const TILE_WORLD: f64 = 200.0 * MM_TO_PX;
/// Gruppen der Auswahl-Liste (MATERIAL_GROUPS)
pub const GROUPS: [&str; 4] = ["wood", "plastic", "metal", "other"];

/// Material aus der Tabelle (core/src/mattable.rs)
#[derive(Clone, Debug, PartialEq)]
pub struct Mat {
    /// Nummer in der Liste (= Kachel von matlook.rs)
    pub index: usize,
    pub id: String,
    pub group: String,
    pub kind: String,
    pub base: [f64; 3],
    pub burn: [f64; 3],
    pub core: Option<[f64; 3]>,
}

fn rgb_of(m: &Value, k: &str) -> Option<[f64; 3]> {
    let a = m.get(k)?.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}

/// alle Materialien in der Reihenfolge der Liste
pub fn all() -> Vec<Mat> {
    let t = crate::mattable::table();
    t.as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(index, m)| Mat {
            index,
            id: m["id"].as_str().unwrap_or("").into(),
            group: m["group"].as_str().unwrap_or("").into(),
            kind: m["kind"].as_str().unwrap_or("").into(),
            base: rgb_of(m, "base").unwrap_or([200.0; 3]),
            burn: rgb_of(m, "burn").unwrap_or([60.0, 40.0, 30.0]),
            core: rgb_of(m, "core"),
        })
        .collect()
}

/// Material nach Kennung ("off" oder unbekannt = keins, wie materialView())
pub fn by_id(id: &str) -> Option<Mat> {
    all().into_iter().find(|m| m.id == id)
}

/// gemerkte Wahl (fehlt = "off")
pub fn load(get: Option<String>) -> String {
    get.filter(|s| !s.is_empty()).unwrap_or_else(|| "off".into())
}

/// Farbe wie `rgba(r,g,b,a)` der App (Deckung × 255 gerundet)
pub fn rgba(c: [f64; 3], a: f64) -> [u8; 4] {
    let b = |v: f64| v.round().clamp(0.0, 255.0) as u8;
    [b(c[0]), b(c[1]), b(c[2]), b(a * 255.0)]
}

/// Schnittfuge: auf dunklem Material (Helligkeit < 90) hell, sonst fast schwarz
pub fn gap(m: &Mat) -> [u8; 4] {
    let lum = 0.299 * m.base[0] + 0.587 * m.base[1] + 0.114 * m.base[2];
    if lum < 90.0 {
        rgba([255.0; 3], 0.55)
    } else {
        rgba([8.0, 6.0, 5.0], 0.9)
    }
}

/// Aussehen einer Form (materialLook): Linie (Farbe, Breite in Welt-Pixeln, Mindestbreite in Punkten; Breite 0 = keine
/// Kontur) und Füllung (Gruppe, Farbe)
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub stroke: [u8; 4],
    pub w: f32,
    pub min: f32,
    pub fill: Option<(String, [u8; 4])>,
}

fn num(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(0.0)
}

/// Ebene der Form mit ihren eigenen Werten (effectiveLayer)
fn effective(layers: &[Value], active: Option<usize>, s: &Value) -> Option<Value> {
    let l = crate::costwin::layer_for(layers, active, s)?;
    match s.get("laserOverride").filter(|o| o.is_object()) {
        Some(o) => Some(crate::layercuts::effective_layer(l, Some(o))),
        None => Some(l.clone()),
    }
}

/// materialLook in materialView.ts; `mode` = Maschinen-Art des Bettes
pub fn look(s: &Value, mode: &str, layers: &[Value], active: Option<usize>, m: &Mat) -> Look {
    let (laser, plasma) = (mode == "laser", mode == "plasma");
    let gap = gap(m);
    if s.get("type").and_then(Value::as_str) == Some("image") {
        return Look { stroke: gap, w: 0.0, min: 0.0, fill: None };
    }
    let l = if laser { effective(layers, active, s) } else { None };
    let lmode = l.as_ref().and_then(|l| l.get("mode")).and_then(Value::as_str).unwrap_or("");
    let has_fill = lmode == "fill" || lmode == "fill+line";
    let mut fill = None;
    if laser {
        if let (Some(l), true) = (&l, has_fill) {
            let own = s.get("laserOverride").is_some_and(|o| !o.is_null() && o != &Value::Bool(false));
            let a = if own { 0.15 + 0.8 * num(l.get("power")) / 100.0 } else { 0.88 };
            let id = l.get("id").map(|v| v.as_str().map(String::from).unwrap_or_else(|| v.to_string())).unwrap_or_default();
            fill = Some((format!("L:{id}"), rgba(m.burn, a)));
        }
    } else if !plasma && s.get("millingMode").and_then(Value::as_str) == Some("pocket") {
        fill = Some(("P".into(), m.core.map(|c| rgba(c, 0.92)).unwrap_or([0, 0, 0, 89])));
    }
    if l.is_some() && lmode == "fill" {
        return Look { stroke: gap, w: 0.0, min: 0.0, fill };
    }
    let cut = plasma || !laser || l.as_ref().is_none_or(|l| num(l.get("power")) >= 70.0);
    let w = (0.15 * MM_TO_PX) as f32;
    if cut {
        Look { stroke: gap, w: w * 1.2, min: 1.4, fill }
    } else {
        Look { stroke: rgba(m.burn, 0.95), w, min: 1.0, fill }
    }
}

/// eine Füllung: Dreiecke (je drei Punkte, Welt-Pixel) in einer Farbe
#[derive(Clone, Debug, PartialEq)]
pub struct Fill {
    pub tris: Vec<[f32; 2]>,
    pub rgba: [u8; 4],
}

fn inside(p: [f64; 2], ring: &[[f64; 2]]) -> bool {
    let mut c = false;
    let n = ring.len();
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (ring[i], ring[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
        j = i;
    }
    c
}

fn area(r: &[[f64; 2]]) -> f64 {
    let n = r.len();
    (0..n).map(|i| r[i][0] * r[(i + 1) % n][1] - r[(i + 1) % n][0] * r[i][1]).sum::<f64>().abs() / 2.0
}

/// Fläche nach Gerade/Ungerade wie ctx.fill("evenodd") für Ringe, die sich nicht schneiden: Tiefe = wie viele andere Ringe
/// einen Ring umschließen; gerade Tiefe = Fläche, ungerade = Loch im nächstgrößeren umschließenden Ring
pub fn even_odd_tris(rings: &[Vec<[f64; 2]>]) -> Vec<[f32; 2]> {
    let rings: Vec<&Vec<[f64; 2]>> = rings.iter().filter(|r| r.len() >= 3).collect();
    let n = rings.len();
    // je Ring: wer ihn umschließt
    let parents: Vec<Vec<usize>> = (0..n).map(|i| (0..n).filter(|&j| j != i && inside(rings[i][0], rings[j])).collect()).collect();
    let areas: Vec<f64> = rings.iter().map(|r| area(r)).collect();
    let mut holes: Vec<Vec<usize>> = vec![Vec::new(); n];
    for i in 0..n {
        if parents[i].len() % 2 == 1 {
            // Loch: gehört zum kleinsten umschließenden Ring
            if let Some(&o) = parents[i].iter().filter(|&&j| parents[j].len() == parents[i].len() - 1).min_by(|&&a, &&b| areas[a].total_cmp(&areas[b])) {
                holes[o].push(i);
            }
        }
    }
    let mut out = Vec::new();
    for i in (0..n).filter(|&i| parents[i].len() % 2 == 0) {
        let mut data: Vec<f64> = rings[i].iter().flatten().copied().collect();
        let mut starts = Vec::new();
        for &h in &holes[i] {
            starts.push(data.len() / 2);
            data.extend(rings[h].iter().flatten());
        }
        for k in crate::earcut::earcut(&data, &starts, 2) {
            out.push([data[2 * k] as f32, data[2 * k + 1] as f32]);
        }
    }
    out
}

/// die ganze Zeichnung im Material-Aussehen: Linien mit Breite und die Füllungen je Gruppe (Reihenfolge wie die App)
#[derive(Default)]
pub struct Built {
    pub segs: Vec<Seg>,
    pub widths: Vec<[f32; 2]>,
    pub fills: Vec<Fill>,
}

pub fn build(shapes: &[Value], mode: &str, layers: &[Value], active: Option<usize>, m: &Mat) -> Built {
    let mut b = Built::default();
    let mut groups: Vec<(String, [u8; 4], Vec<Vec<[f64; 2]>>)> = Vec::new();
    for s in shapes.iter().filter(|s| !crate::laserview::unseen(s)) {
        // Fräsen + Laser: was der Laser macht, sieht in beiden Schritten gelasert aus
        let lk = look(s, if crate::laserstep::flag(s) { "laser" } else { mode }, layers, active, m);
        if lk.w <= 0.0 && lk.fill.is_none() {
            continue;
        }
        let paths = shape_to_paths(s);
        if let Some((key, col)) = &lk.fill {
            let i = match groups.iter().position(|g| &g.0 == key) {
                Some(i) => i,
                None => {
                    // Farbe der Gruppe: die der ersten Form (wie fills.get(key)[0])
                    groups.push((key.clone(), *col, Vec::new()));
                    groups.len() - 1
                }
            };
            for p in &paths {
                let r: Vec<[f64; 2]> = p.pts.iter().filter(|q| q.x.is_finite() && q.y.is_finite()).map(|q| [q.x, q.y]).collect();
                groups[i].2.push(r);
            }
        }
        if lk.w > 0.0 {
            for p in &paths {
                let pts: Vec<[f32; 2]> = p.pts.iter().filter(|q| q.x.is_finite() && q.y.is_finite()).map(|q| [q.x as f32, q.y as f32]).collect();
                let mut push = |a: [f32; 2], c: [f32; 2]| {
                    b.segs.push(Seg { a, b: c, rgba: lk.stroke });
                    b.widths.push([lk.w, lk.min]);
                };
                for w in pts.windows(2) {
                    push(w[0], w[1]);
                }
                if p.closed && pts.len() > 2 {
                    push(pts[pts.len() - 1], pts[0]);
                }
            }
        }
    }
    b.fills = groups.into_iter().map(|(_, rgba, rings)| Fill { tris: even_odd_tris(&rings), rgba }).filter(|f| !f.tris.is_empty()).collect();
    b
}

/// Oberflächen-Kachel als Texturen (Stufen je halbe Größe – egui-wgpu kennt keine Mipmaps), einmal je Material
#[derive(Default)]
pub struct Tiles {
    id: String,
    tex: Vec<egui::TextureHandle>,
}

impl Tiles {
    pub fn levels(&mut self, ctx: &egui::Context, m: &Mat) -> Vec<(egui::TextureId, usize)> {
        if self.id != m.id || self.tex.is_empty() {
            // gleiche Maserung wie in 3D; der vierte Wert ist dort die Höhe, hier deckend
            let side = crate::mattex::SIDE / 2;
            let mut px = crate::mattex::tile(&m.id, &m.kind, m.base, side);
            px.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
            let opt = egui::TextureOptions { wrap_mode: egui::TextureWrapMode::Repeat, ..egui::TextureOptions::LINEAR };
            let mut all = vec![(side, px.clone())];
            all.extend(crate::matlook::mips(&px, side));
            self.tex = all
                .into_iter()
                .enumerate()
                .map(|(i, (s, p))| ctx.load_texture(format!("mat-{}-{i}", m.id), egui::ColorImage::from_rgba_unmultiplied([s, s], &p), opt))
                .collect();
            self.id = m.id.clone();
        }
        self.tex.iter().map(|t| (t.id(), t.resolution()[0])).collect()
    }
}

// ------------------------------------------------------------------ im Programm

impl crate::App {
    /// gewähltes Material (None = normale Ansicht)
    pub(crate) fn mat_now(&self) -> Option<&Mat> {
        self.a2.mat_view.as_ref()
    }

    /// Material wählen ("off" = normale Ansicht), merken und neu zeichnen
    pub(crate) fn mat_set(&mut self, id: &str) {
        self.a2.mat_view = by_id(id);
        let mut st = crate::natstore::Store::load();
        st.set(KEY, if self.a2.mat_view.is_some() { id.to_string() } else { "off".into() });
        if let Err(e) = st.save() {
            self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
        }
        self.refresh(false);
    }

    /// Zeichnung im Material-Aussehen (None = normale Ansicht)
    pub(crate) fn mat_build(&self) -> Option<Built> {
        let m = self.mat_now()?;
        let mode = self.project.machine_mode(self.project.active);
        let (layers, active) = if mode == "laser" || self.project.shapes().iter().any(crate::laserstep::flag) {
            let st = crate::settings::Settings::load();
            let lib = crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.libraries();
            (lib.layers, lib.layer)
        } else {
            (Vec::new(), None)
        };
        Some(build(self.project.shapes(), mode, &layers, active, m))
    }

    /// vor jedem Bild: Kachel und Brandfarbe der Bilder
    pub(crate) fn mat_frame(&mut self, ctx: &egui::Context) {
        match self.a2.mat_view.clone() {
            Some(m) => {
                self.view.mat_tiles = self.a2.mat_tiles.levels(ctx, &m);
                self.imgs.tint = Some(m.burn);
            }
            None => {
                self.view.mat_tiles.clear();
                self.imgs.tint = None;
            }
        }
    }

    /// Breite der Auswahl (wie ein select: so breit wie der längste Eintrag, höchstens 118)
    pub(crate) fn mat_select_w(&self, ui: &egui::Ui, font: egui::FontId) -> f32 {
        let mut names = vec![self.tx.t("mat3d.off")];
        names.extend(all().iter().map(|m| self.tx.t(&format!("mat3d.{}", m.id))));
        let w = names.iter().map(|n| crate::shell::text_w(ui, n, font.clone())).fold(0.0, f32::max);
        (w + 6.0 + 18.0).min(118.0)
    }

    /// Auswahlfeld „Materialansicht“ in der Werkzeugleiste (Symbol + Liste nach Gruppen)
    pub(crate) fn mat_select(&mut self, ui: &mut egui::Ui, icon: egui::Rect, r: egui::Rect, size: f32) {
        let cur = self.mat_now().map(|m| m.id.clone()).unwrap_or_else(|| "off".into());
        let text = self.tx.t(&format!("mat3d.{cur}"));
        let resp = ui.allocate_rect(icon.union(r), egui::Sense::click());
        crate::controls::select_box(ui, r, &text, size, resp.hovered(), true);
        let resp = resp.on_hover_text(self.tx.t("tip.material"));
        let mut pick = None;
        egui::Popup::menu(&resp).align(egui::RectAlign::BOTTOM_START).gap(4.0).frame(crate::shell::fly_frame()).show(|ui| {
            ui.set_min_width(r.width().max(170.0));
            egui::ScrollArea::vertical().max_height(440.0).show(ui, |ui| {
                if ui.selectable_label(cur == "off", self.tx.t("mat3d.off")).clicked() {
                    pick = Some("off".to_string());
                }
                let list = all();
                for g in GROUPS {
                    ui.add_space(2.0);
                    ui.label(egui::RichText::new(self.tx.t(&format!("mat3d.g.{g}"))).color(crate::theme::MUTED).strong().size(10.4));
                    for m in list.iter().filter(|m| m.group == g) {
                        let label = format!("  {}", self.tx.t(&format!("mat3d.{}", m.id)));
                        if ui.selectable_label(cur == m.id, label).clicked() {
                            pick = Some(m.id.clone());
                        }
                    }
                }
            });
        });
        if let Some(id) = pick {
            if id != cur {
                self.mat_set(&id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn mat(id: &str) -> Mat {
        by_id(id).unwrap()
    }

    #[test]
    fn table_has_every_group_and_the_app_texts() {
        let l = all();
        assert!(l.len() > 20);
        for g in GROUPS {
            assert!(l.iter().any(|m| m.group == g), "{g}");
        }
        assert!(l.iter().all(|m| GROUPS.contains(&m.group.as_str())));
        let de: Value = serde_json::from_str(include_str!("../../src/i18n/lang/de.json")).unwrap();
        for m in &l {
            assert!(de.get(format!("mat3d.{}", m.id)).is_some(), "{}", m.id);
        }
        assert!(by_id("off").is_none() && by_id("gibt-es-nicht").is_none());
        assert_eq!((load(None), load(Some(String::new())), load(Some("birch".into()))), ("off".to_string(), "off".to_string(), "birch".to_string()));
    }

    #[test]
    fn colors_like_the_canvas_strings() {
        assert_eq!(rgba([10.0, 20.0, 30.0], 0.88), [10, 20, 30, 224]);
        // helles Holz: dunkle Fuge; Acryl schwarz: helle Fuge
        assert_eq!(gap(&mat("birch")), [8, 6, 5, 230]);
        assert_eq!(gap(&mat("acrylBlack")), [255, 255, 255, 140]);
    }

    #[test]
    fn laser_lines_fills_and_cuts_like_material_look() {
        let m = mat("birch");
        let layers = vec![
            json!({"id": "f", "mode": "fill", "power": 40}),
            json!({"id": "a", "mode": "line", "power": 40}),
            json!({"id": "b", "mode": "line", "power": 90}),
            json!({"id": "c", "mode": "fill+line", "power": 20}),
        ];
        let s = |id: &str| json!({"type": "rect", "x": 0, "y": 0, "w": 10, "h": 10, "laserLayerId": id});
        // reine Füll-Ebene: keine Kontur, Fläche in Brandfarbe 0,88
        let f = look(&s("f"), "laser", &layers, None, &m);
        assert_eq!((f.w, f.fill.clone()), (0.0, Some(("L:f".into(), rgba(m.burn, 0.88)))));
        // schwache Linie: gravieren (Brandfarbe, 0,3 Welt-Pixel, mindestens 1 Punkt)
        let a = look(&s("a"), "laser", &layers, None, &m);
        assert_eq!((a.stroke, a.w, a.min, a.fill), (rgba(m.burn, 0.95), 0.3, 1.0, None));
        // starke Linie: Schnittfuge
        let b = look(&s("b"), "laser", &layers, None, &m);
        assert_eq!((b.stroke, b.min), (gap(&m), 1.4));
        assert!((b.w - 0.36).abs() < 1e-6);
        // Füllen + Linie: Fläche und gravierte Kontur
        let c = look(&s("c"), "laser", &layers, None, &m);
        assert_eq!((c.fill.map(|f| f.0), c.w), (Some("L:c".into()), 0.3));
        // eigene Leistung (Testraster): Deckung 0,15 + 0,8 × Leistung
        let mut o = s("f");
        o["laserOverride"] = json!({"power": 50});
        let ov = look(&o, "laser", &layers, None, &m);
        assert_eq!(ov.fill.unwrap().1[3], (0.55f64 * 255.0).round() as u8);
        // ohne Ebene: Schnitt; Bild: nichts
        assert_eq!(look(&s("x"), "laser", &[], None, &m).stroke, gap(&m));
        assert_eq!(look(&json!({"type": "image"}), "laser", &layers, None, &m).w, 0.0);
    }

    #[test]
    fn mill_pockets_show_the_core_and_plasma_cuts_everything() {
        let anod = mat("anodized");
        let pocket = json!({"type": "rect", "x": 0, "y": 0, "w": 10, "h": 10, "millingMode": "pocket"});
        let l = look(&pocket, "mill", &[], None, &anod);
        assert_eq!(l.fill, Some(("P".into(), rgba(anod.core.unwrap(), 0.92))));
        assert_eq!(l.stroke, gap(&anod));
        let birch = mat("birch");
        assert_eq!(look(&pocket, "mill", &[], None, &birch).fill.unwrap().1, [0, 0, 0, 89]);
        assert_eq!(look(&pocket, "plasma", &[], None, &birch).fill, None);
        let out = json!({"type": "rect", "x": 0, "y": 0, "w": 10, "h": 10, "millingMode": "outside"});
        assert_eq!(look(&out, "mill", &[], None, &birch).fill, None);
    }

    #[test]
    fn even_odd_leaves_holes_free() {
        let sq = |c: f64, h: f64| vec![[c - h, c - h], [c + h, c - h], [c + h, c + h], [c - h, c + h]];
        let tri_area = |t: &[[f32; 2]]| -> f64 {
            t.chunks(3).map(|q| ((q[1][0] - q[0][0]) as f64 * (q[2][1] - q[0][1]) as f64 - (q[2][0] - q[0][0]) as f64 * (q[1][1] - q[0][1]) as f64).abs() / 2.0).sum()
        };
        // Ring 20 × 20 mit Loch 10 × 10 und darin eine Insel 4 × 4: 400 − 100 + 16
        let t = even_odd_tris(&[sq(50.0, 10.0), sq(50.0, 5.0), sq(50.0, 2.0)]);
        assert!((tri_area(&t) - 316.0).abs() < 1e-6);
        // zwei getrennte Flächen
        let t = even_odd_tris(&[sq(0.0, 1.0), sq(10.0, 1.0)]);
        assert!((tri_area(&t) - 8.0).abs() < 1e-6);
        assert!(even_odd_tris(&[vec![[0.0, 0.0], [1.0, 1.0]]]).is_empty());
    }

    #[test]
    fn build_groups_fills_and_widths() {
        let m = mat("birch");
        let layers = vec![json!({"id": "f", "mode": "fill", "power": 40}), json!({"id": "a", "mode": "line", "power": 40})];
        let shapes = vec![
            json!({"id": "1", "type": "rect", "x": 0, "y": 0, "w": 20, "h": 20, "laserLayerId": "f"}),
            json!({"id": "2", "type": "rect", "x": 5, "y": 5, "w": 10, "h": 10, "laserLayerId": "f"}),
            json!({"id": "3", "type": "rect", "x": 40, "y": 0, "w": 10, "h": 10, "laserLayerId": "a"}),
            json!({"id": "4", "type": "rect", "x": 40, "y": 0, "w": 10, "h": 10, "laserLayerId": "a", "side": "back"}),
        ];
        let b = build(&shapes, "laser", &layers, None, &m);
        // eine Füll-Gruppe (zwei Formen, das innere Quadrat ist ein Loch), Linien nur von Form 3
        assert_eq!(b.fills.len(), 1);
        assert_eq!(b.segs.len(), b.widths.len());
        assert!(!b.segs.is_empty() && b.segs.iter().all(|s| s.rgba == rgba(m.burn, 0.95)));
        assert!(b.widths.iter().all(|w| *w == [0.3, 1.0]));
    }
}
