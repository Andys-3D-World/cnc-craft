//! PROJEKTDATEI (.cncc) – dasselbe Format wie die App (project_data / load_project_text in src-ui/impmgr.rs):
//! `format: "cnc-craft-project"`, `bed {w, h}` in mm, `shapes` in Welt-Pixeln (mm × 2, Y nach oben), bei mehreren
//! Betten `beds[i].n` Formen je Bett hintereinander und `activeBed`. Gezeigt wird das aktive Bett (Vorderseite).
//! Beim Speichern bleibt alles, was das Probestück nicht kennt, unverändert in der Datei.
use crate::shapes::{shape_bounds, shape_to_paths};
use serde_json::{json, Map, Value};

pub const MM_TO_PX: f64 = 2.0;

pub struct Project {
    /// Bett in mm
    pub bed: [f64; 2],
    /// die ganze Datei (für Speichern unter …)
    pub data: Map<String, Value>,
    /// Bereich der gezeigten Formen in `data.shapes`
    pub range: (usize, usize),
}

/// Ein Linienstück in Welt-Pixeln mit Farbe (RGBA)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seg {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub rgba: [u8; 4],
}

pub enum LoadError {
    Broken,
    Invalid,
}

impl Project {
    pub fn empty() -> Self {
        let mut data = Map::new();
        data.insert("format".into(), "cnc-craft-project".into());
        data.insert("version".into(), 1.into());
        data.insert("bed".into(), json!({ "w": 300, "h": 300 }));
        data.insert("shapes".into(), json!([]));
        Project { bed: [300.0, 300.0], data, range: (0, 0) }
    }

    pub fn parse(text: &str) -> Result<Self, LoadError> {
        let v: Value = serde_json::from_str(text).map_err(|_| LoadError::Broken)?;
        let Value::Object(data) = v else { return Err(LoadError::Invalid) };
        if data.get("format").and_then(|f| f.as_str()) != Some("cnc-craft-project") || !data.get("shapes").is_some_and(|s| s.is_array()) {
            return Err(LoadError::Invalid);
        }
        let dim = |k: &str| data.get("bed").and_then(|b| b.get(k)).and_then(|v| v.as_f64()).filter(|v| v.is_finite() && *v > 0.0).unwrap_or(300.0);
        let bed = [dim("w"), dim("h")];
        let n = data["shapes"].as_array().map_or(0, |a| a.len());
        let range = active_range(&data, n);
        Ok(Project { bed, data, range })
    }

    /// die Formen des aktiven Betts
    pub fn shapes(&self) -> &[Value] {
        let all = self.data["shapes"].as_array().map(|a| a.as_slice()).unwrap_or(&[]);
        &all[self.range.0.min(all.len())..self.range.1.min(all.len())]
    }

    /// neue Formen ans Ende des aktiven Betts (Zahnrad „Aufs Bett“)
    pub fn add(&mut self, new: Vec<Value>) {
        let k = new.len();
        if let Some(Value::Array(all)) = self.data.get_mut("shapes") {
            let at = self.range.1.min(all.len());
            all.splice(at..at, new);
        }
        self.range.1 += k;
        // Anzahl im Bett mitzählen, sonst verteilt die App die Formen beim Öffnen falsch
        let active = self.data.get("activeBed").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        if let Some(b) = self.data.get_mut("beds").and_then(|b| b.as_array_mut()).and_then(|b| b.get_mut(active)) {
            let n = b.get("n").and_then(|v| v.as_u64()).unwrap_or(0) as usize + k;
            b["n"] = n.into();
        }
    }

    /// stärkste Linien-Ebene der Datei (cut_layer in src-ui/gglue.rs: Modus „line“, höchste Leistung zuerst)
    pub fn cut_layer(&self) -> Option<String> {
        let layers = self.data.get("laserLayers")?.as_array()?;
        let mut best: Option<(&Value, f64)> = None;
        for l in layers.iter().filter(|l| l.get("mode").and_then(|m| m.as_str()) == Some("line")) {
            let p = l.get("power").and_then(|v| v.as_f64()).unwrap_or(f64::NAN);
            // gleiche Leistung: die frühere bleibt (Array.sort ist stabil)
            if best.is_none_or(|(_, b)| p > b) {
                best = Some((l, p));
            }
        }
        best.and_then(|(l, _)| l.get("id")).and_then(|v| v.as_str()).map(String::from)
    }

