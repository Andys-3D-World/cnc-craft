//! DIALOGE „Laser-Ebene“ und „Plasma-Schnitt“ (neu / bearbeiten) als HTML – wie früher in src/laserLayers.ts und
//! src/plasmaCuts.ts, Zeichen für Zeichen (tests/layerDlgRust.test.ts, festgehaltene Ausgaben). Das Fenster dazu ist
//! src-ui/layerw.rs (bindet diese Datei ein).
//!
//! NUR DAS HTML: Felder lesen, Farbe wählen, Speichern und Löschen bleiben im Fenster. Texte kommen wie bei t() roh
//! (eigene Sprachpakete laufen vorher durch safeText); Name und Hinweise in Attributen werden maskiert.

use crate::jsmath;
use crate::rightpanel::esc_attr;
use serde_json::{json, Map, Value};

fn text(tx: &Map<String, Value>, k: &str) -> String {
    tx.get(k).and_then(|v| v.as_str()).unwrap_or(k).to_string()
}

/// Wahrheitswert wie in JavaScript
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

struct In<'a> {
    a: &'a Value,
    o: &'a Value,
    tx: &'a Map<String, Value>,
    colors: Vec<&'a str>,
}

impl<'a> In<'a> {
    fn new(a: &'a Value, obj: &str, cmd: &str) -> Result<Self, String> {
        let o = a.get(obj).filter(|v| v.is_object()).ok_or_else(|| format!("{cmd}: {obj}"))?;
        let tx = a.get("tx").and_then(|v| v.as_object()).ok_or_else(|| format!("{cmd}: tx"))?;
        let colors = a
            .get("colors")
            .and_then(|v| v.as_array())
            .ok_or_else(|| format!("{cmd}: colors"))?
            .iter()
            .map(|c| c.as_str().ok_or_else(|| format!("{cmd}: colors")))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(In { a, o, tx, colors })
    }
    fn t(&self, k: &str) -> String {
        text(self.tx, k)
    }
    fn s(&self, k: &str) -> Result<&'a str, String> {
        self.o.get(k).and_then(|v| v.as_str()).ok_or_else(|| format!("dlg: {k}"))
    }
    fn n(&self, k: &str) -> Result<String, String> {
        let x = self.o.get(k).and_then(|v| v.as_f64()).ok_or_else(|| format!("dlg: {k}"))?;
        Ok(jsmath::js_num(x))
    }
    fn flag(&self, k: &str) -> bool {
        self.a.get(k).and_then(|v| v.as_bool()).unwrap_or(false)
    }
    fn color_buttons(&self) -> Result<String, String> {
        let cur = self.s("color")?;
        Ok(self
            .colors
            .iter()
            .map(|c| {
                let act = if *c == cur { " active" } else { "" };
                format!(r#"<button type="button" class="ll-color{act}" data-color="{c}" style="background:{c}"></button>"#)
            })
            .collect())
    }
}

