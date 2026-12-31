//! WERKZEUGE FÜR CLAUDE (MCP, siehe mcp.rs): die feste Liste `list()` und ihre Ausführung `App::mcp_call`.
//!
//! NUR ENTWURF (Andreas: „der darf keine job starten und co nur entwürfe“): zeichnen, ändern, Generatoren, Knoten-Editor,
//! Betten, lesen, speichern, exportieren. Diese Datei fasst weder die Verbindung noch den Job an; Befehle der Oberfläche
//! werden nie als Text weitergereicht, jeder erlaubte steht einzeln in `run_cmd`. Bewusst nicht dabei: Testkarte und
//! Materialtest (Laser-Leistung und Tempo), Leistung/Tempo der Laser-Ebenen, Bettgröße, Maschinen-Art, Werkzeuge,
//! neues oder anderes Projekt öffnen (der Verlauf wäre weg).
//!
//! Jeder Aufruf ist höchstens EIN Rückgängig-Schritt; geht etwas schief, bleibt die Zeichnung, wie sie war. Alles in mm,
//! 0/0 = links unten am Bett, Y nach oben.
use crate::edit::{self, Editor, Tool};
use crate::editcmd::{self as ec, Msg, Sel};
use crate::project::{Project, MM_TO_PX as K};
use crate::shapes::{self, Pt};
use crate::textshape::TextParams;
use crate::{drawtools, editcmd2 as e2, fontlib, gearwin, gens, mcpdraw, ngcalc, App};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub const INSTRUCTIONS: &str = "Tools for the design area of CNC Craft, a program for laser, CNC router and plasma. You draw in the project the user has open and they see every change at once; every call that changes something is one undo step in the app. All lengths are millimetres, X to the right, Y up, 0/0 is the bottom left corner of the bed. Start with get_drawing (bed size, machine type, what is already there). For boxes, hinges, gears, signs, puzzles and the like look at list_generators first: a generator gives correct joints. Check the result with view_drawing. These tools only make designs: they cannot connect to a machine, start a job, move, or change machine or laser settings, and the user starts jobs themselves in the app. Do not save or export unless the user asked for it.";

/// Obergrenzen gegen Versehen (das Fenster rechnet solange)
const MAX_SHAPES: usize = 2000;
const MAX_POINTS: usize = 50_000;
const MAX_MM: f64 = 100_000.0;
/// „Verschieben“ und Ähnliches: Bahn-Arten, die eine Form haben kann
const MODES: [&str; 8] = ["outside", "inside", "on-line", "pocket", "vcarve", "drill", "face", "tslot"];
/// Generatoren, die es über MCP nicht gibt (Leistung und Tempo des Lasers), und Werte, die nie von außen kommen
const NO_GEN: [&str; 2] = ["testCard", "materialTest"];
const NO_SETTING: [&str; 2] = ["pow", "engSpeed"];

pub struct Answer {
    pub text: String,
    pub png: Option<String>,
}
type Res = Result<Value, String>;

/// Art eines Werkzeugs: nur lesen (immer erlaubt) oder rechnen/ändern (ruht, solange eine Maschine arbeitet)
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Read,
    Work,
}

struct Def {
    name: &'static str,
    kind: Kind,
    text: &'static str,
    /// Eigenschaften des Schemas
    props: Value,
    need: &'static [&'static str],
}

fn num(d: &str) -> Value {
    json!({ "type": "number", "description": d })
}
fn text(d: &str) -> Value {
    json!({ "type": "string", "description": d })
}
fn flag(d: &str) -> Value {
    json!({ "type": "boolean", "description": d })
}
fn ids(d: &str) -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "description": d })
}

fn defs() -> Vec<Def> {
    let d = |name, kind, text, props, need| Def { name, kind, text, props, need };
    use Kind::*;
    vec![
        d("get_drawing", Read, "Read the open project: beds with size and machine type, laser layers, selection, and the shapes of the active bed with id, type, toolpath mode, position (bottom left corner) and size in mm. A group is moved and changed as one.", json!({
            "bed": num("Number of the bed to read, starting at 1. Default: the active bed"),
            "ids": ids("Only these shapes"),
            "points": flag("Also give the points of the lines (long)"),
            "offset": num("Skip this many shapes"), "limit": num("At most this many shapes, default 200, up to 1000"),
        }), &[]),
        d("view_drawing", Work, "Picture (PNG) of the active bed with all lines in the colour of their toolpath mode or laser layer. Use it to check what you made.", json!({
            "zoom_ids": ids("Show only the area around these shapes instead of the whole bed"),
            "width": num("Width in pixels, 200 to 1600, default 1000"),
        }), &[]),
        d("add_shapes", Work, "Draw shapes on the active bed. Each shape is an object with \"type\" and its sizes in mm: rect {x,y,width,height,radius?} (x/y = bottom left corner), circle {cx,cy,r}, ellipse {cx,cy,width,height}, polygon {cx,cy,r,sides,angle?}, star {cx,cy,r,tips,inner_percent?,angle?}, slot {x,y,width,height} (rounded ends), ring {cx,cy,r,wall}, line {x1,y1,x2,y2}, arc {x1,y1,xm,ym,x2,y2} (through the middle point), polyline {points:[[x,y],…],closed?}, svg {svg:\"<svg …>\"} (free curves: a small SVG document with viewBox and width/height in mm; placed by x,y if given), text {text,x,y,height,font?,bold?,italic?,align?,line_spacing_percent?}. Every shape may also have mode, depth, layer. The new shapes are selected afterwards; their ids are returned.", json!({
            "shapes": { "type": "array", "items": { "type": "object" }, "description": "The shapes" },
            "mode": { "type": "string", "enum": MODES, "description": "Toolpath mode for all of them. outside = cut out the part, inside = cut out a hole, on-line = follow the line, pocket = clear the area, vcarve, drill, face, tslot = undercut slot or keyhole along the line (needs a T-slot or keyhole bit in the tool library). Default: outside for closed shapes, on-line for lines and text" },
            "depth": num("Milling depth in mm as a positive number, default 2"),
            "layer": text("Id of an existing laser layer (see get_drawing)"),
            "group": flag("Put all of them into one group"),
        }), &["shapes"]),
        d("change_shapes", Work, "Move, resize, rotate or mirror shapes, or change their toolpath mode, depth or laser layer. The shapes are treated as one block (whole groups). Applied in this order: mirror, rotate, size, position, move.", json!({
            "ids": ids("The shapes"),
            "mirror": { "type": "string", "enum": ["left-right", "up-down"] },
            "rotate": num("Degrees, counter-clockwise, around the middle"),
            "width": num("New width of the block in mm"), "height": num("New height of the block in mm"),
            "keep_ratio": flag("Keep the ratio when only width or only height is given, default true"),
            "x": num("New left edge in mm"), "y": num("New bottom edge in mm"),
            "dx": num("Move right by mm"), "dy": num("Move up by mm"),
            "mode": { "type": "string", "enum": MODES }, "depth": num("Milling depth in mm, positive"),
            "layer": text("Id of an existing laser layer"),
        }), &["ids"]),
        d("delete_shapes", Work, "Delete shapes (whole groups). Can be undone.", json!({ "ids": ids("The shapes") }), &["ids"]),
        d("select_shapes", Work, "Select shapes in the app, so that the user sees which ones you mean. An empty list selects nothing.", json!({ "ids": ids("The shapes") }), &["ids"]),
        d("list_commands", Read, "The edit commands for run_command with their parameters: joining and cutting shapes, align, offset, fillet, dogbones, patterns, copies, text on a path and more.", json!({}), &[]),
        d("run_command", Work, "Run one edit command of the design area (see list_commands).", json!({
            "command": text("Name from list_commands"),
            "ids": ids("Shapes to work on (whole groups). Default: the current selection"),
            "params": { "type": "object", "description": "Parameters of the command" },
        }), &["command"]),
        d("list_fonts", Read, "Fonts that come with the program, for text shapes and generators.", json!({}), &[]),
        d("list_generators", Read, "The ready-made generators (boxes, bird house, hinge, joints, gears, puzzle, labels, ornaments …) with their key and title.", json!({}), &[]),
        d("describe_generator", Read, "All settings of a generator with default values, limits and choices. Read this before run_generator.", json!({ "generator": text("Key from list_generators") }), &["generator"]),
        d("run_generator", Work, "Run a generator and put the parts on the active bed. Settings that are not given keep their default value; another template (kind) brings its own default sizes. The answer names the parts with their size, warnings, and settings that were not accepted.", json!({
            "generator": text("Key from list_generators"),
            "settings": { "type": "object", "description": "Settings by name, see describe_generator" },
            "only_check": flag("Only calculate and report, put nothing on the bed"),
        }), &["generator"]),
        d("list_nodes", Read, "The node types of the node editor with inputs, outputs and parameters, and the ready-made templates.", json!({ "category": text("Only this category, for example source, gen, shape, image, number, out") }), &[]),
        d("get_node_graph", Read, "The node graph of the open project (from the node editor), or a ready-made template.", json!({ "template": text("Id of a template from list_nodes instead of the graph of the project") }), &[]),
        d("run_node_graph", Work, "Calculate a node graph and put the result of its output nodes on the bed. A graph is {nodes:[{id,type,params,x?,y?}],links:[{from,out,to,inp}]}: from/to are node ids, out/inp the names of the ports. A source node takes shapes of the drawing with params.shape_ids:[…]. Running a graph again with the same id of the output node replaces its earlier result; use a new id for a new result. The graph is also put into the node editor for the user, unless a graph of their own is there.", json!({
            "graph": { "type": "object", "description": "The graph" },
            "template": text("Id of a template instead of a graph"),
            "only_check": flag("Only calculate and report, put nothing on the bed"),
        }), &[]),
        d("undo", Work, "Undo the last changes in the app. Careful: that can also be changes the user made.", json!({ "steps": num("How many, default 1") }), &[]),
        d("redo", Work, "Bring back undone changes.", json!({ "steps": num("How many, default 1") }), &[]),
        d("switch_bed", Work, "Go to another bed (sheet) of the project with the same machine type, or add an empty one.", json!({ "bed": num("Number, starting at 1"), "new": flag("Add an empty bed and go there") }), &[]),
        d("import_file", Work, "Put a vector file from this computer on the bed: svg, dxf, pdf, ai, plt, hpgl.", json!({ "path": text("Full path") }), &["path"]),
        d("export_file", Work, "Write the drawing of the active bed to a vector file: svg, dxf, pdf or plt (by the ending of the name). Only when the user asked for it.", json!({
            "path": text("Full path of the new file"), "ids": ids("Only these shapes. Default: everything on the bed"),
            "overwrite": flag("Replace a file that exists. Only when the user said so"),
        }), &["path"]),
        d("save_project", Work, "Save the project (.cncc). Only when the user asked for it.", json!({
            "path": text("Full path ending in .cncc. Not needed when the project already has a file"),
            "overwrite": flag("Replace another file that exists. Only when the user said so"),
        }), &[]),
    ]
}

/// Liste für `tools/list`
pub fn list() -> Vec<Value> {
    defs()
        .into_iter()
        .map(|d| {
            json!({
                "name": d.name, "description": d.text,
                "inputSchema": { "type": "object", "properties": d.props, "required": d.need, "additionalProperties": false },
                "annotations": { "readOnlyHint": d.kind == Kind::Read || d.name == "view_drawing", "openWorldHint": false },
            })
        })
        .collect()
}
pub fn known(name: &str) -> bool {
    defs().iter().any(|d| d.name == name)
}

// ------------------------------------------------------------------ Werte lesen

fn f(a: &Value, k: &str) -> Result<Option<f64>, String> {
    match a.get(k).filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(v) => v.as_f64().filter(|v| v.is_finite() && v.abs() <= MAX_MM).map(Some).ok_or_else(|| format!("\"{k}\" must be a number up to {MAX_MM}")),
    }
}
fn need(a: &Value, k: &str) -> Result<f64, String> {
    f(a, k)?.ok_or_else(|| format!("\"{k}\" is missing"))
}
fn pos(a: &Value, k: &str) -> Result<f64, String> {
    need(a, k).and_then(|v| if v > 0.0 { Ok(v) } else { Err(format!("\"{k}\" must be greater than 0")) })
}
/// Zahl in Grenzen oder die Vorgabe
fn within(a: &Value, k: &str, def: f64, min: f64, max: f64) -> Result<f64, String> {
    let v = f(a, k)?.unwrap_or(def);
    if (min..=max).contains(&v) { Ok(v) } else { Err(format!("\"{k}\" must be between {min} and {max}")) }
}
fn yes(a: &Value, k: &str, def: bool) -> bool {
    a.get(k).and_then(Value::as_bool).unwrap_or(def)
}
fn s<'a>(a: &'a Value, k: &str) -> Option<&'a str> {
    a.get(k).and_then(Value::as_str).filter(|t| !t.is_empty())
}
fn one_of(a: &Value, k: &str, list: &[&'static str], def: &'static str) -> Result<&'static str, String> {
    match s(a, k) {
        None => Ok(def),
        Some(v) => list.iter().find(|x| **x == v).copied().ok_or_else(|| format!("\"{k}\" must be one of: {}", list.join(", "))),
    }
}
fn r2(v: f64) -> Value {
    json!((v * 1000.0).round() / 1000.0)
}

/// Lage und Größe in mm
fn box_json(b: &shapes::Bounds) -> Map<String, Value> {
    let mut m = Map::new();
    for (k, v) in [("x", b.min_x), ("y", b.min_y), ("width", b.max_x - b.min_x), ("height", b.max_y - b.min_y)] {
        m.insert(k.into(), r2(v / K));
    }
    m
}