    /// Text für „Speichern unter …“
    pub fn to_text(&self) -> String {
        let mut d = self.data.clone();
        d.insert("saved".into(), Value::String(now_iso()));
        serde_json::to_string(&Value::Object(d)).unwrap_or_default()
    }

    /// Linienstücke aller gezeigten Formen; zweiter Wert = Formen ohne Linien (Bilder, Text …), als Rahmen gezeigt
    pub fn segments(&self) -> (Vec<Seg>, usize) {
        to_segments(self.shapes())
    }
}

/// Bereich der Formen des aktiven Betts (wie load_beds in src-ui/bedst.rs: passt die Liste nicht, ist alles ein Bett)
fn active_range(data: &Map<String, Value>, n: usize) -> (usize, usize) {
    let Some(beds) = data.get("beds").and_then(|b| b.as_array()).filter(|b| !b.is_empty()) else { return (0, n) };
    let counts: Option<Vec<usize>> = beds.iter().map(|b| b.get("n").and_then(|v| v.as_u64()).map(|v| v as usize)).collect();
    let Some(counts) = counts.filter(|c| c.iter().sum::<usize>() == n) else { return (0, n) };
    let active = data.get("activeBed").and_then(|v| v.as_u64()).map(|v| v as usize).filter(|&a| a < counts.len()).unwrap_or(0);
    let start: usize = counts[..active].iter().sum();
    (start, start + counts[active])
}

/// Farbe je Fräs-Modus (mode_color in src-ui/lib.rs, dunkle Ansicht)
pub fn mode_color(mode: &str) -> [u8; 4] {
    let hex = match mode {
        "inside" => 0xffc107,
        "outside" => 0x1e90ff,
        "on-line" => 0x00ffcc,
        "pocket" => 0xff4d4d,
        "vcarve" => 0xe05cff,
        "vplug" => 0xff9f1c,
        "drill" => 0x7cfc00,
        "face" => 0xc8a165,
        _ => 0x6d4aff,
    };
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255]
}

pub fn to_segments(shapes: &[Value]) -> (Vec<Seg>, usize) {
    let mut out = Vec::new();
    let mut boxes = 0;
    for s in shapes {
        if s.get("side").and_then(|v| v.as_str()) == Some("back") {
            continue;
        }
        let rgba = mode_color(s.get("millingMode").and_then(|m| m.as_str()).unwrap_or(""));
        let paths = shape_to_paths(s);
        if paths.is_empty() {
            // Bild, Text, … – nur der Rahmen, grau
            if let Some(b) = shape_bounds(s) {
                let (x0, y0, x1, y1) = (b.min_x as f32, b.min_y as f32, b.max_x as f32, b.max_y as f32);
                let g = [150, 150, 160, 255];
                for (a, b) in [([x0, y0], [x1, y0]), ([x1, y0], [x1, y1]), ([x1, y1], [x0, y1]), ([x0, y1], [x0, y0])] {
                    out.push(Seg { a, b, rgba: g });
                }
                boxes += 1;
            }
            continue;
        }
        for p in paths {
            let pts: Vec<[f32; 2]> = p.pts.iter().filter(|q| q.x.is_finite() && q.y.is_finite()).map(|q| [q.x as f32, q.y as f32]).collect();
            for w in pts.windows(2) {
                out.push(Seg { a: w[0], b: w[1], rgba });
            }
            if p.closed && pts.len() > 2 {
                out.push(Seg { a: pts[pts.len() - 1], b: pts[0], rgba });
            }
        }
    }
    (out, boxes)
}