/// Befehl "layer_dlg": {isNew, canDelete, l, colors, kinds, tx} → {html}
pub fn layer(a: &Value) -> Result<Value, String> {
    let d = In::new(a, "l", "layer_dlg")?;
    let kinds = a.get("kinds").and_then(|v| v.as_array()).ok_or("layer_dlg: kinds")?;
    let is_new = d.flag("isNew");
    let row = |key: &str, id: &str, f: &str, step: &str, unit: &str, extra: &str| -> Result<String, String> {
        Ok(format!(
            r#"
      <label class="dlg-row" {extra}><span>{}</span>
        <span class="dlg-num"><input id="{id}" type="number" value="{}" step="{step}"><em>{unit}</em></span></label>"#,
            d.t(key),
            d.n(f)?
        ))
    };
    let mode = d.s("mode")?;
    let sel = |m: &str| if mode == m { "selected" } else { "" };
    let fk = d.o.get("fillKind").and_then(|v| v.as_str());
    let mut kinds_html = String::new();
    for k in kinds {
        let k = k.as_str().ok_or("layer_dlg: kinds")?;
        let s = if fk == Some(k) { "selected" } else { "" };
        kinds_html.push_str(&format!(r#"<option value="{k}" {s}>{}</option>"#, d.t(&format!("laser.fillKind.{k}"))));
    }
    let tip = |k: &str| esc_attr(&d.t(k));
    let html = format!(
        r#"
    <div class="dlg-box" role="dialog">
      <h3>🔦 {title}</h3>
      <label class="dlg-row"><span>{name}</span>
        <input id="ll-name" type="text" value="{nameval}" style="width:180px;"></label>
      <div class="dlg-row"><span>{color}</span>
        <span class="ll-colors">{colors}</span></div>
      <label class="dlg-row"><span>{modelabel}</span>
        <select id="ll-mode" style="width:150px;">
          <option value="line" {s1}>{m1}</option>
          <option value="fill" {s2}>{m2}</option>
          <option value="fill+line" {s3}>{m3}</option>
        </select></label>
      {r1}
      {r2}
      {r3}
      {r4}
      {r5}
      <label class="dlg-row" data-fill="1" data-tip="{fktip}"><span>{fk}</span>
        <select id="ll-fillkind" style="width:150px;">{kinds_html}</select></label>
      {r6}
      {r7}
      {r8}
      {r9}
      {r10}
      <label class="dlg-row"><span>{air}</span><input id="ll-air" type="checkbox" {airchk} style="width:auto;"></label>
      <div class="dlg-hint">{hint}</div>
      <div class="dlg-buttons">
        {del}
        <button id="ll-cancel" class="btn-secondary" style="flex:1;">{cancel}</button>
        <button id="ll-ok" class="btn-primary" style="flex:2;">✔ {ok}</button>
      </div>
    </div>"#,
        title = d.t(if is_new { "laser.newTitle" } else { "laser.editTitle" }),
        name = d.t("laser.name"),
        nameval = esc_attr(d.s("name")?),
        color = d.t("laser.color"),
        colors = d.color_buttons()?,
        modelabel = d.t("laser.modeLabel"),
        s1 = sel("line"),
        m1 = d.t("laser.mode.line"),
        s2 = sel("fill"),
        m2 = d.t("laser.mode.fill"),
        s3 = sel("fill+line"),
        m3 = d.t("laser.mode.fill+line"),
        r1 = row("laser.power", "ll-power", "power", "1", "%", "")?,
        r2 = row("laser.speed", "ll-speed", "speed", "100", "mm/min", "")?,
        r3 = row("laser.passes", "ll-passes", "passes", "1", "×", "")?,
        r4 = row("laser.interval", "ll-interval", "interval", "0.01", "mm", r#"data-fill="1""#)?,
        r5 = row("laser.angle", "ll-angle", "angle", "15", "°", r#"data-fill="1""#)?,
        fktip = tip("laser.fillKindTip"),
        fk = d.t("laser.fillKind"),
        r6 = row("laser.fillPower", "ll-fill-power", "fillPower", "1", "%", r#"data-both="1""#)?,
        r7 = row("laser.fillSpeed", "ll-fill-speed", "fillSpeed", "100", "mm/min", r#"data-both="1""#)?,
        r8 = row("laser.leadIn", "ll-leadin", "leadIn", "0.5", "mm", &format!(r#"data-line="1" data-tip="{}""#, tip("laser.leadInTip")))?,
        r9 = row("laser.overcut", "ll-overcut", "overcut", "0.5", "mm", &format!(r#"data-line="1" data-tip="{}""#, tip("laser.overcutTip")))?,
        r10 = row("laser.zStep", "ll-zstep", "zStep", "0.1", "mm", &format!(r#"data-line="1" data-tip="{}""#, tip("laser.zStepTip")))?,
        air = d.t("laser.air"),
        airchk = if truthy(d.o.get("air")) { "checked" } else { "" },
        hint = d.t("laser.dlgHint"),
        del = if d.flag("canDelete") { r#"<button id="ll-del" class="btn-secondary dlg-danger">🗑</button>"# } else { "" },
        cancel = d.t("dlg.cancel"),
        ok = d.t(if is_new { "tool.create" } else { "tool.save" }),
    );
    Ok(json!({ "html": html }))
}

/// Befehl "cut_dlg": {isNew, canDelete, c, colors, tx} → {html}
pub fn cut(a: &Value) -> Result<Value, String> {
    let d = In::new(a, "c", "cut_dlg")?;
    let is_new = d.flag("isNew");
    let row = |key: &str, id: &str, f: &str, step: &str, unit: &str| -> Result<String, String> {
        Ok(format!(
            r#"
      <label class="dlg-row"><span>{}</span>
        <span class="dlg-num"><input id="{id}" type="number" value="{}" min="0" step="{step}"><em>{unit}</em></span></label>"#,
            d.t(key),
            d.n(f)?
        ))
    };
    let html = format!(
        r#"
    <div class="dlg-box" role="dialog">
      <h3>🔥 {title}</h3>
      <label class="dlg-row"><span>{name}</span>
        <input id="pc-name" type="text" value="{nameval}" placeholder="{ph}" style="width:180px;"></label>
      <div class="dlg-row"><span>{color}</span>
        <span class="ll-colors">{colors}</span></div>
      {r1}
      {r2}
      {r3}
      {r4}
      {r5}
      {r6}
      {r7}
      <div class="dlg-hint">{hint}</div>
      <div class="dlg-buttons">
        {del}
        <button id="pc-cancel" class="btn-secondary" style="flex:1;">{cancel}</button>
        <button id="pc-ok" class="btn-primary" style="flex:2;">✔ {ok}</button>
      </div>
    </div>"#,
        title = d.t(if is_new { "plasma.newTitle" } else { "plasma.editTitle" }),
        name = d.t("laser.name"),
        nameval = esc_attr(d.s("name")?),
        ph = esc_attr(&d.t("plasma.namePh")),
        color = d.t("laser.color"),
        colors = d.color_buttons()?,
        r1 = row("laser.speed", "pc-speed", "speed", "100", "mm/min")?,
        r2 = row("plasma.kerf", "pc-kerf", "kerf", "0.1", "mm")?,
        r3 = row("plasma.pierceHeight", "pc-ph", "pierceHeight", "0.1", "mm")?,
        r4 = row("plasma.pierceDelay", "pc-pd", "pierceDelay", "0.1", "s")?,
        r5 = row("plasma.cutHeight", "pc-ch", "cutHeight", "0.1", "mm")?,
        r6 = row("plasma.leadIn", "pc-lead", "leadIn", "0.5", "mm")?,
        r7 = row("plasma.leadOut", "pc-leadout", "leadOut", "0.5", "mm")?,
        hint = d.t("plasma.dlgHint"),
        del = if d.flag("canDelete") { r#"<button id="pc-del" class="btn-secondary dlg-danger">🗑</button>"# } else { "" },
        cancel = d.t("dlg.cancel"),
        ok = d.t(if is_new { "tool.create" } else { "tool.save" }),
    );
    Ok(json!({ "html": html }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_and_cut() {
        let l = json!({ "name": "A\"<", "color": "#ff4040", "mode": "fill", "power": 50, "speed": 1000, "passes": 1, "interval": 0.1,
            "angle": -0.0, "fillKind": "cross", "fillPower": 12.5, "fillSpeed": 3000, "leadIn": 0, "overcut": 0, "zStep": 0, "air": true });
        let r = layer(&json!({ "isNew": false, "canDelete": true, "l": l, "colors": ["#ff4040", "#3d8bff"], "kinds": ["lines", "cross"], "tx": {} })).unwrap();
        let h = r["html"].as_str().unwrap();
        assert!(h.contains(r#"value="A&quot;&lt;""#));
        assert!(h.contains(r##"<button type="button" class="ll-color active" data-color="#ff4040""##));
        assert!(h.contains(r#"<option value="cross" selected>laser.fillKind.cross</option>"#));
        assert!(h.contains(r#"id="ll-angle" type="number" value="0""#));
        assert!(h.contains(r#"id="ll-del""#) && h.contains("checked"));
        let c = json!({ "name": "", "color": "#000", "speed": 2000, "kerf": 1.5, "pierceHeight": 3.8, "pierceDelay": 0.5, "cutHeight": 1.5, "leadIn": 3, "leadOut": 0 });
        let r = cut(&json!({ "isNew": true, "canDelete": false, "c": c, "colors": ["#ff4040"], "tx": {} })).unwrap();
        let h = r["html"].as_str().unwrap();
        assert!(h.contains(r#"id="pc-kerf" type="number" value="1.5" min="0""#) && !h.contains("pc-del"));
        assert!(layer(&json!({ "l": { "name": "x" }, "colors": [], "kinds": [], "tx": {} })).is_err());
    }
}