/// eine Form, wie Claude sie sieht
fn shape_json(v: &Value, points: bool) -> Value {
    let mut m = Map::new();
    m.insert("id".into(), v["id"].clone());
    m.insert("type".into(), v["type"].clone());
    if let Some(b) = shapes::shape_bounds(v) {
        m.extend(box_json(&b));
    }
    if v["type"] != "image" {
        m.insert("closed".into(), shapes::is_closed_shape(v).into());
        m.insert("mode".into(), v["millingMode"].clone());
        if let Some(d) = v["millingDepth"].as_f64() {
            m.insert("depth".into(), r2(d.abs()));
        }
    }
    for (k, name) in [("groupId", "group"), ("laserLayerId", "layer")] {
        if let Some(t) = s(v, k) {
            m.insert(name.into(), t.into());
        }
    }
    for (on, name) in [(crate::drawlayers::hidden(v), "hidden"), (crate::laserview::hidden(v), "hidden_but_made"), (crate::laserview::frozen(v), "locked"), (crate::drawlayers::off(v), "not_made"), (crate::laserstep::flag(v), "with_laser")] {
        if on {
            m.insert(name.into(), true.into());
        }
    }
    if let Some(t) = v.get("textData").and_then(|t| s(t, "text")) {
        m.insert("text".into(), t.into());
    }
    if let Some(t) = v.get("gen").and_then(|g| s(g, "type")) {
        m.insert("made_by".into(), t.into());
    }
    if points && v["type"] != "image" {
        let p: Vec<Value> = shapes::shape_to_paths(v).iter().map(|p| p.pts.iter().map(|q| json!([r2(q.x / K), r2(q.y / K)])).collect()).collect();
        m.insert("points".into(), json!(p));
    }
    Value::Object(m)
}

pub(crate) fn finish_props(list: &mut [Value], a: &Value, top: &Value, layers: &[String]) -> Result<(), String> {
    let mode = match s(a, "mode").or(s(top, "mode")) {
        Some(m) => Some(*MODES.iter().find(|x| **x == m).ok_or_else(|| format!("\"mode\" must be one of: {}", MODES.join(", ")))?),
        None => None,
    };
    let depth = f(a, "depth")?.or(f(top, "depth")?);
    if depth.is_some_and(|d| !(0.0..=500.0).contains(&d)) {
        return Err("\"depth\" must be between 0 and 500".into());
    }
    let layer = s(a, "layer").or(s(top, "layer"));
    if let Some(l) = layer.filter(|l| !layers.iter().any(|x| x == l)) {
        return Err(format!("there is no laser layer \"{l}\" (see get_drawing)"));
    }
    for o in list.iter_mut().filter_map(Value::as_object_mut) {
        if let Some(m) = mode {
            o.insert("millingMode".into(), m.into());
        }
        if let Some(d) = depth {
            o.insert("millingDepth".into(), json!(-d));
        }
        if let Some(l) = layer {
            o.insert("laserLayerId".into(), l.into());
        }
    }
    Ok(())
}

/// ein Punkt [x, y] in mm → Welt-Pixel
fn point(v: &Value) -> Result<[f64; 2], String> {
    let c = |i: usize| v.get(i).and_then(Value::as_f64).filter(|v| v.is_finite() && v.abs() <= MAX_MM);
    c(0).zip(c(1)).map(|(x, y)| [x * K, y * K]).ok_or_else(|| "a point must be [x, y] in mm".to_string())
}

/// eine Form aus der Beschreibung von Claude; gleiche Wege wie die Zeichen-Werkzeuge
pub(crate) fn build(a: &Value, seed: &mut u64, tx: &crate::texts::Texts, bed: [f64; 2]) -> Result<Vec<Value>, String> {
    let px = |k: &str| need(a, k).map(|v| v * K);
    let one = |v: Value| Ok(vec![v]);
    let poly = |seed: &mut u64, p: &[Pt]| edit::polyline(seed, p, true, "outside");
    let drag = |seed: &mut u64, tool: Tool, o: &drawtools::Opts, from: [f64; 2], to: [f64; 2]| match drawtools::finish_drag(seed, tool, o, from, to, false, false) {
        drawtools::Made::Shapes(v) if !v.is_empty() => Ok(v),
        _ => Err("these sizes do not give a shape".to_string()),
    };
    let mut o = drawtools::Opts::default();
    // Mittelpunkt und Spitze in Richtung `angle` (90 = nach oben)
    let round = || -> Result<([f64; 2], [f64; 2]), String> {
        let (c, r, w) = ([px("cx")?, px("cy")?], pos(a, "r")? * K, within(a, "angle", 90.0, -360.0, 360.0)?.to_radians());
        Ok((c, [c[0] + r * w.cos(), c[1] + r * w.sin()]))
    };
    let corner = || -> Result<([f64; 2], [f64; 2]), String> {
        let (x, y) = (px("x")?, px("y")?);
        Ok(([x, y], [x + pos(a, "width")? * K, y + pos(a, "height")? * K]))
    };
    match s(a, "type").unwrap_or("") {
        "rect" => {
            let (p, q) = corner()?;
            let r = within(a, "radius", 0.0, 0.0, MAX_MM)? * K;
            one(poly(seed, &shapes::make_rect_points(p[0], p[1], q[0], q[1], r.min((q[0] - p[0]).min(q[1] - p[1]) / 2.0))))
        }
        "circle" => one(edit::circle(seed, px("cx")?, px("cy")?, pos(a, "r")? * K)),
        "ellipse" => one(poly(seed, &shapes::make_ellipse_points(px("cx")?, px("cy")?, pos(a, "width")? * K / 2.0, pos(a, "height")? * K / 2.0))),
        "polygon" => {
            let (c, q) = round()?;
            o.polygon_sides = within(a, "sides", 6.0, 3.0, 100.0)?.round();
            drag(seed, Tool::Polygon, &o, c, q)
        }
        "star" => {
            let (c, q) = round()?;
            (o.star_tips, o.star_inner) = (within(a, "tips", 5.0, 3.0, 100.0)?.round(), within(a, "inner_percent", 50.0, 5.0, 95.0)?);
            drag(seed, Tool::Star, &o, c, q)
        }
        "slot" => {
            let (p, q) = corner()?;
            drag(seed, Tool::Slot, &o, p, q)
        }
        "ring" => {
            let (c, q) = round()?;
            o.ring_wall = pos(a, "wall")?;
            drag(seed, Tool::Ring, &o, c, q)
        }
        "line" => {
            let (p, q) = ([px("x1")?, px("y1")?], [px("x2")?, px("y2")?]);
            edit::line_shape(seed, &[p, q], false).filter(|_| p != q).ok_or("the line has no length".to_string()).and_then(one)
        }
        "arc" => {
            let v = drawtools::arc(seed, [px("x1")?, px("y1")?], [px("x2")?, px("y2")?], [px("xm")?, px("ym")?]);
            if shapes::arc_geometry(&v).is_none() { Err("the three points lie on a straight line".into()) } else { one(v) }
        }
        "polyline" => {
            let list = a["points"].as_array().ok_or("\"points\" is missing")?;
            if list.len() > MAX_POINTS {
                return Err(format!("at most {MAX_POINTS} points"));
            }
            let mut p = list.iter().map(point).collect::<Result<Vec<_>, _>>()?;
            // letzter Punkt = erster Punkt heißt geschlossen
            let same = p.len() > 3 && p.first() == p.last();
            if same {
                p.pop();
            }
            edit::line_shape(seed, &p, yes(a, "closed", same)).ok_or("a line needs 2 points, a closed one 3".to_string()).and_then(one)
        }
        "svg" => {
            let t = s(a, "svg").ok_or("\"svg\" is missing")?;
            let mut out = crate::import::import(tx, "claude.svg", t.as_bytes(), bed, seed)?.shapes;
            let b = shapes::group_bounds(&out).ok_or("nothing to draw in this SVG")?;
            let (dx, dy) = (f(a, "x")?.map_or(0.0, |x| x * K - b.min_x), f(a, "y")?.map_or(0.0, |y| y * K - b.min_y));
            out.iter_mut().for_each(|v| shapes::translate_shape(v, dx, dy));
            Ok(out)
        }
        "text" => {
            let p = text_params(a)?;
            let (t, missing) = fontlib::trace(&p, true).map_err(|e| font_error(&e))?;
            if missing {
                return Err(format!("there is no font \"{}\" (see list_fonts)", p.font));
            }
            let out = crate::textshape::text_shapes(&p, &t, px("x")?, px("y")?, None, seed);
            if out.is_empty() { Err("the text has no lines".into()) } else { Ok(out) }
        }
        t => Err(format!("unknown type \"{t}\"")),
    }
}
fn font_error(e: &fontlib::Fail) -> String {
    match e {
        fontlib::Fail::Pending => "the fonts of this computer are still being read, try again".into(),
        fontlib::Fail::NoFonts => "the fonts of the program were not found".into(),
        fontlib::Fail::Load(e) => format!("the font cannot be read: {e}"),
    }
}
fn text_params(a: &Value) -> Result<TextParams, String> {
    let t = s(a, "text").filter(|t| t.chars().count() <= 2000).ok_or("\"text\" is missing or too long")?;
    let v = json!({ "text": t, "font": s(a, "font"), "heightMm": within(a, "height", 20.0, 0.5, 2000.0)?, "bold": yes(a, "bold", false), "italic": yes(a, "italic", false),
        "align": s(a, "align"), "lineSpacing": within(a, "line_spacing_percent", 170.0, 50.0, 1000.0)? });
    Ok(TextParams::from_json(&v))
}

// ------------------------------------------------------------------ Befehle

/// (Name, was er tut, Werte). Jeder steht einzeln in `run_cmd`
const COMMANDS: &[(&str, &str, &str)] = &[
    ("union", "Join overlapping closed shapes into one outline", ""),
    ("subtract", "Cut the other shapes out of the bottom one (the first in the drawing)", ""),
    ("intersect", "Keep only the area all shapes share", ""),
    ("split_by_line", "Divide a closed shape along an open line that crosses it", ""),
    ("weld_score", "Merge overlapping parts into one cut contour, visible transitions become score lines", ""),
    ("join_lines", "Join open lines whose ends meet", ""),
    ("explode", "Split outlines into single lines", ""),
    ("split_parts", "Every outer contour with its holes becomes a part (group) of its own", ""),
    ("to_path", "Turn circles and arcs into lines with points", ""),
    ("group", "Put the shapes into one group", ""),
    ("ungroup", "Dissolve groups", ""),
    ("align", "Align several parts with each other, or one part with the bed", "to: left | right | center_x | top | bottom | center_y"),
    ("distribute", "Equal gaps between at least three parts", "axis: x | y"),
    ("duplicate", "One copy 5 mm beside the original", ""),
    ("fill_copies", "Several copies side by side on the bed", "count (default 4) or fill: true for as many as fit, gap mm (5), margin mm (5)"),
    ("array", "Grid or circle of copies that stays editable as a pattern", "kind: grid | brick | honey | polar; cols (3), rows (2), gap_x (5), gap_y (5) mm, spacing: gap | pitch; for polar: count (6), total degrees (360), rotate (true), cx, cy mm"),
    ("copies_on_path", "Copies of the parts along a line: select the line and the parts", "count (8), rotate (true), remove_path (true)"),
    ("pattern_fill", "Fill a closed shape with copies of a small one: select both", "gap_x (3), gap_y (3) mm, brick (false), clip (false)"),
    ("offset", "Parallel outline at a distance", "distance mm (2), direction: out | in | both (open lines always get both sides), delete_original (false)"),
    ("fillet", "Round or bevel all corners", "radius mm (3), chamfer (false)"),
    ("dogbone", "Room in inner corners for a round cutter", "kind: dogbone | tbone, radius mm of the cutter (1.5), extra mm (0.05)"),
    ("thickness", "Fit slots and tabs to another material thickness", "from mm, to mm, tolerance mm (0.25), kerf mm (0)"),
    ("scale", "Enlarge or shrink around the middle", "factor"),
    ("shear", "Slant", "x_degrees (0), y_degrees (0)"),
    ("simplify", "Fewer points in lines", "tolerance mm (0.05)"),
    ("remove_duplicates", "Remove lines that lie on top of each other", "tolerance mm (0.01)"),
    ("heal", "Close small gaps in outlines", "tolerance mm (0.1)"),
    ("perforate", "Turn lines into dashes for tearing or bending", "cut mm (5), gap mm (1)"),
    ("centre_line", "Outlines become a line along the middle of every stroke", ""),
    ("reverse", "Reverse the direction of the lines", ""),
    ("toolpath", "Give the shapes a suitable toolpath: part and hole look at which shape lies inside which", "kind: auto | part | hole | engrave | pocket | vcarve | drill | face | tslot"),
    ("to_front", "Last in the order", ""),
    ("to_back", "First in the order", ""),
    ("nest", "Lay the parts close together on the sheet so that nothing overlaps, for example after a generator whose parts go past the bed", "gap mm (3), margin mm (3), turn: none | 90 | 45 | auto (90), spread (true): what does not fit goes to further beds; false: it stays where it is"),
    ("place_free", "Move the parts to a free place on the sheet", ""),
    ("text_on_path", "Text along a curve: select one curve", "text, height mm (20), font, bold, italic, side: above | below, anchor: start | center | end, offset mm (0), flip (false), delete_path (false)"),
    ("text_in_shape", "Fill a closed shape with text", "text, font, bold, italic, height mm (without it: as large as possible), margin mm (2), align: fill | center | left | right, repeat (false), delete_shape (false)"),
    ("warp", "Bend text or shapes; the result stays editable. For fill and along select the closed shape, the line or the two lines too", "kind: arc | arch | wave | wedge | bulge | twist | fill | along (arc), arc: angle degrees (120, minus = downwards); arch: arch % of the height (50), archEdge: both | top | bottom | mirror; wave: wave % (25), waves (1), shift % (0), waveEdge like archEdge; wedge: wedge % (40), dir: up | side | base; bulge: bulge % (60); twist: twist degrees (60); fill: margin mm (2), ends % (30); along: sit: on | mid | under, gap mm (0), fit (false), align: start | center | end, flip (false); delete_shape (false)"),
    ("stencil_bridges", "Bridges for loose middle pieces of a stencil", "width mm (2), count 1-4 (1)"),
];

type Out<'a> = (&'a mut Vec<Value>, &'a mut Sel, &'a mut u64);

