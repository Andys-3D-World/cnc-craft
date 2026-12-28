//! BEFEHLSZEILE (wie in AutoCAD) WIE IN DER APP – src-ui/cmdl.rs mit der Hülle src-ui/cmdlhost.rs. Enter auf der leeren
//! Zeichenfläche oder der Knopf in der Werkzeugleiste öffnet sie. Befehl tippen (L, REC, C, M …), dann Punkte tippen
//! oder klicken. Das Lesen der Eingabe (Befehlswörter, Punkte, Längen, Winkel, Rechnungen) kommt unverändert aus der App
//! (core/src/inputs.rs, Auftrag „cmdLine“). Befehle, die einen Knopf auslösen, gehen über App::command – dieselben
//! Befehle wie Leiste und Menü. Zeichenbefehle, die das Probestück noch nicht hat, melden „noch nicht im Probestück“.
use crate::edit::{self, Tool};
use crate::editcmd as ec;
use crate::inputs;
use crate::jsmath;
use crate::project::MM_TO_PX;
use crate::shapes::{self, Pt};
use crate::theme::{self, ACCENT, BG_INPUT, BG_PANEL, BORDER, MUTED, TEXT, W};
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Key, Rect, Response, Sense, Stroke, StrokeKind};
use serde_json::{json, Value};

const MM: f64 = MM_TO_PX;
type P2 = [f64; 2];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step {
    Factor,
    Ref1,
    Ref2,
    New,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Mode {
    None,
    /// Zeichnen mit einem Werkzeug; first = erste Ecke (Rechteck/Ellipse), began = schon angefangen
    Draw { tool: Tool, first: Option<P2>, began: bool },
    Circle { c: Option<P2> },
    Move { copy: bool, base: Option<P2> },
    Rotate { base: Option<P2> },
    Stretch { c1: Option<P2>, c2: Option<P2>, base: Option<P2> },
    Scale { base: Option<P2>, step: Step, ref_a: Option<P2>, ref_len: f64 },
    /// Werkzeug „Ecke“/„Fase“: wartet auf Klicks, getippte Länge = Radius bzw. Fasenlänge
    Corner,
}

pub struct CmdLine {
    pub open: bool,
    input: String,
    pub mode: Mode,
    last_cmd: Option<String>,
    /// zuletzt gesetzter Punkt (Welt-Pixel) – Bezug für „@“
    last_pt: Option<P2>,
    msg: String,
    focus: bool,
}

impl Default for CmdLine {
    fn default() -> Self {
        CmdLine { open: false, input: String::new(), mode: Mode::None, last_cmd: None, last_pt: None, msg: String::new(), focus: false }
    }
}

/// Alles, was aus einer Zeile gelesen wird (Auftrag „cmdLine“ von inputs.rs), last in mm
pub fn read_line(text: &str, last: Option<P2>, mouse_dir: Option<f64>) -> Value {
    let job = json!({ "op": "cmdLine", "text": text, "last": last.map(|p| json!({ "x": p[0], "y": p[1] })), "mouseDir": mouse_dir, "inch": false });
    match serde_json::from_value::<inputs::Job>(job) {
        Ok(j) => inputs::run(&j),
        Err(_) => Value::Null,
    }
}

/// Befehle, die einfach einen vorhandenen Knopf-Befehl auslösen (simple in cmdl.rs)
pub fn simple(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        "erase" => "delete",
        "undo" => "undo",
        "redo" => "redo",
        "offset" => "offset",
        "mirror" => "mirrorH",
        "zoom" => "zoomFit",
        "extrude" => "extrude",
        "body" => "body3d",
        "join" => "joinLines",
        "explode" => "explode",
        "ortho" => "ortho",
        _ => return None,
    })
}

/// Zeichenbefehle: Werkzeug der App (draw_tool) und, falls das Probestück es hat, das eigene Werkzeug
pub fn draw_tool(cmd: &str) -> Option<(&'static str, Option<Tool>)> {
    Some(match cmd {
        "line" => ("line", Some(Tool::Line)),
        "rect" => ("rect", Some(Tool::Rect)),
        "ellipse" => ("ellipse", Some(Tool::Ellipse)),
        "text" => ("text", Some(Tool::Text)),
        "polygon" => ("polygon", Some(Tool::Polygon)),
        "star" => ("star", Some(Tool::Star)),
        "slot" => ("slot", Some(Tool::Slot)),
        "ring" => ("ring", Some(Tool::Ring)),
        "arc" => ("arc", Some(Tool::Arc)),
        "arcCenter" => ("arcCenter", Some(Tool::ArcCenter)),
        "spiral" => ("spiral", Some(Tool::Spiral)),
        "arrow" => ("arrow", Some(Tool::Arrow)),
        "rect3" => ("rect3", Some(Tool::Rect3)),
        "circle3" => ("circle3", Some(Tool::Circle3)),
        "measure" => ("measure", Some(Tool::Measure)),
        _ => return None,
    })
}

