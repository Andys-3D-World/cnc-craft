//! TEXT MIT DEN EIGENEN SYMBOLEN DER APP: Emojis werden beim Anzeigen durch die Symbole aus core/src/icons.rs ersetzt –
//! wie src-ui/emojih.rs, mit derselben Zuordnung (core/src/emojimap.rs, unverändert eingebunden). Dazu `<b>` fett und
//! `<br>` als Zeilenumbruch (mehr erlaubt safeText in der App nicht). Zeichen, die keine Schrift hat, bekommen einen
//! Ersatz (nie ein leeres Kästchen). Fremder Text (Dateinamen, Board-Meldungen) ist hier nur Text: im schlimmsten Fall
//! wird ein Stück davon fett.
use crate::icons::Icons;
use crate::theme::{self, W};
use eframe::egui::text::{CCursor, LayoutJob, TextFormat};
use eframe::egui::{self, pos2, vec2, Color32, FontFamily, FontId, Galley, Pos2, Rect, Response, Vec2};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// Emoji → Symbolname, Symbolname → feste Farbe (emojimap.rs)
struct Map {
    icons: HashMap<char, &'static str>,
    colors: HashMap<&'static str, Color32>,
}
/// Einkaufswagen: hat icons.rs nicht (die App zeigt dort das System-Emoji) – eigenes Zeichen im selben Strich
const CART: &str = r##"<path d="M3 4h2.2l2.3 11h10.2l2-7.8H6"/><circle cx="9" cy="19" r="1.4"/><circle cx="16.5" cy="19" r="1.4"/>"##;

fn map() -> &'static Map {
    static M: OnceLock<Map> = OnceLock::new();
    M.get_or_init(|| {
        let t = crate::emojimap::table();
        // die Namen der Symbole stehen fest in icons.rs: von dort kommt der &'static str
        let name = |s: &str| crate::appicons::ICONS.iter().map(|(n, _)| *n).find(|n| *n == s);
        let mut icons: HashMap<char, &'static str> = t["icons"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.chars().next()?, name(v.as_str()?)?))).collect();
        let colors = t["colors"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((name(k)?, crate::libtab::hex(v.as_str()?)))).collect();
        icons.insert('🛒', "cart");
        Map { icons, colors }
    })
}

#[cfg(test)]
/// Symbol zu einem einzelnen Emoji (mit oder ohne U+FE0F); None = kein Emoji der Tabelle
pub fn icon_of(s: &str) -> Option<&'static str> {
    let mut c = s.chars();
    let name = map().icons.get(&c.next()?)?;
    c.all(|x| x == '\u{fe0f}').then_some(*name)
}

/// feste Farbe eines Symbols (Warnung gelb, Not-Aus rot …), sonst die Farbe des Textes
pub fn icon_color(name: &str, text: Color32) -> Color32 {
    map().colors.get(name).map(|c| c.gamma_multiply(f32::from(text.a()) / 255.0)).unwrap_or(text)
}