/// Befehl an den Formen; Ok(None) = kein Befehl dieser Art (dann `App::run_cmd`)
fn shape_cmd(name: &str, p: &Value, (list, sel, seed): Out, ctx: &ec::Ctx) -> Result<Option<Vec<Msg>>, String> {
    // „geht nicht“ sagen, wo die Oberfläche das Fenster gar nicht erst aufmacht
    let ok = |good: bool, what: &str| if good { Ok(()) } else { Err(what.to_string()) };
    let shape = |good: bool| ok(good, "the shapes do not fit this command");
    Ok(Some(match name {
        "union" | "subtract" | "intersect" => {
            ok(sel.len() >= 2, "needs at least two shapes")?;
            ec::combine(list, sel, seed, name)
        }
        "split_by_line" => ec::split_by_line(list, sel, seed),
        "weld_score" => ec::weld_score(list, sel, seed, ctx),
        "join_lines" => ec::join_lines(list, sel, seed),
        "explode" => ec::explode(list, sel, seed),
        "split_parts" => ec::split_parts(list, sel, seed),
        "distribute" => {
            let x = one_of(p, "axis", &["x", "y"], "x")? == "x";
            ec::distribute(list, sel, x)
        }
        "duplicate" => crate::dupwin::duplicate_once(list, sel, seed),
        "array" => {
            let c = ec::array_center(list, sel).unwrap_or_default();
            let o = ec::ArrayOpts {
                kind: one_of(p, "kind", &["grid", "brick", "honey", "polar"], "grid")?.into(),
                cols: within(p, "cols", 3.0, 1.0, 200.0)?.round(),
                rows: within(p, "rows", 2.0, 1.0, 200.0)?.round(),
                spacing: one_of(p, "spacing", &["gap", "pitch"], "gap")?.into(),
                gap_x: f(p, "gap_x")?.unwrap_or(5.0),
                gap_y: f(p, "gap_y")?.unwrap_or(5.0),
                count: within(p, "count", 6.0, 1.0, 1000.0)?.round(),
                total: within(p, "total", 360.0, -360.0, 360.0)?,
                rotate: yes(p, "rotate", true),
                cx: f(p, "cx")?.unwrap_or(c.0),
                cy: f(p, "cy")?.unwrap_or(c.1),
            };
            let n = if o.kind == "polar" { o.count } else { o.cols * o.rows };
            ok(n * sel.len() as f64 <= MAX_SHAPES as f64, "too many copies")?;
            crate::patterns::create(list, sel, seed, &o)
        }
        "copies_on_path" => {
            shape(ec::path_and_parts(list, sel).is_some())?;
            let n = within(p, "count", 8.0, 1.0, 1000.0)?.round();
            ok(n * sel.len() as f64 <= MAX_SHAPES as f64, "too many copies")?;
            crate::patterns::create_path(list, sel, seed, n, yes(p, "rotate", true), yes(p, "remove_path", true))
        }
        "pattern_fill" => {
            ok(sel.len() >= 2, "needs a closed shape and a small one")?;
            ec::pattern(list, sel, seed, within(p, "gap_x", 3.0, 0.0, 1000.0)?, within(p, "gap_y", 3.0, 0.0, 1000.0)?, yes(p, "brick", false), yes(p, "clip", false))
        }
        "offset" => {
            let (d, dir, del) = (within(p, "distance", 2.0, 0.001, 1000.0)?, one_of(p, "direction", &["out", "in", "both"], "out")?, yes(p, "delete_original", false));
            let closed = sel.iter().any(|&i| shapes::is_closed_shape(&list[i]));
            let open: Vec<Value> = sel.iter().filter(|&&i| ec::is_open_line(&list[i])).map(|&i| list[i]["id"].clone()).collect();
            shape(closed || !open.is_empty())?;
            let mut m = Vec::new();
            if closed {
                m.extend(ec::offset_closed(list, sel, seed, d, dir, del));
            }
            if !open.is_empty() {
                m.extend(ec::offset_open(list, sel, seed, &open, d, None, del, closed));
            }
            m
        }
        "fillet" => {
            shape(!ec::fillet_list(list, sel).is_empty())?;
            ec::fillet(list, sel, within(p, "radius", 3.0, 0.01, 1000.0)?, yes(p, "chamfer", false))
        }
        "dogbone" => {
            shape(ec::fix_source(list, sel).is_some())?;
            let o = ec::BoneOpts {
                kind: one_of(p, "kind", &["dogbone", "tbone"], "dogbone")?.into(),
                tside: "long".into(),
                radius: within(p, "radius", 1.5, 0.05, 50.0)?,
                extra: within(p, "extra", 0.05, 0.0, 5.0)?,
                max_angle: 100.0,
                min_edge: 0.5,
            };
            ec::dogbone(list, sel, &o)
        }
        "thickness" => {
            shape(ec::fix_source(list, sel).is_some())?;
            let o = ec::ThickOpts { from: pos(p, "from")?, to: pos(p, "to")?, tol: within(p, "tolerance", 0.25, 0.0, 5.0)?, slots: true, tabs: true, holes: true, scale: 100.0, kerf: within(p, "kerf", 0.0, 0.0, 5.0)? };
            ec::thickness(list, sel, &o)
        }
        "scale" => {
            let k = pos(p, "factor")?;
            let b = shapes::group_bounds(&ec::picked(list, sel)).ok_or("nothing to scale")?;
            ok((b.max_x - b.min_x).max(b.max_y - b.min_y) * k <= MAX_MM * K, "the result would be too large")?;
            ec::scale(list, sel, Pt { x: (b.min_x + b.max_x) / 2.0, y: (b.min_y + b.max_y) / 2.0 }, k)
        }
        "shear" => {
            shape(!ec::shear_list(list, sel).is_empty())?;
            let m = ec::SHEAR_MAX_DEG;
            ec::shear(list, sel, within(p, "x_degrees", 0.0, -m, m)?, within(p, "y_degrees", 0.0, -m, m)?)
        }
        "simplify" => {
            shape(!ec::simplify_list(list, sel).is_empty())?;
            ec::simplify(list, sel, within(p, "tolerance", 0.05, 0.001, 10.0)?)
        }
        "remove_duplicates" => {
            shape(ec::dedupe_scope(list, sel).len() >= 2)?;
            ec::dedupe(list, sel, seed, within(p, "tolerance", 0.01, 0.001, 5.0)?)
        }
        "heal" => {
            let ids: Vec<Value> = e2::heal_scope(list, sel).0.iter().map(|&i| list[i]["id"].clone()).collect();
            shape(!ids.is_empty())?;
            e2::heal(list, sel, seed, &ids, within(p, "tolerance", e2::HEAL_TOL, e2::HEAL_MIN, e2::HEAL_MAX)?)
        }
        "perforate" => {
            shape(!ec::perforate_list(list, sel).is_empty())?;
            ec::perforate(list, sel, seed, within(p, "cut", 5.0, 0.1, 1000.0)?, within(p, "gap", 1.0, 0.1, 1000.0)?)
        }
        "centre_line" => crate::centrecmd::apply(list, sel, seed),
        "reverse" => ec::reverse_dir(list, sel, ctx),
        "to_front" | "to_back" => {
            crate::dupwin::reorder(list, sel, name == "to_front");
            Vec::new()
        }
        "text_on_path" => {
            let init = e2::tp_from_selection(list, sel).map_err(|_| "select exactly one curve")?;
            let t = text_params(p)?;
            let mut o = e2::TpFields::of(&init);
            (o.text, o.font, o.height, o.bold, o.italic) = (t.text, t.font, t.height_mm, t.bold, t.italic);
            o.side = one_of(p, "side", &["above", "below"], "above")?.into();
            o.anchor = one_of(p, "anchor", &["start", "center", "end"], "center")?.into();
            (o.offset, o.flip, o.del) = (f(p, "offset")?.unwrap_or(0.0), yes(p, "flip", false), yes(p, "delete_path", false));
            let g = e2::tp_glyphs(&o.text_value(&init), true).map_err(|e| font_error(&e))?;
            let laid = e2::tp_layout(&g, &o, &init);
            let (note, _) = e2::tp_info(&laid, g.missing, &o.font);
            let mut m = e2::tp_apply(list, sel, seed, &init, &o, &laid).map_err(|_| "the text gives no lines")?;
            m.push(note);
            m
        }
        "text_in_shape" => {
            use crate::textfill as tf;
            let auto = f(p, "height")?.is_none();
            let o = tf::Opts { auto, repeat: yes(p, "repeat", false), margin: within(p, "margin", 2.0, 0.0, 500.0)?, align: one_of(p, "align", &tf::ALIGNS, "fill")?.into(), ..Default::default() };
            let (init, mut v) = tf::from_selection(list, sel, &o).map_err(|_| "select closed shapes only")?;
            (v.text, v.o, v.del) = (text_params(p)?, o, yes(p, "delete_shape", false));
            let d = tf::run(&init.rings, &v, true).map_err(|e| font_error(&e))?;
            let (note, _) = tf::info(&d, &v.text.font);
            let mut m = tf::apply(list, sel, seed, &init, &v, &d).map_err(|_| "the text does not fit into the shape")?;
            m.push(note);
            m
        }
        "warp" => {
            use crate::{warp, warpgeo};
            let kind = one_of(p, "kind", &warpgeo::KINDS, "arc")?;
            let (init, mut v) = warp::from_selection(list, sel, &warpgeo::Opts::default()).map_err(|_| "select text or shapes (no pictures)")?;
            // was schon verbogen ist, behält seine Werte, bis hier andere stehen
            v.o = v.o.read(&p.clone()).read(&json!({ "kind": kind }));
            v.del = yes(p, "delete_shape", false);
            let d = warp::run(&init, &v, &|t| crate::fontlib::trace(t, true)).map_err(|e| match e {
                warp::Stop::Font(e) => font_error(&e),
                warp::Stop::Why("wp.needShape") => "select a closed shape or two lines too".into(),
                warp::Stop::Why("wp.needLine") => "select a line or a closed shape too".into(),
                warp::Stop::Why(_) => "the shape is too small".into(),
            })?;
            let note = warp::info(&d, init.skipped).0;
            let mut m = warp::apply(list, sel, seed, &init, &v, &d);
            m.push(note);
            m
        }
        "stencil_bridges" => {
            let src = e2::stencil_source(list, sel).ok_or("needs at least two closed contours")?;
            let o = e2::StbOpts { width: within(p, "width", 2.0, 0.1, 100.0)?, count: within(p, "count", 1.0, 1.0, 4.0)?, outer_is_part: e2::stencil_outer_guess(&src.loops), ..Default::default() };
            let r = e2::stencil_calc(&src.loops, &o);
            let mut m = vec![e2::stencil_info(&src.loops, &o, &r).0];
            m.extend(e2::stencil_apply(list, sel, seed, &src.ids, &r));
            m
        }
        _ => return Ok(None),
    }))
}

// ------------------------------------------------------------------ Generatoren

/// Zahnrad-Fenster: eigener Generator außerhalb der Liste
const GEAR: &str = "gear";

/// Hinweise zu Werten, die man am Namen nicht erkennt
fn hint(key: &str) -> &'static str {
    match key {
        "boxgen" => "type = kind of box; w, d, h = width, depth, height in mm (outside, or inside with inner: true); t = material thickness; finger = width of the fingers; kerf = width of the cut (makes joints tighter); nx, ny = dividers along the width and along the depth (sorting box, jewellery box), insCols, insRows = compartments of the loose insert; insWhat = cells|holes (holes: a rack for drill bits, router bits, pens or batteries instead of compartments, with rackD = hole diameter, rackWeb = wood between the holes, rackH = height, 0 = automatic); lock = 0 or 3–12 (closure in front of hingetop, jewel and chest, on top of the two lids of hingeduo: diameter of the padlock shackle or pin in mm); sideGrip = none|hole|bar (carrying grips on the left and right side, only closed, open, lidbox, pulltop, slide, hingetop, hingeduo, jewel, tray, traylid and chest); window: true with windowRim = border in mm (viewing window with an acrylic pane in the lid, only closed, lidbox, traylid, pulltop, hingetop, jewel, slide and the kits with a lift, hinge or slide lid); pattern = none or a theme such as winter, love, honeycomb or circles, cut as holes, with patternOn = lid|ends|all, patternSize, patternWeb = wood between the holes, patternMid = one big motif in the middle; duoOpen: true = hingeduo without the divider in the middle (automatic with an insert, a tray or hand holes); lift = none|full|half|two (lift-out tray on supports, only open, lidbox, pulltop, hingetop, hingeduo, chest and the kit with a box on top) with liftH, liftCols, liftRows, liftGrip; cellOwn: true with cellX, cellY = own compartment sizes in mm from the left and from the front (0 = shares the rest); wallsOff = wall pieces to leave out, e.g. \"v1.2 h2.1\" (v = wall 1 from the left beside row 2 from the front, h = wall 2 from the front in column 1); sides and radius for round and many-sided boxes; tool = cutter diameter for dogbones (0 = laser). type \"case\" = electronics enclosure: caseBoard = none, uno, nano, pi, zero or own (caseOwnX, caseOwnY = hole spacing), caseScrew = m3, m4 or wood, caseFan = 0, 40, 60, 80, 92, 120 or 140, places = lid, back, left, right, front. type \"caddy\" = bottle and tool carrier: caddyGrip = board or rod, caddyUp = height of the handle above the box edge, caddyRod = rod diameter, caddyCols, caddyRows = compartments, caddyPads = glued plates that make the handle thicker. type \"steps\" = desk organizer whose rows get higher to the back: stepRows = 2–5 rows, stepLow = height of the front row in percent of h, stepCols1 … stepCols5 = compartments in each row from the front. type \"feeder\" = dispenser (filled from above, things slide down a ramp into a tray in front): feedCols = 1–6 chambers, feedTray = depth of the tray, feedLip = height of the front, feedGap = clear opening above the ramp (about three times the size of loose parts), feedAngle = 20–50 degrees, feedLid = true|false; hang and lidGrip work too. type \"kitflat\" = lying kit, a box divided in a plan from above: flatCols, flatRows = compartments; wallsOff and cellOwn as above; flatFill = content per compartment as \"column.row:what\" separated by spaces, columns from the left, rows from the front, counted at the front left cell of joined compartments, what = t3x2 (insert with 3 × 2 small compartments), l3x2 (the same with a lid) or c (just a lid), e.g. \"1.1:t2x2 3.2:c\"; flatLid = none, lift, hinge, duo or slide; flatFixed = dividers glued in (only none, lift, hinge); flatUnder = height of a cabinet with drawers beneath in mm (0 = none, part of h). type \"kit\" = standing cabinet, its values also hold for the part beneath a lying kit: rows, cols; cells = one letter per compartment from the top left row by row (d drawer, o open, l door hinged left, r door hinged right, b two doors); merge = wall pieces to leave out (v = wall 1 from the left beside row 2 from the top, h = shelf 2 from the top in column 1); drx, dry = compartments in every drawer, drDiv = own ones for single drawers, e.g. \"2.1:3x2\"; top = none, open, lift, hinge, duo or slide with toph. base = none, feet, plinth or walls (the walls become the feet) with baseh and baseCut = step, round, bevel or arch. The other values belong to single types.",
        "gear" => "module or belt/chain sets the tooth size, teeth the number; boreD = shaft; pair: true adds the second gear (teeth2).",
        "own" => "A collection of parts with a small formula language; \"what\" picks the part.",
        _ => "",
    }
}