/// `+x.toFixed(d)` als Text
fn rounded(x: f64, d: usize) -> String {
    jsmath::js_num(jsmath::to_fixed(x, d).parse::<f64>().unwrap_or(f64::NAN))
}
fn fmt_len(mm: f64) -> String {
    if mm.is_finite() {
        format!("{} mm", jsmath::to_fixed(mm, 2))
    } else {
        format!("{} mm", jsmath::js_num(mm))
    }
}
fn ref_factor(ref_len: f64, new_len: f64) -> Option<f64> {
    (ref_len > 1e-12 && new_len > 0.0 && ref_len.is_finite() && new_len.is_finite()).then(|| new_len / ref_len)
}
fn truthy(v: f64) -> bool {
    v != 0.0 && !v.is_nan()
}
fn pt(p: P2) -> Pt {
    Pt { x: p[0], y: p[1] }
}

impl App {
    pub(crate) fn cl_toggle(&mut self) {
        if self.a2.cl.open {
            self.cl_close();
        } else {
            self.cl_open();
        }
    }
    pub(crate) fn cl_open(&mut self) {
        self.a2.cl.open = true;
        self.a2.cl.focus = true;
    }
    fn cl_close(&mut self) {
        self.a2.cl.mode = Mode::None;
        self.a2.cl.open = false;
        self.a2.cl.input.clear();
    }
    fn say(&mut self, s: String) {
        self.a2.cl.msg = s;
    }

    /// Wartet die Zeile gerade auf einen Klick in die Zeichenfläche? (dann bekommt sie den Klick, nicht das Werkzeug)
    pub(crate) fn cl_wants_click(&self) -> bool {
        self.a2.cl.open && matches!(self.a2.cl.mode, Mode::Circle { .. } | Mode::Move { .. } | Mode::Rotate { .. } | Mode::Stretch { .. } | Mode::Scale { .. } | Mode::Draw { tool: Tool::Rect | Tool::Ellipse | Tool::Polygon | Tool::Star | Tool::Slot | Tool::Ring | Tool::Arc | Tool::ArcCenter | Tool::Measure, .. })
    }

    /// Klick auf die Zeichenfläche, während die Zeile einen Punkt will
    pub(crate) fn cl_canvas(&mut self, resp: &Response, vr: Rect) -> bool {
        if !self.cl_wants_click() {
            return false;
        }
        if let (true, Some(pos)) = (resp.clicked(), resp.interact_pointer_pos()) {
            let w = self.snap(self.view.to_world(vr, pos));
            self.mode_point(w);
        }
        true
    }

    fn mouse_world(&self) -> P2 {
        self.view.cursor_mm.map(|c| [c[0] as f64 * MM, c[1] as f64 * MM]).unwrap_or([0.0, 0.0])
    }

    /// Punkt lesen: Bezug base (Welt-Pixel), Richtung für reine Längen zur Maus
    fn read_point(&self, v: &str, base: Option<P2>) -> Option<P2> {
        let b = base.map(|p| [p[0] / MM, p[1] / MM]);
        let w = self.mouse_world();
        let dir = match base {
            Some(bp) if w != bp => Some(jsmath::atan2(w[1] - bp[1], w[0] - bp[0])),
            Some(_) => Some(0.0),
            None => None,
        };
        let s = read_line(v, b, dir);
        let p = s.get("point")?;
        Some([p.get("x")?.as_f64()? * MM, p.get("y")?.as_f64()? * MM])
    }

    fn drawing(&self) -> bool {
        match &self.a2.cl.mode {
            Mode::Draw { first, .. } => first.is_some() || !self.ed.line.is_empty() || !self.dt.pts.is_empty(),
            _ => !self.ed.line.is_empty(),
        }
    }

    /// mit der Maus angefangen, während die Zeile offen ist: gilt als Zeichenbefehl
    fn adopt(&mut self) {
        if self.a2.cl.mode == Mode::None && !self.ed.line.is_empty() {
            self.a2.cl.mode = Mode::Draw { tool: Tool::Line, first: None, began: true };
        }
    }