#[derive(Debug, PartialEq, Clone)]
pub enum Piece {
    /// Text, fett?
    Text(String, bool),
    Icon(&'static str),
}

/// Text in Stücke zerlegen (splitEmoji der App, dazu `<b>` und `<br>`)
pub fn split(s: &str) -> Vec<Piece> {
    let mut out: Vec<Piece> = vec![];
    let mut bold = false;
    let mut rest = s;
    let push = |out: &mut Vec<Piece>, c: char, b: bool| match out.last_mut() {
        Some(Piece::Text(t, tb)) if *tb == b => t.push(c),
        _ => out.push(Piece::Text(c.to_string(), b)),
    };
    while let Some(c) = rest.chars().next() {
        if c == '<' {
            if let Some((tag, b)) = [("<b>", Some(true)), ("</b>", Some(false)), ("<br>", None), ("<br/>", None)].into_iter().find(|(t, _)| rest.starts_with(t)) {
                match b {
                    Some(v) => bold = v,
                    None => push(&mut out, '\n', bold),
                }
                rest = &rest[tag.len()..];
                continue;
            }
        }
        rest = &rest[c.len_utf8()..];
        if let Some(n) = map().icons.get(&c) {
            out.push(Piece::Icon(n));
        } else if c != '\u{fe0f}' {
            push(&mut out, c, bold);
        }
    }
    out
}

/// Ersatz für Zeichen der App, die in den Schriften fehlen können
const STAND_IN: &[(char, &str)] = &[('⟳', "↻"), ('➜', "→"), ('✕', "×"), ('✗', "×"), ('✔', "✓"), ('↩', "←"), ('⏚', "PE"), ('⌘', "Cmd"), ('↔', "–"),
    // Nummern im Kreis: Inter hat sie nur bis ⑨ (PiBot-Pläne)
    ('⑩', "(10)"), ('⑪', "(11)"), ('⑫', "(12)"), ('⑬', "(13)"), ('⑭', "(14)"), ('⑮', "(15)"), ('⑯', "(16)"), ('⑰', "(17)"), ('⑱', "(18)"), ('⑲', "(19)"), ('⑳', "(20)")];

/// Wort fertig gesetzt: Galley und wo die Symbole hinkommen (Mitte, Größe)
pub struct Rich {
    pub galley: Arc<Galley>,
    icons: Vec<(Pos2, &'static str)>,
    size: f32,
}

impl Rich {
    pub fn size(&self) -> Vec2 {
        self.galley.size()
    }
    /// Symbole zum schon gemalten Text (linke obere Ecke `at`)
    fn paint_icons(&self, ctx: &egui::Context, p: &egui::Painter, at: Pos2, color: Color32) {
        for (c, n) in &self.icons {
            icon(ctx, p, n, Rect::from_center_size(at + c.to_vec2(), Vec2::splat(self.size)), icon_color(n, color));
        }
    }
    pub fn paint(&self, ctx: &egui::Context, p: &egui::Painter, at: Pos2, color: Color32) {
        p.galley(at, self.galley.clone(), color);
        self.paint_icons(ctx, p, at, color);
    }
    /// mittig in `r`
    pub fn paint_center(&self, ctx: &egui::Context, p: &egui::Painter, r: Rect, color: Color32) {
        self.paint(ctx, p, r.center() - self.size() / 2.0, color);
    }
}

/// Symbol der App malen, ohne dass der Aufrufer den Bilder-Speicher kennt (liegt im egui-Kontext)
pub fn icon(ctx: &egui::Context, p: &egui::Painter, name: &str, r: Rect, color: Color32) {
    let store: Arc<Mutex<Icons>> = ctx.data_mut(|d| d.get_temp_mut_or_insert_with(egui::Id::unique("emotext-icons"), || Arc::new(Mutex::new(Icons::default()))).clone());
    let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
    if name == "cart" {
        return g.paint_own(ctx, p, "cart", CART, 1.7, r, color);
    }
    g.paint(ctx, p, name, r, color);
}

/// Setzen: `wrap` = Breite (INFINITY = eine Zeile), `line` = Zeilenhöhe in Punkten (None = normal)
pub fn layout(p: &egui::Painter, text: &str, font: &FontId, color: Color32, wrap: f32, line: Option<f32>) -> Rich {
    let em = font.size * 1.2;
    let bold = if font.family == FontFamily::Monospace { font.clone() } else { theme::font(font.size, W::Bold) };
    let fmt = |f: &FontId| TextFormat { font_id: f.clone(), color, line_height: line, ..Default::default() };
    // Platz für ein Symbol: so viele feste Leerzeichen, dass 1,2 em + etwas Luft hineinpassen (.ico.emo)
    let nb = p.fonts_mut(|f| f.glyph_width(font, '\u{a0}')).max(0.5);
    let n = (em * 1.06 / nb).ceil().clamp(1.0, 12.0) as usize;
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    let mut at: Vec<(usize, &'static str)> = vec![];
    let mut chars = 0;
    for q in split(text) {
        match q {
            Piece::Icon(name) => {
                at.push((chars, name));
                job.append(&"\u{a0}".repeat(n), 0.0, fmt(font));
                chars += n;
            }
            Piece::Text(t, b) => {
                let f = if b { &bold } else { font };
                let t = stand_ins(p, f, t);
                chars += t.chars().count();
                job.append(&t, 0.0, fmt(f));
            }
        }
    }
    let galley = p.layout_job(job);
    let icons = at
        .into_iter()
        .map(|(i, name)| {
            let r = galley.pos_from_cursor(CCursor { index: i.into(), prefer_next_row: true });
            let e = galley.pos_from_cursor(CCursor { index: (i + n).into(), prefer_next_row: false });
            // Mitte der Großbuchstaben statt Mitte der Zeile (Zeilenhöhe ist oben größer)
            (pos2((r.min.x + e.min.x) / 2.0, baseline(&galley, r.center().y).unwrap_or(r.center().y) - font.size * 0.35), name)
        })
        .collect();
    Rich { galley, icons, size: em }
}

/// Grundlinie der Zeile, in der `y` liegt
fn baseline(g: &Galley, y: f32) -> Option<f32> {
    let r = g.rows.iter().find(|r| r.rect().y_range().contains(y))?;
    r.row.glyphs.first().map(|gl| r.pos.y + gl.pos.y)
}

/// Zeichen, die `f` nicht hat, durch ihren Ersatz tauschen (für Texte, die nicht über `layout` laufen)
pub fn stand_ins(p: &egui::Painter, f: &FontId, t: String) -> String {
    if t.is_ascii() {
        return t;
    }
    let mut t = t;
    for (c, alt) in STAND_IN {
        if t.contains(*c) && !p.fonts_mut(|x| x.has_glyph(f, *c)) {
            t = t.replace(*c, alt);
        }
    }
    t
}

/// Text mit Symbolen in der Breite der Spalte (umbrechend), auswählbar wie jeder andere Text
pub fn label(ui: &mut egui::Ui, text: &str, font: FontId, color: Color32) -> Response {
    label_lh(ui, text, font, color, 1.3)
}
/// wie `label`, Zeilenhöhe als Vielfaches der Schriftgröße (line-height)
pub fn label_lh(ui: &mut egui::Ui, text: &str, font: FontId, color: Color32, lh: f32) -> Response {
    let color = if ui.is_enabled() { color } else { color.gamma_multiply(0.5) };
    let line = Some(font.size * lh);
    let g = layout(ui.painter(), text, &font, color, ui.available_width(), line);
    let resp = ui.add(egui::Label::new(g.galley.clone()));
    g.paint_icons(ui.ctx(), ui.painter(), resp.rect.min, color);
    resp
}
/// eine Zeile, nicht umbrechend
pub fn line(ui: &mut egui::Ui, text: &str, font: FontId, color: Color32) -> Response {
    let g = layout(ui.painter(), text, &font, color, f32::INFINITY, None);
    let (r, resp) = ui.allocate_exact_size(g.size(), egui::Sense::hover());
    g.paint(ui.ctx(), ui.painter(), r.min, color);
    resp
}

/// Pfeil „⤢“ (ganzen Plan zeigen): fehlt in den Schriften, darum gemalt
pub fn expand_arrows(p: &egui::Painter, c: Pos2, half: f32, color: Color32) {
    let s = egui::Stroke::new(1.4, color);
    let (a, b) = (c + vec2(half, -half), c + vec2(-half, half));
    p.line_segment([a, b], s);
    let k = half * 0.9;
    for (q, sx, sy) in [(a, -1.0, 1.0), (b, 1.0, -1.0)] {
        p.line_segment([q, q + vec2(sx * k, 0.0)], s);
        p.line_segment([q, q + vec2(0.0, sy * k)], s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_like_the_app() {
        let t = |s: &str, b: bool| Piece::Text(s.into(), b);
        assert_eq!(split("nur Text"), vec![t("nur Text", false)]);
        assert_eq!(split("⚙️ Motoren"), vec![Piece::Icon("gear"), t(" Motoren", false)]);
        assert_eq!(split("a 📡 b"), vec![t("a ", false), Piece::Icon("antenna"), t(" b", false)]);
        assert_eq!(split("x<br><b>fett</b> <i>"), vec![t("x\n", false), t("fett", true), t(" <i>", false)]);
        // Pfeile und ✓ gehören zur Schrift
        assert_eq!(split("→ ✓"), vec![t("→ ✓", false)]);
        assert_eq!(icon_of("🖥️"), Some("monitor"));
        assert_eq!(icon_of("🖥x"), None);
        assert_eq!(icon_of("■"), None);
        assert_eq!(icon_color("siren", Color32::WHITE), Color32::from_rgb(0xe5, 0x48, 0x4d));
        assert_eq!(icon_color("plug", Color32::WHITE), Color32::WHITE);
    }

    fn ctx() -> egui::Context {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let _ = ctx.run_ui(egui::RawInput::default(), |_| {});
        ctx
    }

    #[test]
    fn icons_sit_in_their_gap() {
        let ctx = ctx();
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            let f = theme::font(12.0, W::Regular);
            let r = layout(ui.painter(), "📡 ab", &f, Color32::WHITE, f32::INFINITY, None);
            assert_eq!(r.icons.len(), 1);
            let (c, n) = r.icons[0];
            assert_eq!(n, "antenna");
            // links der Schrift, ohne über den Rand zu ragen
            assert!(c.x - r.size / 2.0 > -0.5, "{c:?}");
            let text_x = r.galley.rows[0].glyphs.iter().find(|g| g.chr == 'a').unwrap().pos.x;
            assert!(c.x + r.size / 2.0 < text_x, "{c:?} {text_x}");
            assert!(c.y > 0.0 && c.y < r.size().y);
            // umbrochen: das Symbol wandert mit in seine Zeile
            let long = layout(ui.painter(), "ein langer Text davor 📡 ab", &f, Color32::WHITE, 70.0, None);
            assert!(long.galley.rows.len() > 1 && long.icons[0].0.y > 14.0, "{:?}", long.icons);
        });
    }

    /// Kein leeres Kästchen: jeder Text dieser Seiten (Einstellungen, Flashen, Anschlüsse, WLAN, Programm) hat in jeder
    /// Sprache für jedes Zeichen eine Schrift, ein Symbol oder einen Ersatz
    #[test]
    fn every_sign_of_the_setup_pages_can_be_drawn() {
        let ctx = ctx();
        let f = theme::font(11.0, W::Regular);
        // Pin-Tabelle: gleiche Texte in Mono
        let mono = theme::mono(9.9);
        let mut missing = std::collections::BTreeSet::new();
        let pre = ["wr.", "fl.", "sp.", "set.", "wifi.", "hal.", "nav.", "nat.prog", "nat.setup", "upd.", "conn.", "mw."];
        for (l, _) in crate::texts::LANGS {
            let tx = crate::texts::Texts::new(l);
            for k in tx.en_keys().into_iter().filter(|k| pre.iter().any(|p| k.starts_with(p))) {
                for q in split(&tx.raw(k)) {
                    let Piece::Text(t, _) = q else { continue };
                    for c in t.chars().filter(|c| !c.is_whitespace() && *c != '\u{200b}') {
                        let ok = ctx.fonts_mut(|x| x.has_glyph(&f, c) || STAND_IN.iter().any(|(s, alt)| *s == c && x.has_glyphs(&f, alt)));
                        let func = k.starts_with("wr.fn.");
                        let ok = ok && (!func || ctx.fonts_mut(|x| x.has_glyph(&mono, c) || STAND_IN.iter().any(|(s, alt)| *s == c && x.has_glyphs(&mono, alt))));
                        if !ok {
                            missing.insert((c, l, k.to_string()));
                        }
                    }
                }
            }
        }
        assert!(missing.is_empty(), "{missing:?}");
        // und die Zeichen, die diese Seiten selbst davor setzen
        for c in "⟳✕✓➜↩↻•·×→○●".chars() {
            assert!(ctx.fonts_mut(|x| x.has_glyph(&f, c) || STAND_IN.iter().any(|(s, alt)| *s == c && x.has_glyphs(&f, alt))), "{c}");
        }
    }
}