/// Werte von Claude über die Vorgaben legen; Listen werden ganz ersetzt, Unbekanntes bleibt draußen und wird gemeldet
fn merge(base: &mut Value, add: &Map<String, Value>, at: &str, bad: &mut Vec<String>) {
    for (k, v) in add {
        let name = if at.is_empty() { k.clone() } else { format!("{at}.{k}") };
        if NO_SETTING.contains(&k.as_str()) {
            bad.push(format!("{name} (laser power and speed are set by the user)"));
            continue;
        }
        match (base.get_mut(k), v) {
            (Some(b @ Value::Object(_)), Value::Object(o)) => merge(b, o, &name, bad),
            (Some(b), _) => *b = v.clone(),
            // Symbole und Verzierung stehen nicht in den Vorgaben
            (None, _) if [gens::stamp::FIELD, gens::more::FIELD].contains(&k.as_str()) && at.is_empty() => base[k] = v.clone(),
            (None, _) => bad.push(format!("{name} (unknown)")),
        }
    }
}
/// was von den gewünschten Werten nicht gilt (außerhalb der Grenzen, falsche Art)
fn differ(want: &Value, got: &Value, at: &str, out: &mut Vec<String>) {
    let Some(w) = want.as_object() else { return };
    for (k, v) in w.iter().filter(|(k, _)| !NO_SETTING.contains(&k.as_str())) {
        let name = if at.is_empty() { k.clone() } else { format!("{at}.{k}") };
        let Some(g) = got.get(k) else { continue };
        if v.is_object() && g.is_object() {
            differ(v, g, &name, out);
        } else if g != v && g.as_f64().zip(v.as_f64()).is_none_or(|(a, b)| (a - b).abs() > 1e-6) {
            out.push(format!("{name} (used: {g})"));
        }
    }
}

fn gen_of(key: &str) -> Result<Box<dyn gens::Generator>, String> {
    gens::all().into_iter().find(|g| g.key() == key && !NO_GEN.contains(&key)).ok_or_else(|| format!("there is no generator \"{key}\" (see list_generators)"))
}

/// Dateiname aus einem Aufruf: voller Pfad, erlaubte Endung, Ordner vorhanden
fn file_path(a: &Value, ends: &[&str]) -> Result<(PathBuf, String), String> {
    let p = PathBuf::from(s(a, "path").ok_or("\"path\" is missing")?);
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !p.is_absolute() {
        return Err("\"path\" must be a full path".into());
    }
    if !ends.contains(&ext.as_str()) {
        return Err(format!("the file name must end in: {}", ends.join(", ")));
    }
    if !p.parent().is_some_and(Path::is_dir) {
        return Err("this folder does not exist".into());
    }
    Ok((p, ext))
}

impl App {
    /// ein Werkzeug ausführen. Err = Text für Claude, die Zeichnung ist dann wie vorher
    pub(crate) fn mcp_call(&mut self, name: &str, args: &Value) -> Result<Answer, String> {
        let Some(d) = defs().into_iter().find(|d| d.name == name) else { return Err("unknown tool".into()) };
        let empty = json!({});
        let a = if args.is_object() { args } else { &empty };
        if let Some(k) = a.as_object().into_iter().flatten().map(|x| x.0).find(|k| d.props.get(k.as_str()).is_none()) {
            return Err(format!("{name} has no parameter \"{k}\""));
        }
        // der Faden der Oberfläche muss für „Stopp“ frei bleiben, und unter einem Auftrag ändert sich keine Zeichnung
        if d.kind == Kind::Work && self.motion_now() {
            return Err("A machine is working or a start is being prepared. Designs can be changed again when it has finished.".into());
        }
        if d.kind == Kind::Read {
            if yes(a, "points", false) && self.motion_now() {
                return Err("A machine is working or a start is being prepared. The points can be read again when it has finished.".into());
            }
            return self.guarded(name, a).map(|v| Answer { text: v.to_string(), png: None });
        }
        let undo = matches!(name, "undo" | "redo");
        let (mut was, sel, lines) = (self.project.clone(), self.ed.sel.clone(), self.rest.repeat.added);
        let old = (!undo).then(|| self.ed.set_aside());
        let r = self.guarded(name, a);
        if r.is_err() && !undo {
            std::mem::swap(&mut self.project, &mut was);
            self.ed.reset_steps();
        }
        if !undo && r.is_ok() {
            self.keep_layers(&was);
        }
        if let Some(old) = old {
            self.ed.squash(old);
        }
        match r {
            Err(e) => {
                self.ed.sel = sel;
                self.refresh(false);
                Err(e)
            }
            Ok(mut v) => {
                let png = v.as_object_mut().and_then(|o| o.remove("png")).and_then(|p| p.as_str().map(String::from));
                if name != "view_drawing" {
                    // was die App dazu gemeldet hat (Hinweise, Warnungen), auch an Claude
                    // von hinten gezählt: Die Konsole hebt nur die letzten Zeilen auf, eine volle rutscht vorne nach
                    let n = (self.rest.repeat.added - lines) as usize;
                    let new: Vec<&String> = self.st.log[self.st.log.len().saturating_sub(n)..].iter().take(40).collect();
                    if !new.is_empty() {
                        v["messages"] = json!(new);
                    }
                    self.log(self.tx.tv("nat.mcp.did", &[("what", name.to_string())]));
                }
                Ok(Answer { text: v.to_string(), png })
            }
        }
    }

    /// Leistung und Tempo stellt nur der Nutzer ein: Ebenen, die es vorher gab, bleiben, wie sie waren (Generatoren setzen
    /// gleichnamige Ebenen sonst auf ihre Vorgaben); neue dürfen dazukommen
    fn keep_layers(&mut self, was: &Project) {
        let old = was.data.get("laserLayers").and_then(Value::as_array);
        let Some(now) = self.project.data.get_mut("laserLayers").and_then(Value::as_array_mut) else { return };
        for o in old.into_iter().flatten() {
            if let Some(l) = now.iter_mut().find(|l| l["id"] == o["id"]) {
                *l = o.clone();
            }
        }
    }