    fn prompt(&mut self) -> String {
        self.adopt();
        let t = |me: &App, k: &str| me.tx.t(k);
        let pick = |me: &App, c: bool, a: &str, b: &str| me.tx.t(if c { a } else { b });
        match self.a2.cl.mode.clone() {
            Mode::Circle { c } => pick(self, c.is_some(), "cl.radius", "cl.center"),
            Mode::Corner => {
                let o = &self.dt.opts;
                let k = if o.corner_chamfer { "cl.chamferLen" } else { "cl.cornerR" };
                self.tx.tv(k, &[("r", crate::curvetools::fmt_len_u(o.corner_size))])
            }
            Mode::Move { base, .. } => pick(self, base.is_some(), "cl.target", "cl.base"),
            Mode::Rotate { base } => pick(self, base.is_some(), "cl.angle", "cl.pivot"),
            Mode::Stretch { c1, c2, base } => t(self, if c1.is_none() {
                "cl.stretch1"
            } else if c2.is_none() {
                "cl.stretch2"
            } else if base.is_some() {
                "cl.target"
            } else {
                "cl.base"
            }),
            Mode::Scale { base, step, .. } => {
                if base.is_none() {
                    return t(self, "cl.base");
                }
                t(self, match step {
                    Step::Factor => "cl.scaleFactor",
                    Step::Ref1 => "cl.refLen",
                    Step::Ref2 => "cl.refLen2",
                    Step::New => "cl.newLen",
                })
            }
            Mode::Draw { tool, first, .. } => match tool {
                Tool::Line => pick(self, !self.ed.line.is_empty(), "cl.nextLine", "cl.start"),
                Tool::Rect | Tool::Ellipse | Tool::Slot => pick(self, first.is_some(), "cl.corner2", "cl.corner1"),
                Tool::Polygon | Tool::Star | Tool::Ring | Tool::Spiral => pick(self, first.is_some(), "cl.edge", "cl.center"),
                Tool::Arrow => pick(self, first.is_some(), "cl.arcEnd", "cl.start"),
                Tool::Rect3 | Tool::Circle3 => t(self, ["cl.point1", "cl.point2", "cl.point3"][self.dt.pts.len().min(2)]),
                Tool::Arc => t(self, ["cl.start", "cl.arcEnd", "cl.arcMid"][self.dt.pts.len().min(2)]),
                Tool::ArcCenter => t(self, ["cl.center", "cl.start", "cl.arcEnd"][self.dt.pts.len().min(2)]),
                Tool::Measure => pick(self, first.is_some(), "cl.point2", "cl.point1"),
                Tool::Text => t(self, "cl.textPos"),
                _ => t(self, "cl.cmd"),
            },
            Mode::None => t(self, "cl.cmd"),
        }
    }

    /// Zeichnung fertig (auch per Maus) oder anderes Werkzeug gewählt: wieder „Befehl“
    fn cl_refresh(&mut self) {
        if self.a2.cl.mode == Mode::Corner && self.ed.tool != Tool::Corner {
            self.a2.cl.mode = Mode::None;
        }
        if let Mode::Draw { tool, first, began } = self.a2.cl.mode.clone() {
            if self.ed.tool != tool {
                self.a2.cl.mode = Mode::None;
            } else if self.drawing() {
                self.a2.cl.mode = Mode::Draw { tool, first, began: true };
            } else if began {
                self.a2.cl.mode = Mode::None;
            }
        }
    }

    fn end_command(&mut self) {
        if let Mode::Draw { tool, .. } = self.a2.cl.mode {
            // halbe Rechtecke verwerfen
            self.a2.cl.mode = Mode::Draw { tool, first: None, began: false };
        }
        self.a2.cl.mode = Mode::None;
    }

    fn cancel_current(&mut self) {
        self.ed.line.clear();
        self.dt.pts.clear();
        if let Mode::Draw { tool, began, .. } = self.a2.cl.mode {
            self.a2.cl.mode = Mode::Draw { tool, first: None, began };
        }
    }

