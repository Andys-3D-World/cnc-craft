//! DREHBANK UND PLOTTER als Datei im Probestück – wie latheGcode() in src/lathe/latheJob.ts und plotterGcode() in
//! src/cam.ts (Knopf „G-Code speichern“), dazu die Plotter-Datei (HPGL oder G-Code) wie save_file in src-ui/plotph.rs.
//! Gerechnet wird mit den Rust-Modulen der App (latheset.rs/lathe.rs, plotset.rs/plotter.rs). Nur Dateien: an die
//! Maschine oder den Plotter geht hier nichts, und „Zur Maschine“ lehnt beides weiter ab (gcode.rs, make).
use crate::gcode::Made;
use crate::settings::Settings;
use crate::texts::Texts;
use crate::{gcodefinish, gcodelines, jobtext, lathe, latheset, plotset, plotter};
use serde_json::{json, Value};

/// localStorage-Wert als JSON (read in latheJob.ts / initPlotter): fehlt oder kaputt = null
fn read(st: &Settings, key: &str) -> Value {
    st.get(key).filter(|r| !r.is_empty()).and_then(|r| serde_json::from_str(&r).ok()).unwrap_or(Value::Null)
}

/// Ergebnis ohne G-Code mit dieser Meldung
fn none(msg: String, warnings: Vec<String>) -> Made {
    Made { gcode: None, warnings, notes: vec![], none: msg, nut: vec![], section_tools: vec![], threads: vec![], missed: vec![] }
}

fn refusal(why: &str, tx: &Texts) -> String {
    crate::gcode::refusal_text(why, tx)
}

/// Drehbank-Programm (latheGcode + generateGcodeFull): Kontur aus den Formen, Einstellungen und Werkzeuge der App
pub fn lathe(shapes: &[Value], st: &Settings, tx: &Texts) -> Made {
    let s = latheset::clean(&read(st, "cnc_craft_lathe"));
    let mut tools = latheset::clean_tools(&read(st, "cnc_craft_lathe_tools"));
    crate::shipnames::follow_all(crate::libdata::Kind::Lathe, &mut tools, crate::shipnames::gcode_lang(&tx.lang));
    // Namen ohne Umlaute, Kommentare der Sprache (keysWithPrefix nimmt die Schlüssel der englischen Datei)
    let tools: Vec<Value> = tools
        .into_iter()
        .map(|mut x| {
            let name = x.get("name").map(jobtext::js_string).unwrap_or_else(|| "undefined".into());
            x["name"] = json!(jobtext::ascii(&name));
            x
        })
        .collect();
    let texts: serde_json::Map<String, Value> =
        tx.en_keys().into_iter().filter(|k| k.starts_with("lathe.gc.")).map(|k| (k[9..].to_string(), json!(jobtext::ascii(&tx.gc_raw(k))))).collect();
    let job = latheset::job(&crate::gcode::js_roundtrip(json!({ "shapes": shapes, "s": s, "tools": tools, "texts": texts })));
    let out = serde_json::from_value::<lathe::Job>(crate::gcode::js_roundtrip(job))
        .map_err(|e| e.to_string())
        .and_then(|j| lathe::generate(&j))
        .and_then(|o| serde_json::to_value(o).map_err(|e| e.to_string()));
    let r = match out {
        Ok(r) => crate::gcode::js_roundtrip(r),
        Err(e) => {
            let w = refusal(&format!("lathe_generate: {e}"), tx);
            return none(w.clone(), vec![w]);
        }
    };
    // Meldungen als Sätze (issueTexts): Name der Bearbeitung davor, harte zuerst
    let ops = s["job"]["ops"].as_array().cloned().unwrap_or_default();
    let (mut hard, mut soft) = (vec![], vec![]);
    for i in r["issues"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
        let op = i["op"].as_f64().unwrap_or(-1.0);
        let name = if op >= 0.0 {
            let kind = ops.get(op as usize).map(|o| jobtext::js_string(&o["kind"])).unwrap_or_else(|| "undefined".into());
            format!("{}: ", tx.raw(&format!("lathe.op.{kind}")))
        } else {
            String::new()
        };
        let v = i.get("v").filter(|v| !v.is_null()).map(jobtext::js_string).unwrap_or_default();
        let text = name + &jobtext::fill(&tx.raw(&format!("lathe.err.{}", jobtext::js_string(&i["code"]))), &[("v", v)]);
        if i["hard"] == Value::Bool(true) {
            hard.push(text);
        } else {
            soft.push(text);
        }
    }
    // eigene G-Code-Zeilen (withOwnLines, Art „lathe“)
    let mut gcode = r["gcode"].as_str().map(String::from);
    let mut notes = vec![];
    if let Some(g) = gcode.as_mut() {
        let marks = [format!("({})", jobtext::ascii(&tx.gc_raw("gc.own"))), format!("({})", jobtext::ascii(&tx.gc_raw("gc.ownEnd")))];
        match st.get("cnc_craft_gcode_lines").filter(|r| !r.is_empty()).map(|raw| gcodelines::stored(&raw, "lathe")) {
            Some(Ok(Some(mut own))) => {
                own.notes = marks.to_vec();
                let steps = json!({ "arc": null, "keep": null, "rotary": null, "fit": null, "own": own, "spindle": null });
                if let Ok(steps) = serde_json::from_value::<gcodefinish::Steps>(crate::gcode::js_roundtrip(steps)) {
                    let done = crate::gcode::js_roundtrip(gcodefinish::finish(g.clone(), &steps));
                    if let Some(t) = done["gcode"].as_str() {
                        *g = t.to_string();
                    }
                }
                notes.push(tx.raw("glines.in"));
            }
            Some(Err(())) => soft.push(tx.raw("glines.bad")),
            _ => {}
        }
    }
    let runs = r["runs"].as_f64().unwrap_or(0.0);
    let warnings = if !hard.is_empty() {
        hard
    } else if runs == 0.0 {
        vec![tx.raw("lathe.nothing")]
    } else {
        soft
    };
    if gcode.is_none() {
        notes.clear();
    }
    let msg = if gcode.is_some() { String::new() } else { warnings.first().cloned().unwrap_or_else(|| tx.raw("gcw.noObjects")) };
    Made { gcode, warnings, notes, none: msg, nut: vec![], section_tools: vec![], threads: vec![], missed: vec![] }
}