    /// ein Fehler in einer Rechnung beendet nur diesen Aufruf, nicht das Programm (offene Zeichnung, laufende Verbindung)
    fn guarded(&mut self, name: &str, a: &Value) -> Res {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.mcp_do(name, a))).unwrap_or_else(|_| Err("this could not be calculated".into()))
    }

    fn mcp_do(&mut self, name: &str, a: &Value) -> Res {
        match name {
            "get_drawing" => self.t_get(a),
            "view_drawing" => self.t_view(a),
            "add_shapes" => self.t_add(a),
            "change_shapes" => self.t_change(a),
            "delete_shapes" => {
                self.t_pick(a, true)?;
                let n = self.ed.sel.len();
                self.ed.delete(&mut self.project);
                self.refresh(false);
                Ok(json!({ "deleted": n }))
            }
            "select_shapes" => {
                self.ed.sel.clear();
                self.t_pick(a, false)?;
                Ok(json!({ "selected": self.ed.sel.len() }))
            }
            "list_commands" => Ok(COMMANDS.iter().map(|(n, t, p)| json!({ "command": n, "does": t, "params": p })).collect()),
            "run_command" => self.t_command(a),
            "list_fonts" => Ok(fontlib::bundled().iter().map(|b| json!({ "font": b.family, "kind": b.cat })).collect()),
            "list_generators" => {
                let mut l: Vec<Value> = gens::all().iter().filter(|g| !NO_GEN.contains(&g.key())).map(|g| json!({ "generator": g.key(), "title": self.tx.t(g.title_key()) })).collect();
                l.push(json!({ "generator": GEAR, "title": self.tx.t("gear.title") }));
                Ok(l.into())
            }
            "describe_generator" => self.t_describe(s(a, "generator").unwrap_or("")),
            "run_generator" => self.t_generator(a),
            "list_nodes" => self.t_nodes(a),
            "get_node_graph" => {
                let mut seed = self.seed | 1;
                let g = match s(a, "template") {
                    Some(t) => template(t, &mut seed)?,
                    None => crate::ngwin::initial_graph(&self.project, None, &mut seed),
                };
                Ok(lean(serde_json::to_value(g).unwrap_or_default()))
            }
            "run_node_graph" => self.t_graph(a),
            "undo" | "redo" => {
                let n = within(a, "steps", 1.0, 1.0, 50.0)? as usize;
                let (was, mode) = (self.ed.pos, self.project.bed_mode(self.project.active).to_string());
                let to = if name == "undo" { was.saturating_sub(n) } else { was + n };
                if self.ed.beds_on_way(to).into_iter().any(|i| self.project.bed_mode(i) != mode) {
                    return Err("one of these steps belongs to a bed with another machine type; ask the user to do it in the app".into());
                }
                self.history_to(to);
                Ok(json!({ "steps": self.ed.pos.abs_diff(was), "shapes_on_bed": self.project.shapes().len() }))
            }
            "switch_bed" => {
                let (n, mode) = (self.project.beds.len(), self.project.bed_mode(self.project.active).to_string());
                let i = if yes(a, "new", false) { if n >= 100 { return Err("there are already 100 beds".into()) } else { self.project.add_bed() } } else { (within(a, "bed", 0.0, 1.0, n as f64)? as usize) - 1 };
                if self.project.bed_mode(i) != mode {
                    return Err("this bed is for another machine type; only the user can switch that in the app".into());
                }
                self.bed_switch(i);
                self.t_get(&json!({}))
            }
            "import_file" => {
                let (p, _) = file_path(a, &crate::import::VECTOR)?;
                if std::fs::metadata(&p).map_err(|e| e.to_string())?.len() > 50_000_000 {
                    return Err("the file is too large".into());
                }
                let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
                let file = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let out = crate::import::import(&self.tx, &file, &bytes, self.project.bed, &mut self.seed)?;
                self.ed.add(&mut self.project, out.shapes);
                out.lines.into_iter().for_each(|l| self.log(l));
                self.t_done()
            }
            "export_file" => {
                let (p, ext) = file_path(a, &crate::exportwin::FORMATS)?;
                if p.exists() && !yes(a, "overwrite", false) {
                    return Err("this file already exists".into());
                }
                let was = self.ed.sel.clone();
                let all = a.get("ids").is_none_or(Value::is_null);
                if !all {
                    self.t_pick(a, true)?;
                }
                let got = self.export_data(&ext, all);
                self.ed.sel = was;
                let (data, skipped, n) = got.ok_or("there is nothing to export")?;
                crate::projsafe::write_atomic(&p, data.as_bytes())?;
                Ok(json!({ "file": p.to_string_lossy(), "shapes": n, "skipped_images": skipped }))
            }
            "save_project" => {
                let p = match s(a, "path") {
                    Some(_) => file_path(a, &["cncc"])?.0,
                    None => self.path.clone().filter(|p| p.extension().is_some_and(|e| e == "cncc")).ok_or("the project has no file yet: \"path\" is needed")?,
                };
                if p.exists() && self.path.as_ref() != Some(&p) && !yes(a, "overwrite", false) {
                    return Err("this file already exists".into());
                }
                self.save_to(p.clone())?;
                Ok(json!({ "file": p.to_string_lossy() }))
            }
            _ => Err("unknown tool".into()),
        }
    }

    /// Kennungen → Auswahl (mit ganzen Gruppen); `some` = mindestens eine
    fn t_pick(&mut self, a: &Value, some: bool) -> Result<(), String> {
        let list = a["ids"].as_array().ok_or("\"ids\" must be a list of shape ids")?;
        let mut set = BTreeSet::new();
        for id in list {
            let i = self.project.shapes().iter().position(|x| x["id"] == *id).ok_or_else(|| format!("there is no shape {id} on the active bed"))?;
            if crate::laserview::frozen(&self.project.shapes()[i]) {
                return Err(format!("shape {id} is on a hidden or locked drawing layer or laser layer"));
            }
            set.insert(i);
        }
        if some && set.is_empty() {
            return Err("\"ids\" is empty".into());
        }
        self.ed.sel = Editor::with_groups(&self.project, &set);
        Ok(())
    }

    /// Antwort nach einer Änderung: was jetzt ausgewählt ist
    fn t_done(&mut self) -> Res {
        self.refresh(false);
        let list: Vec<Value> = self.ed.selected(&self.project).into_iter().cloned().collect();
        let mut v = json!({ "shapes": list.len(), "ids": list.iter().take(200).map(|x| x["id"].clone()).collect::<Vec<_>>() });
        if let Some(b) = shapes::group_bounds(&list) {
            v["bounds"] = Value::Object(box_json(&b));
            let e = 1e-6;
            if b.min_x < -e || b.min_y < -e || b.max_x > self.project.bed[0] * K + e || b.max_y > self.project.bed[1] * K + e {
                v["warning"] = "partly outside the bed".into();
            }
        }
        Ok(v)
    }

    fn t_layers(&self) -> Vec<(String, String)> {
        let l = self.project.data.get("laserLayers").and_then(Value::as_array);
        l.into_iter().flatten().filter_map(|l| Some((s(l, "id")?.to_string(), s(l, "name").unwrap_or("").to_string()))).collect()
    }
    fn t_layer_ids(&self) -> Vec<String> {
        self.t_layers().into_iter().map(|l| l.0).collect()
    }

    fn t_get(&self, a: &Value) -> Res {
        let p: &Project = &self.project;
        let i = match f(a, "bed")? {
            Some(_) => within(a, "bed", 1.0, 1.0, p.beds.len() as f64)? as usize - 1,
            None => p.active,
        };
        let all = &p.beds[i];
        let want: Option<Vec<&Value>> = a["ids"].as_array().map(|l| l.iter().collect());
        let list: Vec<&Value> = all.iter().filter(|x| want.as_ref().is_none_or(|w| w.contains(&&x["id"]))).collect();
        let (from, n) = (within(a, "offset", 0.0, 0.0, 1e5)? as usize, within(a, "limit", 200.0, 1.0, 1000.0)? as usize);
        let show: Vec<Value> = list.iter().skip(from).take(n).map(|x| shape_json(x, yes(a, "points", false))).collect();
        let beds: Vec<Value> = (0..p.beds.len()).map(|k| json!({ "bed": k + 1, "name": p.bed_name(k), "machine_type": p.bed_mode(k), "shapes": p.beds[k].len(), "active": k == p.active })).collect();
        // Laser-Ebenen ohne Haken „Lasern“
        let quiet = crate::laserout::ids(p);
        let sel: Vec<Value> = self.ed.selected(p).iter().take(200).map(|x| x["id"].clone()).collect();
        Ok(json!({
            "file": self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy()),
            "bed_size": { "width": p.bed[0], "height": p.bed[1] }, "beds": beds, "bed": i + 1,
            "laser_layers": self.t_layers().iter().map(|(id, n)| if quiet.contains(id) { json!({ "id": id, "name": n, "not_made": true }) } else { json!({ "id": id, "name": n }) }).collect::<Vec<_>>(),
            "selected": sel, "shape_count": list.len(), "shapes": show,
        }))
    }

    fn t_view(&mut self, a: &Value) -> Res {
        let look = self.line_look();
        let list = self.project.shapes();
        let bed = self.project.bed;
        let area = match a["zoom_ids"].as_array().filter(|l| !l.is_empty()) {
            Some(l) => {
                let some: Vec<Value> = list.iter().filter(|x| l.contains(&x["id"])).cloned().collect();
                mcpdraw::around(&some).ok_or("none of these shapes is on the active bed")?
            }
            None => {
                let pad = bed[0].max(bed[1]) * 0.02;
                [-pad, -pad, bed[0] + 2.0 * pad, bed[1] + 2.0 * pad]
            }
        };
        let shown: Vec<(&Value, [u8; 4])> = list.iter().filter(|x| !crate::drawlayers::hidden(x) && !look.flags(x).hidden).map(|x| (x, look.color(x))).collect();
        let png = mcpdraw::png(&shown, bed, area, within(a, "width", 1000.0, 200.0, 1600.0)? as u32).ok_or("the picture could not be made")?;
        let r = |v: f64| (v * 10.0).round() / 10.0;
        Ok(json!({ "png": png, "shapes": shown.len(), "shown_area": { "x": r(area[0]), "y": r(area[1]), "width": r(area[2]), "height": r(area[3]) },
            "note": "grey frame = bed; colours: outside blue, inside yellow, on-line turquoise, pocket red, vcarve pink, drill green; laser: colour of the layer" }))
    }

    fn t_add(&mut self, a: &Value) -> Res {
        let list = a["shapes"].as_array().filter(|l| !l.is_empty()).ok_or("\"shapes\" is missing")?;
        if list.len() > MAX_SHAPES {
            return Err(format!("at most {MAX_SHAPES} shapes in one call"));
        }
        let layers = self.t_layer_ids();
        let mut all = Vec::new();
        for (i, x) in list.iter().enumerate() {
            let made = build(x, &mut self.seed, &self.tx, self.project.bed).and_then(|mut m| finish_props(&mut m, x, a, &layers).map(|_| m));
            all.extend(made.map_err(|e| format!("shape {}: {e}", i + 1))?);
        }
        if yes(a, "group", false) && all.len() > 1 {
            let g = format!("grp-{}", edit::new_id(&mut self.seed));
            all.iter_mut().for_each(|x| x["groupId"] = json!(g));
        }
        self.t_tslot(&mut all, None);
        self.ed.add(&mut self.project, all);
        self.t_done()
    }

    /// T-Nut: der passende Fräser aus der Bibliothek, wie beim Knopf „T-Nut“
    fn t_tslot(&mut self, list: &mut [Value], sel: Option<Sel>) {
        let sel = sel.unwrap_or_else(|| (0..list.len()).collect());
        if sel.iter().any(|&i| list.get(i).is_some_and(|x| x["millingMode"] == "tslot")) {
            let tools = self.rp_tools();
            for l in crate::rpanel::give_tslot(list, &sel, &tools, None, &self.tx) {
                self.log(l);
            }
        }
    }

    fn t_change(&mut self, a: &Value) -> Res {
        self.t_pick(a, true)?;
        let (ed, p) = (&mut self.ed, &mut self.project);
        match s(a, "mirror") {
            Some("left-right") => ed.transform(p, "mirrorH"),
            Some("up-down") => ed.transform(p, "mirrorV"),
            Some(_) => return Err("\"mirror\" must be left-right or up-down".into()),
            None => {}
        }
        if let Some(r) = f(a, "rotate")? {
            ed.rotate_by(p, [0.5, 0.5], r);
        }
        let size = |k: &str| if a.get(k).is_none_or(Value::is_null) { Ok(None) } else { pos(a, k).map(Some) };
        let (w, h) = (size("width")?, size("height")?);
        if w.is_some() || h.is_some() {
            ed.set_size(p, [0.0, 0.0], w, h, w.is_none() != h.is_none() && yes(a, "keep_ratio", true));
        }
        let (x, y) = (f(a, "x")?, f(a, "y")?);
        if x.is_some() || y.is_some() {
            ed.set_pos(p, [0.0, 0.0], x, y);
        }
        let (dx, dy) = (f(a, "dx")?.unwrap_or(0.0), f(a, "dy")?.unwrap_or(0.0));
        if let Some(b) = ed.bounds(p).filter(|_| dx != 0.0 || dy != 0.0) {
            ed.set_pos(p, [0.0, 0.0], Some(b.min_x / K + dx), Some(b.min_y / K + dy));
        }
        let layers = self.t_layer_ids();
        let mut list = self.project.shapes().to_vec();
        for &i in &self.ed.sel {
            finish_props(&mut list[i..=i], a, &Value::Null, &layers)?;
        }
        if s(a, "mode").is_some() {
            let sel = self.ed.sel.clone();
            self.t_tslot(&mut list, Some(sel));
        }
        self.ed.change(&mut self.project, |shapes, _, _| *shapes = list);
        self.t_done()
    }

    fn t_command(&mut self, a: &Value) -> Res {
        let name = s(a, "command").unwrap_or("");
        let Some((name, _, _)) = COMMANDS.iter().find(|c| c.0 == name) else { return Err(format!("there is no command \"{name}\" (see list_commands)")) };
        if a.get("ids").is_some_and(|v| !v.is_null()) {
            self.t_pick(a, true)?;
        }
        if self.ed.sel.is_empty() {
            return Err("no shapes given and nothing is selected".into());
        }
        let empty = json!({});
        let p = a.get("params").filter(|p| p.is_object()).unwrap_or(&empty);
        self.run_cmd(name, p)?;
        self.t_done()
    }

    fn run_cmd(&mut self, name: &str, p: &Value) -> Result<(), String> {
        match name {
            "group" => self.ed.group(&mut self.project),
            "ungroup" => self.ed.ungroup(&mut self.project),
            "align" => {
                let to = [("left", "alignLeft"), ("right", "alignRight"), ("center_x", "alignCenterH"), ("top", "alignTop"), ("bottom", "alignBottom"), ("center_y", "alignCenterV")];
                let k = one_of(p, "to", &to.map(|t| t.0), "center_x")?;
                self.ed.align(&mut self.project, to.iter().find(|t| t.0 == k).map_or("", |t| t.1));
            }
            "to_path" => self.edit_run(|l, sel, _| {
                crate::basecmd::to_path(l, sel.iter());
                Vec::new()
            }),
            "toolpath" => match one_of(p, "kind", &["auto", "part", "hole", "engrave", "pocket", "vcarve", "drill", "face", "tslot"], "auto")? {
                "auto" => self.edit_run(|l, sel, _| crate::automode::apply(l, sel)),
                k => self.rp_set_path_mode(k),
            },
            "place_free" => self.place_free(),
            "nest" => {
                let o = crate::nestwin::Opts {
                    gap: within(p, "gap", 3.0, 0.0, 500.0)?,
                    margin: within(p, "margin", 3.0, 0.0, 500.0)?,
                    rotate: one_of(p, "turn", &["none", "90", "45", "auto"], "90")?.into(),
                    overflow: yes(p, "spread", true),
                    ..Default::default()
                };
                let before = self.project.beds.clone();
                self.nest_run(o, false);
                // auf mehrere Betten verteilen beginnt den Verlauf sonst neu; hier bleibt es ein Schritt über alle Betten
                if self.project.beds.iter().enumerate().any(|(i, b)| i != self.project.active && before.get(i).map_or(!b.is_empty(), |w| w != b)) {
                    self.ed.reset_steps();
                    self.ed.record_beds(&mut self.project, before);
                }
            }
            "fill_copies" => {
                let (fill, n) = (yes(p, "fill", false), within(p, "count", 4.0, 1.0, 1000.0)?.round());
                let (gap, margin, bed) = (within(p, "gap", 5.0, 0.0, 1000.0)?, within(p, "margin", 5.0, 0.0, 1000.0)?, self.project.bed);
                let st = crate::settings::Settings::load();
                let mode = self.project.bed_mode(self.project.active).to_string();
                let clear = |_: &[&Value]| 0.0;
                let env = crate::nestwin::Env { bed, plate: crate::nestwin::plate(&st, &mode, self.project.active), clearance: &clear };
                let o = crate::nestwin::Opts { gap, margin, ..Default::default() };
                self.edit_run(|l, sel, seed| crate::dupwin::duplicate_many(l, sel, seed, fill, n, bed, gap, margin, false, Some((&o, &env))));
            }
            _ => {
                let ctx = ec::Ctx::of(&self.project);
                let mut r = Ok(None);
                self.ed.change(&mut self.project, |l, sel, seed| r = shape_cmd(name, p, (l, sel, seed), &ctx));
                self.edit_log(r?.ok_or("unknown command")?);
            }
        }
        Ok(())
    }

    fn t_describe(&self, key: &str) -> Res {
        let (defaults, limits, title, desc) = if key == GEAR {
            (serde_json::to_value(gearwin::defaults()).unwrap_or_default(), json!({ "kind": { "options": gearwin::KINDS }, "teeth": { "min": 6, "max": 300 }, "module": { "min": 0.2, "max": 50 },
                "bore": { "options": ["none", "round", "key", "dflat"] }, "belt": { "options": ["gt2", "htd3m", "htd5m", "t5"] } }), "gear.title", None)
        } else {
            let mut g = gen_of(key)?;
            let v: Value = serde_json::from_str(&g.save()).unwrap_or_default();
            let mut l: Map<String, Value> = gens::limits_of(g.as_mut()).into_iter().collect();
            // „keine Grenze“ steht in den Generatoren als größte Zahl
            for o in l.values_mut().filter_map(Value::as_object_mut) {
                o.retain(|_, v| v.as_f64().is_none_or(|v| v.abs() < 1e300));
            }
            (v, Value::Object(l), g.title_key(), g.desc_key())
        };
        let mut out = json!({ "generator": key, "title": self.tx.t(title), "settings": defaults, "limits": limits });
        for k in NO_SETTING {
            out["settings"].as_object_mut().map(|o| o.shift_remove(k));
        }
        if let Some(d) = desc {
            out["about"] = self.tx.t(d).into();
        }
        if !hint(key).is_empty() {
            out["hint"] = hint(key).into();
        }
        // die Karten, die jeder Generator hat (gens/stamp.rs, gens/more.rs)
        if gens::stamp::allowed(key) {
            out["stamps"] = json!({ "about": "optional setting \"stamps\": a list of symbols and texts on the parts; x and y are fractions of the part, part counts from 0",
                "mode": gens::stamp::MODES, "example": [{ "id": "heart", "part": 0, "x": 0.5, "y": 0.5, "size": 20, "mode": "fill" }, { "id": gens::stamp::TEXT, "text": "Emma", "part": 0, "x": 0.5, "y": 0.2, "size": 12, "mode": "fill" }] });
        }
        if gens::stamp::allowed_more(key) {
            let mut l = gens::more::choices();
            l["about"] = "optional setting \"adorn\": a pattern, a line along the edge, holes, numbers and several copies (sets)".into();
            out["adorn"] = l;
        }
        Ok(out)
    }

    fn t_generator(&mut self, a: &Value) -> Res {
        let key = s(a, "generator").unwrap_or("");
        if self.gens.is_open() {
            return Err("a generator window is open in the app; ask the user to close it".into());
        }
        let none = Map::new();
        let want = match a.get("settings").filter(|v| !v.is_null()) {
            None => &none,
            Some(v) => v.as_object().ok_or("\"settings\" must be an object")?,
        };
        let check = yes(a, "only_check", false);
        let mut bad = Vec::new();
        let mode = self.project.bed_mode(self.project.active).to_string();
        let layer = self.project.cut_layer();
        let mut out = if key == GEAR { self.t_gear(want, &mode, layer.as_deref(), check, &mut bad)? } else {
            let mut g = gen_of(key)?;
            let mut v: Value = serde_json::from_str(&g.save()).unwrap_or_default();
            if gens::take_kind(g.as_mut(), want) {
                v = serde_json::from_str(&g.save()).unwrap_or_default();
            }
            merge(&mut v, want, "", &mut bad);
            // eigenes Fenster-Paket: die gemerkten Werte des Nutzers bleiben, wie sie sind
            let mut win = gens::GenWin::new(|_| None);
            win.set_layers(&self.project);
            win.set_bit(self.std_bit());
            win.set_around(gens::around::Around::of(&self.ed.selected(&self.project), self.project.data.get("laserLayers").and_then(Value::as_array).cloned().unwrap_or_default()));
            let c = gens::Ctx { tx: &self.tx, bed: self.project.bed, mode: &mode, tool_d: None };
            let (res, p, used) = win.run_headless(key, &v.to_string(), &c, layer.as_deref(), &mut self.seed).ok_or("this generator cannot be used here")?;
            differ(&Value::Object(want.clone()), &serde_json::from_str(&used).unwrap_or_default(), "", &mut bad);
            let parts: Vec<Value> = res.parts.iter().take(200).map(|p| part_json(&p.label, p.lines.iter().flat_map(|l| &l.pts))).collect();
            let v = json!({ "parts": parts, "part_count": res.parts.len(), "info": res.info, "warnings": res.warn });
            if !res.ok() {
                return Err(format!("the generator gives no parts with these settings: {}", json!({ "info": res.info, "warnings": res.warn, "not_accepted": bad })));
            }
            if !check {
                for (src, x) in p.sources {
                    self.imgs.prime(&src, x);
                }
                if p.kind == "qrCode" {
                    self.qr_placed(&p.settings, false, p.done);
                } else {
                    let made = crate::genpost::finish(p.shapes, p.kind, &p.settings, &mode, &mut self.project, &self.tx, &mut self.seed);
                    self.gen_placed(made, p.kind, &p.settings, false, p.done, p.over.as_ref());
                }
            }
            v
        };
        if !bad.is_empty() {
            out["not_accepted"] = json!(bad);
        }
        if check {
            out["placed"] = false.into();
        } else {
            out["placed"] = self.t_done()?;
        }
        Ok(out)
    }

    fn t_gear(&mut self, want: &Map<String, Value>, mode: &str, layer: Option<&str>, check: bool, bad: &mut Vec<String>) -> Res {
        let mut v = serde_json::to_value(gearwin::defaults()).map_err(|e| e.to_string())?;
        merge(&mut v, want, "", bad);
        let o = gearwin::clamp(&gearwin::load(Some(v.to_string())));
        differ(&Value::Object(want.clone()), &serde_json::to_value(&o).unwrap_or_default(), "", bad);
        let r = crate::geargen::build(&o)?;
        let ctx = gearwin::Ctx { mill: !matches!(mode, "laser" | "plasma" | "plotter"), tool: None, mode: mode.to_string(), bed: self.project.bed };
        let (info, warn) = gearwin::notes(&self.tx, &o, &r, &ctx);
        if !gearwin::ok_of(&r) {
            return Err(format!("no gear with these settings: {}", json!({ "info": info, "warnings": warn })));
        }
        let names = gearwin::labels(&self.tx, &o, &r);
        let list = gearwin::place(&r, self.project.bed, &names, layer, &mut self.seed);
        let out = json!({ "parts": names, "part_count": names.len(), "info": info, "warnings": warn });
        if !check {
            self.ed.add(&mut self.project, list);
        }
        Ok(out)
    }

    fn t_nodes(&self, a: &Value) -> Res {
        let cat = s(a, "category");
        let nodes: Vec<Value> = ngcalc::defs()
            .iter()
            .filter(|d| cat.is_none_or(|c| d.cat == c))
            .map(|d| {
                let ports = |l: &[ngcalc::PortDef]| l.iter().map(|p| (p.name.clone(), json!(p.kind))).collect::<Map<_, _>>();
                let params: Map<String, Value> = d
                    .params
                    .iter()
                    .filter(|p| p.kind != "button")
                    .map(|p| {
                        let mut m = json!({ "kind": p.kind, "default": p.def });
                        if let Some(o) = m.as_object_mut() {
                            for (k, v) in [("min", p.min), ("max", p.max)] {
                                v.map(|v| o.insert(k.into(), json!(v)));
                            }
                            if !p.options.is_empty() {
                                o.insert("options".into(), p.options.iter().map(|x| x.value.clone()).collect());
                            }
                            if p.port {
                                o.insert("also_input".into(), "number".into());
                            }
                        }
                        (p.key.clone(), m)
                    })
                    .collect();
                json!({ "type": d.kind, "category": d.cat, "title": self.tx.t(&format!("ng.n.{}", d.kind)), "does": self.tx.t(&format!("ng.d.{}", d.kind)), "inputs": ports(&d.inputs), "outputs": ports(&d.outputs), "params": params })
            })
            .collect();
        let tpl: Vec<Value> = ngcalc::recipes().iter().map(|r| json!({ "template": r.id, "title": self.tx.t(&format!("ng.tpl.{}", r.id)) })).collect();
        Ok(json!({ "nodes": nodes, "templates": tpl }))
    }

    fn t_graph(&mut self, a: &Value) -> Res {
        let mut seed = self.seed | 1;
        let mut lost = Vec::new();
        let g = match (s(a, "template"), a.get("graph").filter(|g| g.is_object())) {
            (Some(t), _) => template(t, &mut seed)?,
            (None, Some(g)) => {
                let mut g = g.clone();
                let nodes = g["nodes"].as_array_mut().ok_or("the graph has no nodes")?;
                if nodes.len() > 200 {
                    return Err("at most 200 nodes".into());
                }
                for (i, n) in nodes.iter_mut().enumerate() {
                    let o = n.as_object_mut().ok_or("a node must be an object")?;
                    // ohne Lage: nebeneinander, fünf in einer Reihe
                    for (k, v) in [("x", 40.0 + (i % 5) as f64 * 230.0), ("y", 40.0 + (i / 5) as f64 * 260.0)] {
                        if !o.get(k).is_some_and(Value::is_number) {
                            o.insert(k.into(), json!(v));
                        }
                    }
                    // übernommene Formen kommen nur aus der Zeichnung (shape_ids): mitgeschickte könnten eigene Laser-Leistung
                    // oder Fräs-Werte tragen
                    let data = o.get("type").and_then(Value::as_str).and_then(ngcalc::def).into_iter().flat_map(|d| &d.params).filter(|p| p.kind == "data");
                    let data: Vec<String> = data.map(|p| p.key.clone()).collect();
                    let p = o.entry("params").or_insert_with(|| json!({}));
                    for k in data {
                        if p.as_object_mut().and_then(|p| p.shift_remove(&k)).is_some_and(|v| v.is_array() || v.is_object()) {
                            lost.push(format!("node {}: params.{k} (use params.shape_ids with shapes of the drawing)", i + 1));
                        }
                    }
                    if let Some(ids) = p.as_object_mut().and_then(|p| p.shift_remove("shape_ids")) {
                        self.t_pick(&json!({ "ids": ids }), true)?;
                        let sel: Vec<Value> = self.ed.selected(&self.project).into_iter().cloned().collect();
                        p["shapes"] = json!(ngcalc::fresh(&sel, &mut seed));
                    }
                }
                let clean = ngcalc::sanitize(&g);
                let ids = |v: &Value| v["nodes"].as_array().into_iter().flatten().map(|n| (n["id"].clone(), n["type"].clone())).collect::<Vec<_>>();
                let kept = serde_json::to_value(&clean).unwrap_or_default();
                lost.extend(ids(&g).into_iter().filter(|x| !ids(&kept).contains(x)).map(|x| format!("node {} of type {}", x.0, x.1)));
                let links = |v: &Value| v["links"].as_array().cloned().unwrap_or_default();
                let have = links(&kept);
                lost.extend(links(&g).into_iter().filter(|l| !have.iter().any(|h| ["from", "out", "to", "inp"].iter().all(|k| h[k] == l[k]))).map(|l| format!("link {l}")));
                clean
            }
            _ => return Err("\"graph\" or \"template\" is needed".into()),
        };
        if g.nodes.is_empty() {
            return Err(format!("no usable node in the graph, dropped: {}", lost.join("; ")));
        }
        let mut w = crate::ngwin::NgWin::new(g, Vec::new(), seed);
        self.ng_eval(&mut w, true);
        let nodes: Vec<Value> = w
            .g
            .nodes
            .iter()
            .map(|n| {
                let (t, bad) = w.status(n, &self.tx);
                json!({ "id": n.id, "type": n.kind, "result": t, "problem": bad })
            })
            .collect();
        let mut out = json!({ "nodes": nodes });
        if !lost.is_empty() {
            out["dropped"] = json!(lost);
        }
        if yes(a, "only_check", false) {
            out["placed"] = false.into();
        } else {
            self.ng_place(&mut w);
            out["placed"] = self.t_done()?;
            let last = self.mcp.graph.take();
            let kept = self.ng_adopt(&mut w, last.as_deref());
            self.mcp.graph = if kept { serde_json::to_string(&w.g).ok() } else { last };
            out["in_node_editor"] = kept.into();
        }
        self.seed = *w.seed();
        Ok(out)
    }
}