    pub(crate) fn finish_line(&mut self, closed: bool) {
        let mut pts = std::mem::take(&mut self.ed.line);
        pts.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9);
        if let Some(s) = edit::line_shape(&mut self.ed.seed, &pts, closed) {
            self.ed.add(&mut self.project, vec![s]);
            self.refresh(false);
        }
    }

    /// Getippte Zeile (nach Enter)
    pub(crate) fn cl_run(&mut self, v: &str) {
        let v = v.trim();
        self.adopt();
        if v.is_empty() {
            match self.a2.cl.mode.clone() {
                Mode::Draw { tool, .. } => {
                    if tool == Tool::Line && self.ed.line.len() >= 2 {
                        self.finish_line(false);
                    } else {
                        self.cancel_current();
                    }
                    self.end_command();
                }
                Mode::None => {
                    if let Some(c) = self.a2.cl.last_cmd.clone() {
                        self.start_command(&c);
                    }
                }
                _ => self.end_command(),
            }
            self.cl_refresh();
            return;
        }
        match self.a2.cl.mode.clone() {
            Mode::None => {
                let sum = read_line(v, None, None);
                match sum.get("command").and_then(Value::as_str).map(str::to_string) {
                    Some(cmd) => self.start_command(&cmd),
                    None => {
                        // Bedingung (HOR, PAR …): Werkzeug mit dieser Art einschalten (contool.rs)
                        if let Some(ck) = sum.get("con").and_then(Value::as_str) {
                            let m = self.con_from_command(ck);
                            self.say(m);
                        } else {
                            self.say(self.tx.tv("cl.unknown", &[("w", v.to_string())]));
                        }
                    }
                }
            }
            Mode::Draw { .. } => self.draw_input(v),
            Mode::Corner => {
                // Werkzeug „Ecke“ wartet nur auf Klicks: ein Befehlswort startet gleich den nächsten Befehl
                if let Some(cmd) = inputs::parse_command(v) {
                    if !inputs::typed_len(v, crate::unitfld::inch()).is_finite() {
                        self.start_command(cmd);
                        self.cl_refresh();
                        return;
                    }
                }
                if !self.mode_value(v) {
                    self.say(self.tx.tv("cl.badNumber", &[("w", v.to_string())]));
                }
            }
            _ => {
                if !self.mode_value(v) {
                    self.say(self.tx.tv("cl.badPoint", &[("w", v.to_string())]));
                }
            }
        }
        self.cl_refresh();
    }

    fn draw_input(&mut self, v: &str) {
        let Mode::Draw { tool, first, .. } = self.a2.cl.mode.clone() else { return };
        let low = v.to_lowercase();
        if tool == Tool::Line && (low == "c" || low == "close") {
            if self.ed.line.len() >= 3 {
                self.finish_line(true);
            }
            self.end_command();
            return;
        }
        if tool == Tool::Line && (low == "u" || low == "undo") {
            self.ed.line.pop();
            return;
        }
        let base = if tool == Tool::Line { self.ed.line.last().copied() } else { first };
        let Some(p) = self.read_point(v, base.or(self.a2.cl.last_pt)) else {
            self.say(self.tx.tv("cl.badPoint", &[("w", v.to_string())]));
            return;
        };
        self.a2.cl.last_pt = Some(p);
        self.place(p);
    }

    /// Ein getippter oder geklickter Punkt im Zeichenbefehl (wie ein Klick des Werkzeugs)
    fn place(&mut self, p: P2) {
        let Mode::Draw { tool, first, began } = self.a2.cl.mode.clone() else { return };
        match tool {
            Tool::Line => self.ed.line.push(p),
            Tool::Rect | Tool::Ellipse | Tool::Polygon | Tool::Star | Tool::Slot | Tool::Ring | Tool::Spiral | Tool::Arrow => match first {
                None => self.a2.cl.mode = Mode::Draw { tool, first: Some(p), began },
                Some(a) => {
                    // wie zwei Klicks mit dem Werkzeug (die App gibt den Punkt an „place“ des Werkzeugs weiter)
                    let opts = self.dt.opts.clone();
                    match crate::drawtools::finish_drag(&mut self.ed.seed, tool, &opts, a, p, false, false) {
                        crate::drawtools::Made::Shapes(v) => {
                            self.ed.add(&mut self.project, v);
                            self.refresh(false);
                        }
                        crate::drawtools::Made::TooThick => {
                            let m = self.tx.t("ring.tooThickLog");
                            self.log(m);
                        }
                        crate::drawtools::Made::Nothing => {}
                    }
                    self.a2.cl.mode = Mode::Draw { tool, first: None, began: true };
                }
            },
            // Messen: zwei Punkte, das Ergebnis bleibt stehen
            Tool::Measure => match first {
                None => self.a2.cl.mode = Mode::Draw { tool, first: Some(p), began },
                Some(a) => {
                    self.dt.measure = Some((a, p));
                    self.a2.cl.mode = Mode::Draw { tool, first: None, began: true };
                }
            },
            // Bögen: wie die Klicks des Werkzeugs (Start, Ende, Wölbung bzw. Mitte, Start, Ende)
            Tool::Arc | Tool::ArcCenter | Tool::Rect3 | Tool::Circle3 => {
                self.dt.world = p;
                let n = self.dt.pts.len();
                match tool {
                    Tool::Arc => self.arc_click(),
                    Tool::ArcCenter => self.center_arc_click(),
                    _ => self.three_click(),
                }
                let began = began || n >= 2;
                self.a2.cl.mode = Mode::Draw { tool, first: None, began };
            }
            Tool::Text => self.text_click(p),
            _ => {}
        }
    }

    pub(crate) fn start_command(&mut self, cmd: &str) {
        self.a2.cl.last_cmd = Some(cmd.to_string());
        self.end_command();
        self.cancel_current();
        if let Some((name, tool)) = draw_tool(cmd) {
            let Some(tool) = tool else {
                self.a2.cl.last_cmd = None;
                self.say(format!("{} – {}", crate::cmdsearch::label_of(&self.tx.t(&format!("tip.tool.{name}"))).0, self.tx.t("nat.notYet")));
                return;
            };
            self.set_tool(tool);
            self.a2.cl.mode = Mode::Draw { tool, first: None, began: false };
            self.say(self.tx.tv("cl.started", &[("c", inputs::first_alias(cmd).unwrap_or_default())]));
            return;
        }
        if let Some(s) = simple(cmd) {
            self.a2.cl.last_cmd = None;
            if self.a2_works(s) {
                self.say(String::new());
                self.command(s);
            } else {
                self.say(format!("{} – {}", inputs::first_alias(cmd).unwrap_or_default(), self.tx.t("nat.notYet")));
            }
            return;
        }
        let need_sel = |me: &mut App| -> bool {
            if me.ed.sel.is_empty() {
                me.say(me.tx.t("cl.selectFirst"));
                me.a2.cl.last_cmd = None;
                return false;
            }
            true
        };
        match cmd {
            "select" => {
                self.set_tool(Tool::Select);
                self.say(String::new());
                return;
            }
            "help" => {
                self.a2.cl.last_cmd = None;
                self.say(self.tx.t("cl.help"));
                return;
            }
            "circle" => self.a2.cl.mode = Mode::Circle { c: None },
            "move" | "copy" | "rotate" => {
                if !need_sel(self) {
                    return;
                }
                self.a2.cl.mode = if cmd == "rotate" { Mode::Rotate { base: None } } else { Mode::Move { copy: cmd == "copy", base: None } };
            }
            "scale" => {
                if !need_sel(self) {
                    return;
                }
                self.a2.cl.mode = Mode::Scale { base: None, step: Step::Factor, ref_a: None, ref_len: 0.0 };
            }
            "stretch" => self.a2.cl.mode = Mode::Stretch { c1: None, c2: None, base: None },
            "trim" => {
                self.set_tool(Tool::Trim);
                self.say(String::new());
                return;
            }
            "extend" => {
                self.set_tool(Tool::Extend);
                self.say(self.tx.t("hint.extend"));
                return;
            }
            "corner" | "chamfer" => {
                self.dt.opts.corner_chamfer = cmd == "chamfer";
                self.dt_save();
                self.set_tool(Tool::Corner);
                self.a2.cl.mode = Mode::Corner;
                self.say(self.tx.t("hint.corner"));
                return;
            }
            _ => {
                self.a2.cl.last_cmd = None;
                self.say(format!("{} – {}", inputs::first_alias(cmd).unwrap_or_default(), self.tx.t("nat.notYet")));
                return;
            }
        }
        self.say(String::new());
    }

    /// Getippter Wert in Kreis/Verschieben/Kopieren/Drehen/Skalieren; false = nicht lesbar
    fn mode_value(&mut self, v: &str) -> bool {
        if self.a2.cl.mode == Mode::Corner {
            let r = inputs::typed_len(v, crate::unitfld::inch());
            if !(r > 0.0) {
                return false;
            }
            self.dt.opts.corner_size = r;
            self.dt_save();
            self.say(String::new());
            return true;
        }
        if let Mode::Scale { base: Some(base), step, ref_a, ref_len } = self.a2.cl.mode.clone() {
            if step == Step::Factor {
                let low = v.to_lowercase();
                if ["r", "ref", "reference"].contains(&low.as_str()) {
                    self.a2.cl.mode = Mode::Scale { base: Some(base), step: Step::Ref1, ref_a, ref_len };
                    return true;
                }
                let f = inputs::calc(v);
                if !(f > 0.0) {
                    return false;
                }
                self.do_scale(base, f);
                return true;
            }
            let len = inputs::typed_len(v, crate::unitfld::inch());
            if step == Step::Ref1 && len > 0.0 {
                self.a2.cl.mode = Mode::Scale { base: Some(base), step: Step::New, ref_a, ref_len: len * MM };
                return true;
            }
            if step == Step::New && len > 0.0 && truthy(ref_len) {
                if let Some(f) = ref_factor(ref_len, len * MM).filter(|f| truthy(*f)) {
                    self.do_scale(base, f);
                    return true;
                }
            }
            if step == Step::Ref1 || step == Step::New {
                return false;
            }
        }
        if let Mode::Circle { c: Some(c) } = self.a2.cl.mode {
            let t = v.trim();
            let dia = t.chars().next().filter(|ch| matches!(ch.to_ascii_lowercase(), 'd' | 'ø' | '⌀'));
            let r = match dia {
                Some(ch) => inputs::typed_len(t[ch.len_utf8()..].trim_start(), crate::unitfld::inch()) / 2.0,
                None => inputs::typed_len(v, crate::unitfld::inch()),
            };
            if r.is_finite() && !v.contains([',', ';', '<', '@']) {
                if r <= 0.0 {
                    return false;
                }
                self.make_circle(c, r * MM);
                return true;
            }
        }
        if let Mode::Rotate { base: Some(base) } = self.a2.cl.mode {
            let a = inputs::typed_angle(v);
            if a.is_finite() {
                self.do_rotate(base, a);
                return true;
            }
        }
        let base = match &self.a2.cl.mode {
            Mode::Circle { c } => *c,
            Mode::Move { base, .. } | Mode::Rotate { base } | Mode::Stretch { base, .. } | Mode::Scale { base, .. } => *base,
            _ => None,
        };
        let Some(p) = self.read_point(v, base.or(self.a2.cl.last_pt)) else { return false };
        self.mode_point(p);
        true
    }

    /// Punkt (getippt oder geklickt) in Kreis/Verschieben/Kopieren/Drehen/Strecken/Skalieren oder beim Zeichnen
    fn mode_point(&mut self, p: P2) {
        self.a2.cl.last_pt = Some(p);
        match self.a2.cl.mode.clone() {
            Mode::Circle { c } => match c {
                None => self.a2.cl.mode = Mode::Circle { c: Some(p) },
                Some(c) => self.make_circle(c, (p[0] - c[0]).hypot(p[1] - c[1])),
            },
            Mode::Move { copy, base } => match base {
                None => self.a2.cl.mode = Mode::Move { copy, base: Some(p) },
                Some(b) => self.do_move(copy, p[0] - b[0], p[1] - b[1]),
            },
            Mode::Rotate { base } => match base {
                None => self.a2.cl.mode = Mode::Rotate { base: Some(p) },
                Some(b) => self.do_rotate(b, jsmath::atan2(p[1] - b[1], p[0] - b[0]) * 180.0 / std::f64::consts::PI),
            },
            Mode::Stretch { c1, c2, base } => match (c1, c2, base) {
                (None, ..) => self.a2.cl.mode = Mode::Stretch { c1: Some(p), c2, base },
                (Some(_), None, _) => self.a2.cl.mode = Mode::Stretch { c1, c2: Some(p), base },
                (Some(_), Some(_), None) => self.a2.cl.mode = Mode::Stretch { c1, c2, base: Some(p) },
                (Some(a), Some(c), Some(b)) => self.do_stretch(a, c, p[0] - b[0], p[1] - b[1]),
            },
            Mode::Scale { base, step, ref_a, ref_len } => {
                let Some(b) = base else {
                    self.a2.cl.mode = Mode::Scale { base: Some(p), step, ref_a, ref_len };
                    return;
                };
                match step {
                    Step::Ref1 => self.a2.cl.mode = Mode::Scale { base, step: Step::Ref2, ref_a: Some(p), ref_len },
                    Step::Ref2 if ref_a.is_some() => {
                        let a = ref_a.unwrap_or(p);
                        self.a2.cl.mode = Mode::Scale { base, step: Step::New, ref_a, ref_len: (p[0] - a[0]).hypot(p[1] - a[1]) };
                    }
                    Step::New if truthy(ref_len) => {
                        if let Some(f) = ref_factor(ref_len, (p[0] - b[0]).hypot(p[1] - b[1])).filter(|f| truthy(*f)) {
                            self.do_scale(b, f);
                        }
                    }
                    _ => self.say(self.tx.t("cl.scaleFactor")),
                }
            }
            Mode::Draw { .. } => self.place(p),
            Mode::None | Mode::Corner => {}
        }
    }

    fn make_circle(&mut self, c: P2, r_px: f64) {
        if !(r_px > 0.0) {
            self.say(self.tx.tv("cl.badPoint", &[("w", "0".into())]));
            return;
        }
        let s = edit::circle(&mut self.ed.seed, c[0], c[1], r_px);
        self.ed.add(&mut self.project, vec![s]);
        self.refresh(false);
        self.say(self.tx.tv("cl.circleDone", &[("d", fmt_len(r_px * 2.0 / MM))]));
        self.end_command();
    }

    fn has_selection(&mut self) -> bool {
        if self.ed.sel.is_empty() {
            self.say(self.tx.t("cl.selectFirst"));
            self.end_command();
            return false;
        }
        true
    }

    fn do_move(&mut self, copy: bool, dx: f64, dy: f64) {
        if !self.has_selection() {
            return;
        }
        self.ed.change(&mut self.project, |s, sel, seed| {
            let src: Vec<Value> = sel.iter().map(|&i| s[i].clone()).collect();
            if copy {
                for mut c in ec::make_copies(&src, seed) {
                    shapes::translate_shape(&mut c, dx, dy);
                    s.push(c);
                }
            } else {
                for &i in sel.iter() {
                    shapes::translate_shape(&mut s[i], dx, dy);
                }
            }
        });
        self.refresh(false);
        let vars = [("x", fmt_len(dx / MM)), ("y", fmt_len(dy / MM))];
        if copy {
            // Kopieren bleibt aktiv: weitere Zielpunkte vom selben Basispunkt, Enter beendet
            self.say(self.tx.tv("cl.copied", &vars));
            return;
        }
        self.say(self.tx.tv("cl.moved", &vars));
        self.end_command();
    }

    fn do_scale(&mut self, c: P2, f: f64) {
        if !self.has_selection() {
            return;
        }
        self.ed.change(&mut self.project, |s, sel, _| {
            ec::scale(s, sel, pt(c), f);
        });
        self.refresh(false);
        self.say(self.tx.tv("cl.scaled", &[("f", rounded(f, 6))]));
        self.end_command();
    }

    fn do_rotate(&mut self, c: P2, deg: f64) {
        if !self.has_selection() {
            return;
        }
        let a = deg * std::f64::consts::PI / 180.0;
        self.ed.change(&mut self.project, |s, sel, _| {
            for &i in sel.iter() {
                shapes::rotate_shape(&mut s[i], c[0], c[1], a);
            }
        });
        self.refresh(false);
        self.say(self.tx.tv("cl.rotated", &[("a", rounded(deg, 3))]));
        self.end_command();
    }

    fn do_stretch(&mut self, a: P2, b: P2, dx: f64, dy: f64) {
        let mut out = Vec::new();
        self.ed.change(&mut self.project, |s, _, _| out = ec::stretch(s, pt(a), pt(b), dx, dy));
        self.refresh(false);
        if let Some(m) = out.first() {
            self.say(self.tx.tv(&m.key, &m.vars));
        }
        self.end_command();
    }

    /// Esc: erst die Eingabe leeren, dann den Befehl abbrechen, dann die Zeile schließen
    fn cl_escape(&mut self) {
        if !self.a2.cl.input.is_empty() {
            self.a2.cl.input.clear();
            return;
        }
        if self.a2.cl.mode != Mode::None || self.drawing() {
            self.cancel_current();
            self.end_command();
            self.say(self.tx.t("cl.cancelled"));
        } else {
            self.cl_close();
        }
    }

    /// Vorschau: Basispunkt → Maus, Rechteck beim Strecken und beim Zeichnen
    pub(crate) fn cl_overlay(&self, p: &egui::Painter, vr: Rect) {
        if !self.a2.cl.open {
            return;
        }
        let v = &self.view;
        let scr = |w: P2| v.to_screen(vr, w[0] as f32, w[1] as f32);
        let m = self.mouse_world();
        let st = Stroke::new(1.0, theme::ACCENT_GLOW.lerp_to_gamma(Color32::WHITE, 0.6));
        let rect = |a: P2, b: P2| {
            let r = Rect::from_two_pos(scr(a), scr(b));
            for (q0, q1) in [(r.left_top(), r.right_top()), (r.right_top(), r.right_bottom()), (r.right_bottom(), r.left_bottom()), (r.left_bottom(), r.left_top())] {
                p.extend(egui::Shape::dashed_line(&[q0, q1], st, 5.0, 4.0));
            }
        };
        let from = |a: P2| p.extend(egui::Shape::dashed_line(&[scr(a), scr(m)], st, 4.0, 3.0));
        match self.a2.cl.mode {
            Mode::Circle { c: Some(c) } => {
                from(c);
                p.circle_stroke(scr(c), scr(c).distance(scr(m)), st);
            }
            Mode::Move { base: Some(b), .. } | Mode::Rotate { base: Some(b) } | Mode::Scale { base: Some(b), .. } => from(b),
            Mode::Stretch { c1: Some(a), c2: None, .. } => rect(a, m),
            Mode::Stretch { c1: Some(a), c2: Some(c), base } => {
                rect(a, c);
                if let Some(b) = base {
                    from(b);
                }
            }
            Mode::Draw { first: Some(a), .. } => rect(a, m),
            _ => {}
        }
    }

    /// Die Zeile unten über der Zeichenfläche: Meldung, Frage, Eingabe
    pub(crate) fn cl_bar(&mut self, ui: &mut egui::Ui, vr: Rect) {
        if !self.a2.cl.open {
            return;
        }
        self.cl_refresh();
        let prompt = self.prompt();
        let w = (vr.width() - 16.0).clamp(260.0, 620.0);
        let msg = self.a2.cl.msg.clone();
        let msg_g = (!msg.is_empty()).then(|| ui.painter().layout(msg, theme::font(9.6, W::Regular), MUTED, w - 16.0));
        let mh = msg_g.as_ref().map_or(0.0, |g| g.size().y + 8.0);
        let h = 30.0 + mh;
        let r = Rect::from_min_size(pos2(vr.min.x + 8.0, vr.max.y - 26.0 - h), vec2(w, h));
        let p = ui.painter().clone();
        p.rect_filled(r, 8, BG_PANEL.gamma_multiply(0.96));
        p.rect_stroke(r, 8, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        if let Some(g) = msg_g {
            p.galley(pos2(r.min.x + 8.0, r.min.y + 5.0), g, MUTED);
        }
        let row = Rect::from_min_max(pos2(r.min.x + 6.0, r.max.y - 28.0), pos2(r.max.x - 6.0, r.max.y - 4.0));
        let pf = theme::font(10.0, W::Semi);
        let pw = (p.layout_no_wrap(prompt.clone(), pf.clone(), ACCENT).size().x + 6.0).min(w * 0.55);
        p.with_clip_rect(Rect::from_min_size(row.min, vec2(pw, row.height()))).text(pos2(row.min.x + 2.0, row.center().y), Align2::LEFT_CENTER, &prompt, pf, theme::ACCENT_HOVER);
        let close = Rect::from_min_size(pos2(row.max.x - 22.0, row.center().y - 11.0), vec2(22.0, 22.0));
        let cr = ui.interact(close, egui::Id::unique("cl-close"), Sense::click());
        p.text(close.center(), Align2::CENTER_CENTER, "×", theme::font(13.0, W::Regular), if cr.hovered() { TEXT } else { MUTED });
        if cr.on_hover_text(self.tx.t("cl.close")).clicked() {
            self.cl_close();
            return;
        }
        let ir = Rect::from_min_max(pos2(row.min.x + pw + 4.0, row.min.y), pos2(close.min.x - 4.0, row.max.y));
        let ph = self.tx.t("cl.placeholder");
        let tip = self.tx.t("cl.tip");
        let mut enter = false;
        let mut esc = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(ir), |ui| {
            ui.visuals_mut().extreme_bg_color = BG_INPUT;
            let te = crate::theme::line(&mut self.a2.cl.input).hint_text(ph).desired_width(ir.width()).font(theme::mono(10.4)).id(egui::Id::unique("cl-input"));
            let resp = ui.add(te).on_hover_text(tip);
            if self.a2.cl.focus {
                resp.request_focus();
                self.a2.cl.focus = false;
            }
            if resp.lost_focus() {
                enter = ui.input(|i| i.key_pressed(Key::Enter));
                esc = ui.input(|i| i.key_pressed(Key::Escape));
            }
        });
        if enter {
            let v = std::mem::take(&mut self.a2.cl.input);
            self.cl_run(&v);
            self.a2.cl.focus = true;
        }
        if esc {
            self.cl_escape();
            self.a2.cl.focus = self.a2.cl.open;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_like_the_app() {
        let s = read_line("m", None, None);
        assert_eq!(s["command"], "move");
        let s = read_line("@10,5", Some([1.0, 2.0]), None);
        assert_eq!(s["point"]["x"].as_f64(), Some(11.0));
        assert_eq!(s["point"]["y"].as_f64(), Some(7.0));
        assert_eq!(read_line("hor", None, None)["con"], "h");
        assert_eq!(simple("erase"), Some("delete"));
        assert_eq!(draw_tool("rect").unwrap().1, Some(Tool::Rect));
        // alle Zeichenbefehle der App haben im Probestück ein Werkzeug
        for (c, t) in [("polygon", Tool::Polygon), ("star", Tool::Star), ("slot", Tool::Slot), ("ring", Tool::Ring), ("arc", Tool::Arc), ("arcCenter", Tool::ArcCenter), ("spiral", Tool::Spiral), ("arrow", Tool::Arrow), ("rect3", Tool::Rect3), ("circle3", Tool::Circle3), ("measure", Tool::Measure), ("text", Tool::Text)] {
            assert_eq!(draw_tool(c).unwrap().1, Some(t));
        }
        for l in ["de", "en", "fr", "es", "it", "nl", "pl", "zh"] {
            let tx = crate::texts::Texts::new(l);
            for k in ["cl.edge", "cl.center", "cl.arcEnd", "cl.arcMid", "cl.point1", "cl.point2", "cl.point3", "cl.cornerR", "cl.chamferLen", "cl.badNumber", "hint.corner", "hint.extend", "ring.tooThickLog"] {
                assert!(tx.has(k), "{l}: {k}");
            }
        }
        assert_eq!(rounded(1.23456789, 6), "1.234568");
        assert_eq!(rounded(90.0, 3), "90");
        assert_eq!(fmt_len(12.5), "12.50 mm");
        assert_eq!(ref_factor(10.0, 25.0), Some(2.5));
        assert_eq!(ref_factor(0.0, 25.0), None);
    }
}