/// Zeit wie Date.toISOString() (UTC, Millisekunden)
fn now_iso() -> String {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let (secs, ms) = (d.as_secs() as i64, d.subsec_millis());
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Tage seit 1970 → Datum (Howard Hinnant, civil_from_days)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{ms:03}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proj(extra: &str) -> String {
        format!(
            r#"{{"format":"cnc-craft-project","version":1,"bed":{{"w":400,"h":250}},"shapes":[
            {{"id":"a","type":"rect","x":0,"y":0,"w":20,"h":10,"millingMode":"outside"}},
            {{"id":"b","type":"line","x":0,"y":0,"w":10,"h":0,"millingMode":"on-line"}},
            {{"id":"c","type":"circle","x":50,"y":50,"w":10,"h":10,"millingMode":"inside"}}]{extra}}}"#
        )
    }

    #[test]
    fn reads_a_project_and_turns_shapes_into_lines() {
        let p = Project::parse(&proj("")).ok().unwrap();
        assert_eq!(p.bed, [400.0, 250.0]);
        assert_eq!(p.shapes().len(), 3);
        let (segs, boxes) = p.segments();
        assert_eq!(boxes, 0);
        // Rechteck: 4 Ecken + zurück = 4 Stücke (geschlossen), Linie 1, Kreis geschlossen
        assert_eq!(segs.iter().filter(|s| s.rgba == mode_color("outside")).count(), 4);
        assert_eq!(segs.iter().filter(|s| s.rgba == mode_color("on-line")).count(), 1);
        assert!(segs.iter().filter(|s| s.rgba == mode_color("inside")).count() > 8);
    }

    #[test]
    fn shows_only_the_active_bed_and_counts_new_shapes_there() {
        let mut p = Project::parse(&proj(r#","beds":[{"name":"A","n":1},{"name":"B","n":2}],"activeBed":1"#)).ok().unwrap();
        assert_eq!(p.range, (1, 3));
        assert_eq!(p.shapes()[0]["id"], "b");
        p.add(vec![json!({"id":"new","type":"line","x":0,"y":0,"w":1,"h":1})]);
        assert_eq!(p.shapes().len(), 3);
        assert_eq!(p.data["beds"][1]["n"], 3);
        assert_eq!(p.data["shapes"][3]["id"], "new");
        // Liste passt nicht zur Anzahl: alles ein Bett (wie die App)
        let p = Project::parse(&proj(r#","beds":[{"name":"A","n":7}],"activeBed":0"#)).ok().unwrap();
        assert_eq!(p.range, (0, 3));
    }

    #[test]
    fn refuses_other_files_and_keeps_unknown_fields() {
        assert!(matches!(Project::parse("{"), Err(LoadError::Broken)));
        assert!(matches!(Project::parse(r#"{"format":"x","shapes":[]}"#), Err(LoadError::Invalid)));
        let p = Project::parse(&proj(r#","nodeGraph":{"keep":true},"machineMode":"laser""#)).ok().unwrap();
        let back: Value = serde_json::from_str(&p.to_text()).unwrap();
        assert_eq!(back["nodeGraph"]["keep"], true);
        assert_eq!(back["machineMode"], "laser");
        assert_eq!(back["shapes"].as_array().unwrap().len(), 3);
        // Felder in derselben Reihenfolge wie vorher, „saved“ am alten Platz oder hinten
        let keys: Vec<&String> = back.as_object().unwrap().keys().collect();
        assert_eq!(keys[..4], ["format", "version", "bed", "shapes"]);
    }

    #[test]
    fn cut_layer_is_the_strongest_line_layer() {
        let p = Project::parse(&proj(r#","laserLayers":[{"id":"f","mode":"fill","power":100},{"id":"a","mode":"line","power":40},{"id":"b","mode":"line","power":90},{"id":"c","mode":"line","power":90}]"#)).ok().unwrap();
        assert_eq!(p.cut_layer().as_deref(), Some("b"));
        assert_eq!(Project::parse(&proj("")).ok().unwrap().cut_layer(), None);
    }

    #[test]
    fn iso_time_looks_like_javascript() {
        let s = now_iso();
        assert_eq!(s.len(), 24, "{s}");
        assert!(s.ends_with('Z') && s.as_bytes()[10] == b'T', "{s}");
    }
}