/// Teil eines Generators: Name und Größe
fn part_json<'a>(label: &str, pts: impl Iterator<Item = &'a [f64; 2]>) -> Value {
    let b = pts.fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
    json!({ "name": label, "width": r2(b[2] - b[0]), "height": r2(b[3] - b[1]) })
}

fn template(id: &str, seed: &mut u64) -> Result<ngcalc::Graph, String> {
    if !ngcalc::recipes().iter().any(|r| r.id == id) {
        return Err(format!("there is no template \"{id}\" (see list_nodes)"));
    }
    Ok(ngcalc::recipe_graph(id, seed))
}
/// Graph ohne die übernommenen Formen und Bilder (können sehr groß sein)
fn lean(mut g: Value) -> Value {
    for n in g["nodes"].as_array_mut().into_iter().flatten() {
        for v in n["params"].as_object_mut().into_iter().flatten().map(|x| x.1) {
            match v {
                Value::Array(l) => *v = format!("({} shapes)", l.len()).into(),
                Value::Object(_) => *v = "(data)".into(),
                Value::String(t) if t.len() > 2000 => *v = "(data)".into(),
                _ => {}
            }
        }
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slots::tests::{app, LONG, T};

    fn ask(t: &mut T, name: &str, a: Value) -> Value {
        let r = t.app.mcp_call(name, &a).unwrap_or_else(|e| panic!("{name} {a}: {e}"));
        serde_json::from_str(&r.text).unwrap()
    }
    fn no(t: &mut T, name: &str, a: Value) -> String {
        match t.app.mcp_call(name, &a) {
            Err(e) => e,
            Ok(r) => panic!("{name} {a} worked: {}", r.text),
        }
    }
    fn rects(t: &mut T, list: &[[f64; 4]]) -> Vec<Value> {
        let l: Vec<Value> = list.iter().map(|r| json!({ "type": "rect", "x": r[0], "y": r[1], "width": r[2], "height": r[3] })).collect();
        ask(t, "add_shapes", json!({ "shapes": l }))["ids"].as_array().unwrap().clone()
    }

    /// "it must not start jobs, only designs": the list has nothing for the machine and the code never touches it
    #[test]
    fn nothing_here_reaches_the_machine() {
        let names: Vec<String> = defs().iter().map(|d| d.name.to_string()).chain(COMMANDS.iter().map(|c| c.0.to_string())).collect();
        for n in &names {
            for w in ["machine", "job", "start", "send", "gcode", "jog", "home", "probe", "connect", "spindle", "laser", "flash", "setting", "run_all", "stop", "macro", "wifi"] {
                assert!(!n.contains(w), "{n}");
            }
        }
        for src in [include_str!("mcptools.rs"), include_str!("mcp.rs"), include_str!("mcpdraw.rs"), include_str!("mcpbridge.rs")] {
            // a checkout on Windows may have \r\n
            let src = src.replace("\r\n", "\n");
            let code = src.split("#[cfg(test)]\nmod tests").next().unwrap();
            for w in ["self.link", "self.runner", "self.slots", "self.plot", "self.probe", "self.tc", "self.sp.", "self.fl.", "self.wf.", "store_keys", "start_job", "mode_taken", "ui_command", "edit_command", "a2_command"] {
                assert!(!code.contains(w), "{w}");
            }
        }
        let mut t = app();
        for n in ["start", "connect", "x:toMachine", "page:sim", "mcp_switch"] {
            assert_eq!(no(&mut t, n, json!({})), "unknown tool");
        }
        let id = rects(&mut t, &[[10.0, 10.0, 20.0, 20.0]]);
        for c in ["x:start", "gcode", "testCardRead", "pathmode:part", ""] {
            no(&mut t, "run_command", json!({ "command": c, "ids": id }));
        }
        for g in NO_GEN {
            no(&mut t, "run_generator", json!({ "generator": g }));
            no(&mut t, "describe_generator", json!({ "generator": g }));
            assert!(!ask(&mut t, "list_generators", json!({})).to_string().contains(g));
        }
        // laser power and speed never come from outside
        let r = ask(&mut t, "run_generator", json!({ "generator": "layerOrnament", "settings": { "pow": [100, 100, 100], "engSpeed": 1 } }));
        assert_eq!(r["not_accepted"].as_array().unwrap().len(), 2, "{r}");
    }

    #[test]
    fn rests_while_a_machine_works() {
        let mut t = app();
        let id = rects(&mut t, &[[10.0, 10.0, 20.0, 20.0]]);
        let _b = t.connect("/dev/cu.a");
        t.job(LONG);
        let before = t.app.project.beds.clone();
        for d in defs().iter().filter(|d| d.kind == Kind::Work) {
            assert!(no(&mut t, d.name, json!({})).contains("machine is working"), "{}", d.name);
        }
        assert_eq!(t.app.project.beds, before);
        // reading is fine, and the job goes on
        assert_eq!(ask(&mut t, "get_drawing", json!({}))["shapes"][0]["id"], id[0]);
        assert!(t.app.link.job.is_some() && t.app.link.state == "Run");
    }

    #[test]
    fn every_kind_of_shape() {
        let mut t = app();
        let r = ask(&mut t, "add_shapes", json!({ "mode": "pocket", "depth": 3, "shapes": [
            { "type": "rect", "x": 10, "y": 20, "width": 100, "height": 50, "radius": 5, "mode": "outside" },
            { "type": "circle", "cx": 60, "cy": 45, "r": 10 }, { "type": "ellipse", "cx": 150, "cy": 50, "width": 40, "height": 20 },
            { "type": "polygon", "cx": 150, "cy": 100, "r": 20, "sides": 6 }, { "type": "star", "cx": 200, "cy": 100, "r": 20, "tips": 5 },
            { "type": "slot", "x": 10, "y": 100, "width": 50, "height": 10 }, { "type": "line", "x1": 0, "y1": 0, "x2": 50, "y2": 0 },
            { "type": "arc", "x1": 0, "y1": 150, "xm": 10, "ym": 160, "x2": 20, "y2": 150 }, { "type": "polyline", "points": [[0, 0], [30, 0], [30, 30], [0, 0]] }
        ] }));
        assert_eq!(r["shapes"], 9);
        let l = ask(&mut t, "get_drawing", json!({}))["shapes"].as_array().unwrap().clone();
        let got = |i: usize| ["x", "y", "width", "height"].map(|k| l[i][k].as_f64().unwrap());
        assert_eq!(got(0), [10.0, 20.0, 100.0, 50.0]);
        assert_eq!((&l[0]["mode"], &l[1]["mode"], &l[1]["depth"], &l[8]["closed"]), (&json!("outside"), &json!("pocket"), &json!(3.0), &json!(true)));
        assert_eq!(got(1), [50.0, 35.0, 20.0, 20.0]);
        assert_eq!(got(2), [130.0, 40.0, 40.0, 20.0]);
        assert_eq!(got(5), [10.0, 100.0, 50.0, 10.0]);
        // star and polygon point upwards
        assert!((got(4)[1] + got(4)[3] - 120.0).abs() < 1e-6);
        assert_eq!(t.app.ed.steps().len(), 1, "one call = one step");
        // ring, text and svg
        let r = ask(&mut t, "add_shapes", json!({ "shapes": [{ "type": "ring", "cx": 100, "cy": 100, "r": 20, "wall": 5 }] }));
        assert_eq!((r["shapes"].as_u64(), r["bounds"]["width"].as_f64()), (Some(2), Some(40.0)));
        let r = ask(&mut t, "add_shapes", json!({ "shapes": [{ "type": "text", "text": "Hi", "x": 10, "y": 10, "height": 20 }] }));
        assert!(r["shapes"].as_u64().unwrap() >= 2, "{r}");
        let r = ask(&mut t, "add_shapes", json!({ "shapes": [{ "type": "svg", "x": 5, "y": 6, "svg": "<svg xmlns='http://www.w3.org/2000/svg' width='40mm' height='20mm' viewBox='0 0 40 20'><path d='M0 0 C10 0 30 20 40 20 L0 20 Z'/></svg>" }] }));
        let b = |k: &str| r["bounds"][k].as_f64().unwrap();
        assert!((b("x") - 5.0).abs() < 0.01 && (b("y") - 6.0).abs() < 0.01 && (b("width") - 40.0).abs() < 0.1 && (b("height") - 20.0).abs() < 0.1, "{r}");
    }

    /// a T-slot only works with its own bit: the first one that fits is taken, a chosen one stays
    #[test]
    fn a_t_slot_gets_its_bit() {
        let mut t = app();
        let bit = |id: &str| json!({ "id": id, "name": id, "type": "tslot", "diameter": 12, "neckDia": 6, "headH": 4, "fluteLen": 12 });
        t.app.project.data.insert("tools".into(), json!([bit("mcp-ts-a"), bit("mcp-ts-b")]));
        crate::rpanel::reload();
        let first = t.app.rp_tools().iter().find(|t| crate::tslot::Bit::of(t).is_some()).map(|t| t["id"].clone()).unwrap();
        ask(&mut t, "add_shapes", json!({ "mode": "tslot", "depth": 8, "shapes": [{ "type": "line", "x1": 10, "y1": 10, "x2": 60, "y2": 10 }] }));
        ask(&mut t, "add_shapes", json!({ "mode": "on-line", "shapes": [{ "type": "line", "x1": 10, "y1": 30, "x2": 60, "y2": 30 }] }));
        assert_eq!((&t.app.project.shapes()[0]["toolId"], t.app.project.shapes()[1].get("toolId").filter(|v| **v == first)), (&first, None));
        let id = t.app.project.shapes()[1]["id"].clone();
        ask(&mut t, "change_shapes", json!({ "ids": [id], "mode": "tslot" }));
        assert_eq!(t.app.project.shapes()[1]["toolId"], first);
        t.app.project.shapes_mut()[0]["toolId"] = "mcp-ts-b".into();
        let id = t.app.project.shapes()[0]["id"].clone();
        ask(&mut t, "change_shapes", json!({ "ids": [id], "mode": "tslot", "depth": 9 }));
        assert_eq!(t.app.project.shapes()[0]["toolId"], "mcp-ts-b");
    }

    #[test]
    fn a_failed_call_changes_nothing() {
        let mut t = app();
        let id = rects(&mut t, &[[10.0, 10.0, 20.0, 20.0], [50.0, 10.0, 20.0, 20.0]]);
        ask(&mut t, "change_shapes", json!({ "ids": [id[0]], "dx": 5 }));
        ask(&mut t, "undo", json!({}));
        let (beds, pos) = (t.app.project.beds.clone(), t.app.ed.pos);
        for (n, a) in [
            ("add_shapes", json!({ "shapes": [{ "type": "circle", "cx": 1, "cy": 1, "r": 5 }, { "type": "circle", "cx": 1, "cy": 1, "r": -5 }] })),
            ("add_shapes", json!({ "shapes": [{ "type": "blob" }] })),
            ("add_shapes", json!({ "shapes": [{ "type": "rect", "x": 0, "y": 0, "width": 1e300, "height": 5 }] })),
            ("add_shapes", json!({ "shapes": [{ "type": "text", "text": "a", "x": 0, "y": 0, "font": "No Such Font 123" }] })),
            ("change_shapes", json!({ "ids": id, "dx": 5, "mode": "burn" })),
            ("change_shapes", json!({ "ids": id, "x": 5, "layer": "nope" })),
            ("change_shapes", json!({ "ids": ["nope"], "x": 5 })),
            ("delete_shapes", json!({ "ids": [] })),
            ("run_command", json!({ "command": "offset", "ids": id, "params": { "distance": -3 } })),
            ("run_generator", json!({ "generator": "nope" })),
            ("get_drawing", json!({ "bad": 1 })),
            ("switch_bed", json!({ "bed": 9 })),
        ] {
            no(&mut t, n, a);
            assert_eq!((&t.app.project.beds, t.app.ed.pos), (&beds, pos), "{n}");
        }
        assert!(t.app.ed.can_redo(), "the undone step can still come back");
        ask(&mut t, "redo", json!({}));
        assert_eq!(ask(&mut t, "get_drawing", json!({ "ids": [id[0]] }))["shapes"][0]["x"], 15.0);
    }

    #[test]
    fn many_changes_are_one_step() {
        let mut t = app();
        let id = rects(&mut t, &[[10.0, 10.0, 40.0, 20.0]]);
        let was = t.app.project.beds.clone();
        ask(&mut t, "change_shapes", json!({ "ids": id, "rotate": 90, "width": 40, "x": 100, "y": 50, "dx": 1, "mode": "inside", "depth": 6 }));
        let s = ask(&mut t, "get_drawing", json!({}))["shapes"][0].clone();
        assert_eq!(["x", "y", "width", "height", "depth"].map(|k| s[k].as_f64().unwrap()), [101.0, 50.0, 40.0, 80.0, 6.0]);
        assert_eq!((s["mode"].as_str(), t.app.ed.steps().len()), (Some("inside"), 2));
        ask(&mut t, "undo", json!({}));
        assert_eq!(t.app.project.beds, was);
        // the user's own undo in the app does the same
        t.app.ed.redo(&mut t.app.project);
        t.app.ed.undo(&mut t.app.project);
        assert_eq!(t.app.project.beds, was);
        ask(&mut t, "delete_shapes", json!({ "ids": id }));
        assert_eq!(t.app.project.shapes().len(), 0);
        t.app.ed.undo(&mut t.app.project);
        assert_eq!(t.app.project.beds, was);
    }

    #[test]
    fn every_command_in_the_list_runs() {
        let mut t = app();
        for (n, _, _) in COMMANDS {
            ask(&mut t, "add_shapes", json!({ "shapes": [
                { "type": "rect", "x": 20, "y": 20, "width": 100, "height": 60 }, { "type": "rect", "x": 100, "y": 40, "width": 60, "height": 60 }] }));
            let two: Vec<Value> = t.app.ed.selected(&t.app.project).iter().map(|s| s["id"].clone()).collect();
            let more = ask(&mut t, "add_shapes", json!({ "shapes": [
                { "type": "line", "x1": 0, "y1": 50, "x2": 200, "y2": 50 }, { "type": "rect", "x": 30, "y": 30, "width": 5, "height": 5 }, { "type": "rect", "x": 50, "y": 150, "width": 20, "height": 20 }] }))["ids"].as_array().unwrap().clone();
            let (line, small, far) = (more[0].clone(), more[1].clone(), more[2].clone());
            let (ids, p) = match *n {
                "split_by_line" => (json!([two[0], line]), json!({})),
                "copies_on_path" => (json!([line, small]), json!({ "count": 4 })),
                "pattern_fill" => (json!([two[0], small]), json!({})),
                "distribute" => (json!([two[0], small, far]), json!({})),
                "remove_duplicates" => {
                    let a = ask(&mut t, "add_shapes", json!({ "shapes": [{ "type": "rect", "x": 20, "y": 20, "width": 100, "height": 60 }] }));
                    (json!([two[0], a["ids"][0]]), json!({}))
                }
                "thickness" => (json!([two[0]]), json!({ "from": 60, "to": 61 })),
                "scale" => (json!(two), json!({ "factor": 2 })),
                "shear" => (json!(two), json!({ "x_degrees": 10 })),
                "text_on_path" => (json!([line]), json!({ "text": "Hello" })),
                "text_in_shape" => (json!([two[0]]), json!({ "text": "Hello" })),
                "warp" => (json!([two[0], line]), json!({ "kind": "along", "sit": "mid" })),
                "stencil_bridges" => (json!([two[0], small]), json!({})),
                "ungroup" | "to_path" | "simplify" | "heal" | "explode" | "fillet" | "dogbone" | "offset" | "duplicate" | "array" | "toolpath" | "fill_copies" => (json!([two[0]]), json!({})),
                _ => (json!(two), json!({})),
            };
            let (was, at) = (t.app.project.beds.clone(), t.app.ed.pos);
            let r = t.app.mcp_call("run_command", &json!({ "command": n, "ids": ids, "params": p }));
            // this rectangle has no gap to close
            assert!(r.is_ok() || *n == "heal", "{n}: {:?}", r.err());
            assert!(t.app.ed.pos <= at + 1, "{n}");
            if t.app.ed.pos == at + 1 {
                t.app.ed.undo(&mut t.app.project);
            }
            assert_eq!(t.app.project.beds, was, "{n}: undone in one step");
            let all: Vec<Value> = t.app.project.shapes().iter().map(|s| s["id"].clone()).collect();
            ask(&mut t, "delete_shapes", json!({ "ids": all }));
        }
    }

    /// a template brings its own sizes, given values stay
    #[test]
    fn a_template_brings_its_own_sizes() {
        let mut t = app();
        t.app.project.bed = [900.0, 900.0];
        let mut parts = |s: Value| ask(&mut t, "run_generator", json!({ "generator": "shelf", "settings": s, "only_check": true }))["part_count"].as_u64();
        assert_eq!((parts(json!({ "kind": "grid" })), parts(json!({ "kind": "grid", "rows": 2, "cols": 2 }))), (Some(9), Some(6)));
    }
    #[test]
    fn a_box_with_the_generator() {
        let mut t = app();
        let d = ask(&mut t, "describe_generator", json!({ "generator": "boxgen" }));
        assert!(d["settings"]["w"].is_number() && d["limits"]["type"]["options"].as_array().unwrap().len() > 5, "{d}");
        let set = json!({ "w": 120, "d": 80, "h": 50, "t": 4, "type": "closed", "inner": false, "nonsense": 1, "rows": 99, "kerf": 0 });
        let r = ask(&mut t, "run_generator", json!({ "generator": "boxgen", "settings": set, "only_check": true }));
        assert_eq!((r["part_count"].as_u64(), &r["placed"], t.app.project.shapes().len()), (Some(6), &json!(false), 0), "{r}");
        assert_eq!(r["not_accepted"].as_array().unwrap().len(), 2, "{r}");
        let r = ask(&mut t, "run_generator", json!({ "generator": "boxgen", "settings": set }));
        let size = |p: &Value| (p["width"].as_f64().unwrap().round() as i64, p["height"].as_f64().unwrap().round() as i64);
        assert!(r["parts"].as_array().unwrap().iter().any(|p| [(120, 80), (80, 120)].contains(&size(p))), "{r}");
        // a run of the generator: the user can open it again by double click
        let run = t.app.project.shapes()[0]["gen"].clone();
        assert_eq!((run["type"].as_str().is_some(), run["s"]["w"].as_f64()), (true, Some(120.0)), "{run}");
        assert_eq!(t.app.ed.steps().len(), 1);
        t.app.ed.undo(&mut t.app.project);
        assert!(t.app.project.shapes().is_empty());
    }

    #[test]
    fn every_generator_runs_and_is_one_step() {
        let mut t = app();
        let l = ask(&mut t, "list_generators", json!({}));
        assert!(l.as_array().unwrap().len() >= 28);
        for g in l.as_array().unwrap() {
            let key = g["generator"].as_str().unwrap();
            let d = ask(&mut t, "describe_generator", json!({ "generator": key }));
            assert!(d["settings"].as_object().is_some_and(|o| !o.is_empty()), "{key}");
            assert_ne!(g["title"], json!(""));
            match t.app.mcp_call("run_generator", &json!({ "generator": key })) {
                Ok(_) => {
                    assert_eq!(t.app.ed.steps().len(), 1, "{key}");
                    t.app.ed.undo(&mut t.app.project);
                }
                // needs a picture of the user first
                Err(e) => assert!(key == "birthLetter" || key == "puzzle", "{key}: {e}"),
            }
            assert!(t.app.project.shapes().is_empty(), "{key}");
            t.app.ed.reset_steps();
        }
    }

    /// The G-code of every generator with its default values, for the mill, laser and plasma, has nothing the check would warn
    /// about. A rule must never fire on correct G-code, so a new rule, generator or milling mode shows up here first.
    #[test]
    fn gcode_of_every_generator_is_clean() {
        gcode_of_all(&["mill", "laser", "plasma"], json!({}), &[]);
    }
    /// the same with "finish part by part" (partorder.rs, issue #44)
    #[test]
    fn gcode_of_every_generator_part_by_part_is_clean() {
        // the settings count only together with stored layers (gcode.rs laser_lib)
        let layers = crate::layercuts::run(&serde_json::from_value(json!({ "op": "laserDefaults", "names": ["Engrave", "Mark", "Cut"] })).unwrap()).to_string();
        let split = gcode_of_all(&["laser"], json!({}), &[("cnc_craft_laser_layers", &layers), ("cnc_craft_laser_settings", r#"{"partByPart":true,"avoidCut":true}"#)]);
        assert!(split >= 20, "{split} generators with several parts");
    }
    /// the same with a pattern, a border, holes, numbers and two copies (gens/more.rs)
    #[test]
    fn gcode_of_every_decorated_generator_is_clean() {
        gcode_of_all(&["mill", "laser"], json!({ "adorn": { "pat": "love", "patSize": 14, "line": "double", "hole": "two", "num": true, "sets": 2 } }), &[]);
        gcode_of_all(&["laser", "plasma"], json!({ "adorn": { "pat": "sea", "patMode": "cut", "patSize": 20, "patWeb": 5, "hole": "four", "sets": 3 } }), &[]);
    }
    fn gcode_of_all(modes: &[&str], settings: Value, stored: &[(&str, &str)]) -> usize {
        let mut split = 0;
        let st = crate::settings::Settings::from_map(stored.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect());
        let tx = crate::texts::Texts::new("en");
        let (mut found, mut made) = (vec![], vec![0; modes.len()]);
        for (i, &mode) in modes.iter().enumerate() {
            let mut t = app();
            t.app.project.data.insert("machineMode".into(), json!(mode));
            for g in ask(&mut t, "list_generators", json!({})).as_array().unwrap() {
                let key = g["generator"].as_str().unwrap();
                // birthLetter and puzzle need a picture first (see above)
                if t.app.mcp_call("run_generator", &json!({ "generator": key, "settings": settings })).is_err() {
                    continue;
                }
                assert_eq!(t.app.project.bed_mode(t.app.project.active), mode);
                let job = crate::gcode::Job { project: &t.app.project, settings: &st, tx: &tx, grbl: None };
                let m = job.make().unwrap_or_else(|r| panic!("{mode} {key}: refused {r:?}"));
                if let Some(code) = &m.gcode {
                    made[i] += 1;
                    split += code.contains("(--- part 1/") as usize;
                    let o = json!({ "kind": mode, "sMax": crate::gcode::s_max_now(&t.app.project, &st, &tx, None), "knife": crate::run::knife_text(&tx) });
                    let l = crate::gcodelint::lint_gcode(code, &serde_json::from_value(o).unwrap());
                    if let Some(f) = l.as_array().unwrap().first() {
                        found.push(format!("{mode} {key}: {} findings, first {f}", l.as_array().unwrap().len()));
                    }
                    // the same turned for a part that lies crooked (turnjob.rs): nothing is refused, no line is added or lost
                    let lines: Vec<String> = code.lines().map(String::from).collect();
                    match crate::turnjob::turn(&lines, 3.0, [0.0; 2]) {
                        Ok(t) if t.len() == lines.len() => {}
                        r => found.push(format!("{mode} {key}: turned {r:.200?}")),
                    }
                    // the dry run (dryrun.rs) takes every program and never switches a tool on or moves down
                    let sent = crate::run::job_lines(code);
                    match crate::dryrun::dry_run(&sent, Some(-1000.0), "G54") {
                        Ok(d) if d.lines.iter().filter(|l| l.contains('Z')).count() == d.top.is_some() as usize && !d.lines[2..].iter().any(|l| l.contains('M') || l.contains('S')) => {}
                        Ok(_) => found.push(format!("{mode} {key}: dry run keeps too much")),
                        Err(e) => found.push(format!("{mode} {key}: no dry run {e:?} {}", if let crate::dryrun::No::Line(i) = e { &sent[i] } else { "" })),
                    }
                }
                t.app.ed.undo(&mut t.app.project);
                t.app.ed.reset_steps();
                assert!(t.app.project.shapes().is_empty(), "{mode} {key}");
            }
        }
        assert!(found.is_empty(), "{}", found.join("\n"));
        assert!(made.iter().all(|n| *n >= 26), "G-code for {made:?} generators");
        split
    }

    #[test]
    fn node_graphs() {
        let mut t = app();
        let n = ask(&mut t, "list_nodes", json!({}));
        assert!(n["nodes"].as_array().unwrap().len() > 20 && !n["templates"].as_array().unwrap().is_empty());
        for r in ngcalc::recipes() {
            let g = ask(&mut t, "get_node_graph", json!({ "template": r.id }));
            assert!(g["nodes"].as_array().is_some_and(|n| !n.is_empty()), "{}", r.id);
            ask(&mut t, "run_node_graph", json!({ "template": r.id, "only_check": true }));
        }
        assert!(t.app.ed.steps().is_empty());
        let id = rects(&mut t, &[[10.0, 10.0, 30.0, 20.0]]);
        let g = json!({ "nodes": [{ "id": "a", "type": "source", "params": { "shape_ids": id } }, { "id": "o", "type": "output" }, { "id": "z", "type": "rocket" }],
            "links": [{ "from": "a", "out": "shapes", "to": "o", "inp": "shapes" }] });
        let r = ask(&mut t, "run_node_graph", json!({ "graph": g }));
        assert_eq!(r["dropped"].as_array().unwrap().len(), 1, "{r}");
        assert_eq!((t.app.project.shapes().len(), t.app.ed.steps().len(), &r["in_node_editor"]), (2, 2, &json!(true)), "{r}");
        // the same output again replaces its result, and the graph in the editor is still ours
        let r = ask(&mut t, "run_node_graph", json!({ "graph": g }));
        assert_eq!((t.app.project.shapes().len(), &r["in_node_editor"]), (2, &json!(true)));
        // a graph of the user stays
        t.app.mcp.graph = None;
        let mine = t.app.project.data["nodeGraph"].clone();
        let r = ask(&mut t, "run_node_graph", json!({ "template": ngcalc::recipes()[0].id }));
        assert_eq!((&r["in_node_editor"], &t.app.project.data["nodeGraph"]), (&json!(false), &mine));
    }

    /// a generator run over the connection never changes the power or speed of a layer the user has set
    #[test]
    fn laser_layers_of_the_user_stay() {
        let mut t = app();
        t.app.project.data.insert("machineMode".into(), json!("laser"));
        let go = json!({ "generator": "layerOrnament" });
        ask(&mut t, "run_generator", go.clone());
        let layers = |t: &T| t.app.project.data["laserLayers"].as_array().unwrap().clone();
        assert!(layers(&t).len() > 1);
        for l in t.app.project.data["laserLayers"].as_array_mut().unwrap() {
            (l["power"], l["speed"]) = (json!(7), json!(1234));
        }
        let mine = layers(&t);
        ask(&mut t, "run_generator", go);
        let now = layers(&t);
        for l in &mine {
            assert!(now.contains(l), "{l} became {:?}", now.iter().find(|n| n["id"] == l["id"]));
        }
    }

    /// shapes sent along with a graph could carry their own laser power: only shapes of the drawing count
    #[test]
    fn node_graphs_take_no_shapes_from_outside() {
        let mut t = app();
        let evil = json!([{ "id": "x", "type": "rect", "x": 0, "y": 0, "width": 20, "height": 20, "laserOverride": { "power": 100 } }]);
        let g = json!({ "nodes": [{ "id": "a", "type": "source", "params": { "shapes": evil } }, { "id": "r", "type": "rect" }, { "id": "o", "type": "output" }],
            "links": [{ "from": "r", "out": "shapes", "to": "o", "inp": "shapes" }] });
        let r = ask(&mut t, "run_node_graph", json!({ "graph": g }));
        assert!(r["dropped"].to_string().contains("params.shapes"), "{r}");
        assert!(!json!([*t.app.project.beds, t.app.project.data["nodeGraph"]]).to_string().contains("laserOverride"));
    }

    /// limits count every copy, also of several shapes, and the size of the result
    #[test]
    fn limits_hold_for_several_shapes() {
        let mut t = app();
        let id = rects(&mut t, &[[0.0, 0.0, 5.0, 5.0], [10.0, 0.0, 5.0, 5.0], [20.0, 0.0, 5.0, 5.0]]);
        let before = t.app.project.beds.clone();
        assert_eq!(no(&mut t, "run_command", json!({ "command": "array", "ids": id, "params": { "cols": 30, "rows": 30 } })), "too many copies");
        assert_eq!(no(&mut t, "run_command", json!({ "command": "scale", "ids": id, "params": { "factor": 9e4 } })), "the result would be too large");
        assert_eq!(t.app.project.beds, before);
    }

    /// parts that do not fit go to further beds; the whole thing is one step, and earlier steps stay
    #[test]
    fn nesting_over_several_beds_can_be_undone() {
        let mut t = app();
        let bed = t.app.project.bed;
        let (w, h) = (bed[0] * 0.7, bed[1] * 0.7);
        let id = rects(&mut t, &[[0.0, 0.0, w, h], [5.0, 5.0, w, h], [9.0, 9.0, w, h]]);
        let was = t.app.project.beds.clone();
        ask(&mut t, "run_command", json!({ "command": "nest", "ids": id }));
        let p = &t.app.project;
        assert_eq!(p.beds.iter().map(Vec::len).collect::<Vec<_>>(), [1, 1, 1]);
        assert_eq!((p.active, t.app.ed.steps().len()), (0, 2));
        ask(&mut t, "undo", json!({}));
        assert_eq!(t.app.project.beds[0], was[0]);
        assert!(t.app.project.beds[1..].iter().all(Vec::is_empty));
        ask(&mut t, "redo", json!({}));
        assert_eq!(t.app.project.beds.iter().map(Vec::len).collect::<Vec<_>>(), [1, 1, 1]);
        ask(&mut t, "undo", json!({ "steps": 2 }));
        assert!(t.app.project.beds.iter().all(Vec::is_empty));
    }

    #[test]
    fn beds_and_files() {
        let mut t = app();
        let d = std::env::temp_dir().join(format!("cnc-mcp-files-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let at = |n: &str| d.join(n).to_string_lossy().into_owned();
        rects(&mut t, &[[10.0, 10.0, 30.0, 20.0]]);
        // export and import again
        for e in crate::exportwin::FORMATS {
            let p = at(&format!("a.{e}"));
            ask(&mut t, "export_file", json!({ "path": p }));
            assert!(no(&mut t, "export_file", json!({ "path": p })).contains("exists"));
            ask(&mut t, "export_file", json!({ "path": p, "overwrite": true }));
        }
        let r = ask(&mut t, "import_file", json!({ "path": at("a.dxf") }));
        assert!((r["bounds"]["width"].as_f64().unwrap() - 30.0).abs() < 0.01, "{r}");
        for p in [at("a.nc"), at("a.txt"), "a.svg".to_string(), at("no/a.svg"), "/etc/passwd".into()] {
            no(&mut t, "import_file", json!({ "path": p }));
            no(&mut t, "export_file", json!({ "path": p }));
            no(&mut t, "save_project", json!({ "path": p }));
        }
        assert!(no(&mut t, "save_project", json!({})).contains("path"));
        std::fs::write(d.join("other.cncc"), "x").unwrap();
        assert!(no(&mut t, "save_project", json!({ "path": at("other.cncc") })).contains("exists"));
        ask(&mut t, "save_project", json!({ "path": at("mine.cncc") }));
        ask(&mut t, "save_project", json!({}));
        assert!(Project::parse(&std::fs::read_to_string(d.join("mine.cncc")).unwrap()).is_ok());
        // beds: only the same machine type
        let r = ask(&mut t, "switch_bed", json!({ "new": true }));
        assert_eq!((r["bed"].as_u64(), r["shape_count"].as_u64()), (Some(2), Some(0)));
        let other = if t.app.project.bed_mode(0) == "laser" { "mill" } else { "laser" };
        t.app.project.set_bed_field(0, "mode", Some(json!(other)));
        assert!(no(&mut t, "switch_bed", json!({ "bed": 1 })).contains("machine type"));
        assert!(no(&mut t, "undo", json!({ "steps": 2 })).contains("machine type"));
        assert_eq!(t.app.project.active, 1);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_picture() {
        let mut t = app();
        let id = rects(&mut t, &[[10.0, 10.0, 30.0, 20.0]]);
        let steps = t.app.ed.steps().len();
        for a in [json!({}), json!({ "zoom_ids": id, "width": 400 })] {
            let r = t.app.mcp_call("view_drawing", &a).unwrap();
            assert!(r.png.is_some_and(|p| p.starts_with("iVBOR")) && !r.text.contains("iVBOR"));
        }
        assert_eq!(t.app.ed.steps().len(), steps);
    }

    /// off by default; switched on, the whole way from Claude to the drawing works
    #[test]
    fn off_first_and_then_through_the_real_connection() {
        let mut t = app();
        assert!(!t.app.mcp.on(), "off after the start");
        assert!(crate::mcp::link().is_none());
        let ctx = t.ctx.clone();
        t.app.mcp_switch(&ctx, true);
        assert!(t.app.mcp.on() && crate::mcp::link().is_some());
        let h = std::thread::spawn(|| crate::mcpbridge::answer(&json!({ "id": 1, "method": "tools/call", "params": { "name": "add_shapes", "arguments": { "shapes": [{ "type": "circle", "cx": 50, "cy": 50, "r": 10 }] } } }), &mut crate::mcpbridge::forward));
        let t0 = std::time::Instant::now();
        while !h.is_finished() {
            let app = &mut t.app;
            let _ = t.ctx.run_ui(Default::default(), |_| app.mcp_poll(&ctx));
            assert!(t0.elapsed().as_secs() < 20);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let r = h.join().unwrap().unwrap();
        assert_eq!((&r["result"]["isError"], t.app.project.shapes().len()), (&json!(false), 1), "{r}");
        t.app.mcp_switch(&ctx, false);
        assert!(!t.app.mcp.on() && crate::mcp::link().is_none());
        assert_eq!(crate::mcpbridge::forward("undo", &json!({})).unwrap_err(), crate::mcpbridge::OFF);
    }
}