/// Plotter-Einstellungen (initPlotter)
pub fn plotter_settings(st: &Settings) -> Value {
    plotset::clean(&read(st, "cnc_craft_plotter"))
}

/// Auftrag für plotter.rs (plotterJob) und die Zahl der weggelassenen Bilder
pub fn plotter_job(shapes: &[Value], bed: [f64; 2], st: &Settings, tx: &Texts) -> (Value, usize) {
    // bedSizeMm: parseFloat(Feld) || 300 / 200
    let (w, h) = (if bed[0].is_finite() && bed[0] != 0.0 { bed[0] } else { 300.0 }, if bed[1].is_finite() && bed[1] != 0.0 { bed[1] } else { 200.0 });
    let texts = json!({ "header": jobtext::ascii(&tx.gc_raw("plt.gc.header")), "pen": jobtext::ascii(&tx.gc_raw("plt.gc.pen")), "end": jobtext::ascii(&tx.gc_raw("plt.gc.end")) });
    let a = crate::gcode::js_roundtrip(json!({ "shapes": shapes, "bed": [w, h], "s": plotter_settings(st), "texts": texts }));
    let r = plotset::job(&a);
    (crate::gcode::js_roundtrip(r["job"].clone()), r["images"].as_u64().unwrap_or(0) as usize)
}

/// Was plotter.rs liefert, mit den Meldungen als Sätzen (plotterWarnTexts; Bilder zuerst)
pub struct PlotOut {
    pub text: Option<String>,
    /// "plt" oder "gcode" (gebraucht von den Zwillings-Tests; das Fenster rechnet selbst, plotwin.rs)
    #[cfg_attr(not(test), allow(dead_code))]
    pub ext: String,
    /// Bilder weggelassen (zuerst), dann die Meldungen von plotter.rs
    pub warnings: Vec<String>,
    /// erste Meldung von plotter.rs selbst (ohne die Bilder) – die zeigt „Speichern“, wenn es keinen Text gibt
    #[allow(dead_code)]
    pub first: Option<String>,
}

/// askPlotter: Err = Meldung (plt.failed)
pub fn plot(job: &Value, images: usize, tx: &Texts) -> Result<PlotOut, String> {
    let o = serde_json::from_value::<plotter::Job>(job.clone()).map_err(|e| e.to_string()).and_then(|j| plotter::generate(&j));
    let o = o.map_err(|e| tx.tv("plt.failed", &[("e", e)]))?;
    let own: Vec<String> = o.warnings.iter().map(|w| jobtext::fill(&tx.raw(&w.key), &w.p.iter().map(|(k, v)| (k.as_str(), v.clone())).collect::<Vec<_>>())).collect();
    let first = own.first().cloned();
    let mut warnings = own;
    if images > 0 {
        warnings.insert(0, tx.tv("plt.w.images", &[("n", images.to_string())]));
    }
    Ok(PlotOut { text: o.text, ext: o.ext, warnings, first })
}

/// Plotter im G-Code-Weg (plotterGcode): nur, wenn das Format G-Code ist – HPGL speichert der Plotter-Knopf
pub fn plotter_gcode(shapes: &[Value], bed: [f64; 2], st: &Settings, tx: &Texts) -> Made {
    if plotter_settings(st)["format"] != "gcode" {
        return none(tx.raw("plt.hpglHere"), vec![]);
    }
    let (job, images) = plotter_job(shapes, bed, st, tx);
    let out = match plot(&job, images, tx) {
        Ok(o) => o,
        Err(no) => return none(no, vec![]),
    };
    match out.text {
        Some(t) if !t.is_empty() => Made { gcode: Some(t), warnings: out.warnings, notes: vec![], none: String::new(), nut: vec![], section_tools: vec![], threads: vec![], missed: vec![] },
        _ => none(out.warnings.first().cloned().unwrap_or_else(|| tx.raw("gcw.noObjects")), out.warnings),
    }
}
