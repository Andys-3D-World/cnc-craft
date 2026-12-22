//! GEMERKTE WERTE DER BEARBEITEN-FENSTER: dieselben Schlüssel und Texte wie im localStorage der App (src-ui/cmdw.rs,
//! edtools.rs, edtools2.rs, fixw.rs, healh.rs, keeph.rs). Gelesen wird beim Öffnen eines Fensters, geschrieben beim
//! Übernehmen – nur in die eigene Datei des Probestücks (natstore.rs). Felder, die es hier nicht gibt (z. B. `linked` bei
//! der Anordnung), bleiben im gespeicherten Text stehen.
use crate::editcmd2::{StbOpts, TileOpts};
use crate::editwin::EdWin;
use crate::jsmath::js_num;
use crate::settings::Settings;
use crate::App;
use serde_json::{json, Map, Value};

/// Fenster → Schlüssel
pub const KEYS: &[(&str, &str)] = &[
    ("simplify", "cnc_craft_simplify_tol"),
    ("dedupe", "cnc_craft_dedupe_tol"),
    ("fillet", "cnc_craft_fillet"),
    ("dogbone", "cnc_craft_dogbone"),
    ("thickness", "cnc_craft_thickness"),
    ("array", "cnc_craft_array"),
    ("copiesOnPath", "cnc_craft_path_copies"),
    ("patternFill", "cnc_craft_pattern"),
    ("perforate", "cnc_craft_perforate"),
    ("stencilBridge", "cnc_craft_stencil"),
    ("tiles", "cnc_craft_tiles"),
    ("textInShape", "cnc_craft_text_fill"),
    ("warp", "cnc_craft_warp"),
    ("heal", "cnc_craft_heal_tol"),
    ("keepOut", "cnc_craft_keepout_defaults"),
];

fn key_of(name: &str) -> Option<&'static str> {
    KEYS.iter().find(|(n, _)| *n == name).map(|(_, k)| *k)
}

/// Zahl im Text nur übernehmen, wenn sie eine ist und im Bereich liegt
fn put(v: &Value, k: &str, to: &mut f64, min: f64, max: f64) {
    if let Some(x) = v[k].as_f64().filter(|x| x.is_finite() && *x >= min && *x <= max) {
        *to = x;
    }
}
fn put_b(v: &Value, k: &str, to: &mut bool) {
    if let Some(x) = v[k].as_bool() {
        *to = x;
    }
}
fn put_s(v: &Value, k: &str, to: &mut String, of: &[&str]) {
    if let Some(x) = v[k].as_str().filter(|x| of.contains(x)) {
        *to = x.to_string();
    }
}

/// gemerkte Werte eines Fensters einsetzen (fehlt der Schlüssel: alles bleibt, wie es ist)
pub fn recall(w: &mut EdWin, name: &str, st: &Settings, bed: [f64; 2]) {
    let Some(key) = key_of(name) else { return };
    let tol = |cur: f64, min: f64, max: f64| st.get(key).and_then(|s| s.trim().parse::<f64>().ok()).filter(|v| *v >= min && *v <= max).unwrap_or(cur);
    let v = st.json(key).unwrap_or(Value::Null);
    match name {
        "simplify" => w.simplify_tol = tol(w.simplify_tol, 0.001, 10.0),
        "dedupe" => w.dedupe_tol = tol(w.dedupe_tol, 0.001, 5.0),
        "heal" => w.more.heal_tol = tol(w.more.heal_tol, crate::editcmd2::HEAL_MIN, crate::editcmd2::HEAL_MAX),
        "fillet" => {
            put(&v, "r", &mut w.fil_r, 0.01, 1000.0);
            if let Some(c) = v["chamfer"].as_bool() {
                w.fil_kind = if c { "Chamfer" } else { "Round" }.into();
            }
        }
        "dogbone" => {
            put_s(&v, "kind", &mut w.bone.kind, &["dogbone", "tbone"]);
            put_s(&v, "tside", &mut w.bone.tside, &["long", "short"]);
            put(&v, "extra", &mut w.bone.extra, 0.0, 5.0);
            put(&v, "maxAngle", &mut w.bone.max_angle, 0.0, 180.0);
            put(&v, "minEdge", &mut w.bone.min_edge, 0.0, 100.0);
        }
        "thickness" => {
            let t = &mut w.thick;
            put(&v, "from", &mut t.from, 0.0, 100.0);
            put(&v, "to", &mut t.to, 0.0, 100.0);
            put(&v, "tol", &mut t.tol, 0.0, 10.0);
            put(&v, "scale", &mut t.scale, 1.0, 1000.0);
            put(&v, "kerf", &mut t.kerf, 0.0, 5.0);
            put_b(&v, "slots", &mut t.slots);
            put_b(&v, "tabs", &mut t.tabs);
            put_b(&v, "holes", &mut t.holes);
        }
        "array" => {
            let a = &mut w.arr;
            put_s(&v, "kind", &mut a.kind, &["grid", "brick", "honey", "polar"]);
            put_s(&v, "spacing", &mut a.spacing, &["gap", "pitch"]);
            put(&v, "cols", &mut a.cols, 1.0, 500.0);
            put(&v, "rows", &mut a.rows, 1.0, 500.0);
            put(&v, "gapX", &mut a.gap_x, -1000.0, 1000.0);
            put(&v, "gapY", &mut a.gap_y, -1000.0, 1000.0);
            put(&v, "count", &mut a.count, 1.0, crate::editcmd::MAX_SETS);
            put(&v, "total", &mut a.total, -360.0, 360.0);
            put_b(&v, "rotate", &mut a.rotate);
            put_b(&v, "live", &mut w.arr_live);
        }
        "copiesOnPath" => {
            put(&v, "count", &mut w.pc.0, 1.0, crate::editcmd::MAX_SETS);
            put_b(&v, "rotate", &mut w.pc.1);
            put_b(&v, "remove", &mut w.pc.2);
            put_b(&v, "live", &mut w.pc_live);
        }
        "patternFill" => {
            put(&v, "gapX", &mut w.pat.0, 0.0, 1000.0);
            put(&v, "gapY", &mut w.pat.1, 0.0, 1000.0);
            put_b(&v, "brick", &mut w.pat.2);
            put_b(&v, "clip", &mut w.pat.3);
        }
        "perforate" => {
            put(&v, "cut", &mut w.perf.0, 0.1, 1000.0);
            put(&v, "gap", &mut w.perf.1, 0.05, 1000.0);
        }
        "stencilBridge" => {
            let o: &mut StbOpts = &mut w.more.stb_o;
            put(&v, "width", &mut o.width, 0.1, 100.0);
            put(&v, "count", &mut o.count, 1.0, 4.0);
            put_b(&v, "auto", &mut o.auto);
            put(&v, "angle", &mut o.angle, -360.0, 360.0);
        }
        "textInShape" => {
            let o = &mut w.more.tf_o;
            put_b(&v, "auto", &mut o.auto);
            put_b(&v, "repeat", &mut o.repeat);
            put(&v, "margin", &mut o.margin, 0.0, 1000.0);
            put(&v, "spacing", &mut o.spacing, 50.0, 1000.0);
            put_s(&v, "align", &mut o.align, &crate::textfill::ALIGNS);
        }
        "warp" => w.more.wp_o = w.more.wp_o.clone().read(&v),
        "tiles" => {
            let mut o = w.more.tile.clone().unwrap_or(TileOpts { w: bed[0], h: bed[1], beds: true, marks: true });
            put(&v, "w", &mut o.w, 5.0, 100000.0);
            put(&v, "h", &mut o.h, 5.0, 100000.0);
            put_b(&v, "beds", &mut o.beds);
            put_b(&v, "marks", &mut o.marks);
            w.more.tile = Some(o);
        }
        _ => {}
    }
}

/// Text zum Speichern; `old` = bisheriger Text (fremde Felder bleiben)
pub fn stored(w: &EdWin, name: &str, old: Option<Value>) -> Option<(&'static str, String)> {
    let key = key_of(name)?;
    let set = match name {
        "simplify" => return Some((key, js_num(w.simplify_tol))),
        "dedupe" => return Some((key, js_num(w.dedupe_tol))),
        "heal" => return Some((key, js_num(w.more.heal_tol))),
        "fillet" => json!({ "r": w.fil_r, "chamfer": w.fil_kind == "Chamfer" }),
        "dogbone" => json!({ "kind": w.bone.kind, "tside": w.bone.tside, "extra": w.bone.extra, "maxAngle": w.bone.max_angle, "minEdge": w.bone.min_edge }),
        "thickness" => {
            let t = &w.thick;
            json!({ "from": t.from, "to": t.to, "tol": t.tol, "scale": t.scale, "kerf": t.kerf, "slots": t.slots, "tabs": t.tabs, "holes": t.holes })
        }
        "array" => {
            let a = &w.arr;
            json!({ "kind": a.kind, "cols": a.cols, "rows": a.rows, "spacing": a.spacing, "gapX": a.gap_x, "gapY": a.gap_y,
                "count": a.count, "total": a.total, "rotate": a.rotate, "live": w.arr_live })
        }
        "copiesOnPath" => json!({ "count": w.pc.0, "rotate": w.pc.1, "remove": w.pc.2, "live": w.pc_live }),
        "patternFill" => json!({ "gapX": w.pat.0, "gapY": w.pat.1, "brick": w.pat.2, "clip": w.pat.3 }),
        "perforate" => json!({ "cut": w.perf.0, "gap": w.perf.1 }),
        "stencilBridge" => {
            let o = &w.more.stb_o;
            json!({ "width": o.width, "count": o.count, "auto": o.auto, "angle": o.angle })
        }
        "textInShape" => {
            let o = &w.more.tf_o;
            json!({ "auto": o.auto, "repeat": o.repeat, "margin": o.margin, "spacing": o.spacing, "align": o.align })
        }
        "warp" => w.more.wp_o.to_json(),
        "tiles" => {
            let o = w.more.tile.as_ref()?;
            json!({ "w": o.w, "h": o.h, "beds": o.beds, "marks": o.marks })
        }
        "keepOut" => {
            let (h, m) = w.more.ko_last?;
            json!({ "height": h, "margin": m })
        }
        _ => return None,
    };
    let mut out = old.and_then(|v| v.as_object().cloned()).unwrap_or_else(Map::new);
    out.extend(set.as_object().cloned().unwrap_or_default());
    Some((key, Value::Object(out).to_string()))
}

impl App {
    pub(crate) fn ed_recall(&mut self, name: &str) {
        if key_of(name).is_some() {
            let bed = self.project.bed;
            recall(&mut self.edw, name, &Settings::load(), bed);
        }
    }
    pub(crate) fn ed_remember(&mut self, name: &str) {
        let Some(key) = key_of(name) else { return };
        if let Some((k, s)) = stored(&self.edw, name, Settings::load().json(key)) {
            crate::rpanel::store_keys(self, &[(k, s)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn st(k: &str, v: &str) -> Settings {
        Settings::from_map(HashMap::from([(k.to_string(), v.to_string())]))
    }

    #[test]
    fn every_window_gets_its_values_back() {
        let mut a = EdWin::new();
        a.simplify_tol = 0.2;
        a.dedupe_tol = 0.3;
        a.more.heal_tol = 0.4;
        a.fil_r = 7.5;
        a.fil_kind = "Chamfer".into();
        a.bone.kind = "tbone".into();
        a.bone.extra = 0.2;
        a.thick.to = 4.2;
        a.thick.tabs = false;
        a.arr.kind = "honey".into();
        a.arr.cols = 9.0;
        a.pc = (12.0, false, true);
        a.pat = (1.0, 2.0, true, false);
        a.perf = (8.0, 2.0);
        a.more.stb_o.width = 3.0;
        a.more.tile = Some(TileOpts { w: 120.0, h: 80.0, beds: false, marks: true });
        a.more.ko_last = Some((12.0, 2.0));
        a.more.tf_o = crate::textfill::Opts { auto: false, repeat: true, margin: 3.0, spacing: 120.0, align: "left".into() };
        a.more.wp_o = crate::warpgeo::Opts { kind: "wave".into(), waves: 3.0, wave_edge: "top".into(), gap: -2.0, fit: true, ..Default::default() };
        for (name, key) in KEYS {
            let (k, text) = stored(&a, name, None).unwrap();
            assert_eq!(k, *key);
            let mut b = EdWin::new();
            recall(&mut b, name, &st(k, &text), [300.0, 200.0]);
            if *name != "keepOut" {
                assert_eq!(stored(&b, name, None).unwrap().1, text, "{name}");
            }
        }
    }

    #[test]
    fn odd_text_is_ignored_and_foreign_fields_stay() {
        let mut w = EdWin::new();
        recall(&mut w, "array", &st("cnc_craft_array", r#"{"kind":"rm","cols":-4,"rows":"x","gapX":12,"linked":true}"#), [1.0, 1.0]);
        assert_eq!((w.arr.kind.as_str(), w.arr.cols, w.arr.rows, w.arr.gap_x), ("grid", 3.0, 2.0, 12.0));
        let (_, t) = stored(&w, "array", Some(json!({ "linked": true }))).unwrap();
        let v: Value = serde_json::from_str(&t).unwrap();
        assert_eq!((v["linked"].as_bool(), v["gapX"].as_f64()), (Some(true), Some(12.0)));
        recall(&mut w, "fillet", &st("cnc_craft_fillet", "{kaputt"), [1.0, 1.0]);
        assert_eq!(w.fil_r, 3.0);
        recall(&mut w, "simplify", &st("cnc_craft_simplify_tol", "0.5"), [1.0, 1.0]);
        assert_eq!(w.simplify_tol, 0.5);
    }
}
