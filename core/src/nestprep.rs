//! VERSCHACHTELN, Vorbereitung (früher in src/editor/nest.ts): aus den Formen die Teile bilden, Startpunkt und Richtung,
//! Rastermaße, gesperrte Zellen (verbrauchte Platte, außerhalb der eigenen Kontur), je Teil die Drehungen, gleiche Teile
//! erkennen. Die Raster zeichnet danach das Fenster (Canvas), die Plätze sucht `nest.rs`.

use crate::shapes::{bounds_of, point_in_path, shape_bounds, shape_to_paths, Bounds, Path, Pt};
use crate::{jsmath, nest, stockgrid};
use serde_json::{json, Value};
use std::f64::consts::PI;

/// Welt-Pixel je mm
const MM: f64 = 2.0;

/// Platte: Maße und Lage in mm, Raster (cols Spalten zu cell mm) mit der verbrauchten Fläche als Lauflängen-Text
pub struct Stock {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub cell: f64,
    pub cols: f64,
    pub rows: f64,
    pub used: String,
}
/// Der Auftrag; die Formen werden nur gelesen, nicht kopiert
pub struct Job<'a> {
    pub sets: Vec<Vec<&'a Value>>,
    pub bed: [f64; 2],
    pub gap_mm: f64,
    pub margin_mm: f64,
    pub rotate: &'a str,
    pub anchor: &'a str,
    pub dir: &'a str,
    pub container: Option<&'a Value>,
    pub stock: Option<Stock>,
}

/// Punktezüge eines Teils; Formen ohne Punkte (z. B. Bilder) als Kasten
fn geometry(members: &[&Value]) -> (Vec<Path>, Vec<Bounds>) {
    let (mut paths, mut boxes) = (vec![], vec![]);
    for s in members {
        let ps = shape_to_paths(s);
        if ps.is_empty() {
            boxes.extend(shape_bounds(s));
        }
        paths.extend(ps);
    }
    (paths, boxes)
}

/// Gleiche Teile (z. B. Kopien) haben denselben Schlüssel: Form relativ zur Ecke des Kastens, auf 0,001 gerundet
fn part_key(members: &[&Value], paths: &[Path], boxes: &[Bounds], b: &Bounds) -> String {
    let r3 = |v: f64| jsmath::js_round(v * 1000.0) as i64;
    let mut key: String = members
        .iter()
        .map(|s| format!("{},", s["type"].as_str().unwrap_or("")))
        .collect();
    for q in boxes {
        key += &format!(
            "|{},{},{},{}",
            r3(q.min_x - b.min_x),
            r3(q.min_y - b.min_y),
            r3(q.max_x - b.min_x),
            r3(q.max_y - b.min_y)
        );
    }
    for p in paths {
        key += if p.closed { "|c" } else { "|o" };
        for q in &p.pts {
            key += &format!("{},{} ", r3(q.x - b.min_x), r3(q.y - b.min_y));
        }
    }
    key
}

/// Drehwinkel, bei dem das Teil den kleinsten Kasten braucht (eine Kante der konvexen Hülle liegt dann waagerecht)
fn min_box_angle(paths: &[Path]) -> f64 {
    let mut pts: Vec<Pt> = paths.iter().flat_map(|p| p.pts.iter().copied()).collect();
    pts.sort_by(|a, b| {
        a.x.partial_cmp(&b.x)
            .and_then(|o| Some(o.then(a.y.partial_cmp(&b.y)?)))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    if pts.len() < 3 {
        return 0.0;
    }
    let cross = |o: Pt, a: Pt, b: Pt| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let half = |it: &mut dyn Iterator<Item = &Pt>| {
        let mut l: Vec<Pt> = vec![];
        for p in it {
            while l.len() >= 2 && cross(l[l.len() - 2], l[l.len() - 1], *p) <= 0.0 {
                l.pop();
            }
            l.push(*p);
        }
        l.pop();
        l
    };
    let mut hull = half(&mut pts.iter());
    hull.extend(half(&mut pts.iter().rev()));
    let (mut best_a, mut best_area) = (0.0, f64::INFINITY);
    for (i, p) in hull.iter().enumerate() {
        let q = hull[(i + 1) % hull.len()];
        let a = -jsmath::atan2(q.y - p.y, q.x - p.x);
        let (c, s) = (jsmath::cos(a), jsmath::sin(a));
        let (mut x0, mut x1, mut y0, mut y1) = (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        );
        for h in &hull {
            let (x, y) = (h.x * c - h.y * s, h.x * s + h.y * c);
            (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
        }
        let area = (x1 - x0) * (y1 - y0);
        if area < best_area - 1e-6 {
            (best_area, best_a) = (area, a);
        }
    }
    best_a
}

/// Drehungen, die für ein Teil probiert werden
fn angles(members: &[&Value], can_rotate: bool, paths: &[Path], rotate: &str) -> Vec<f64> {
    let steps = match rotate {
        "auto" => 24,
        "45" => 8,
        "90" => 4,
        _ => 1,
    };
    // ein einzelner Kreis sieht gedreht genauso aus
    if !can_rotate || (members.len() == 1 && members[0]["type"] == "circle") {
        return vec![0.0];
    }
    let mut list: Vec<f64> = (0..steps)
        .map(|i| f64::from(i) * 2.0 * PI / f64::from(steps))
        .collect();
    if rotate == "auto" {
        let best = min_box_angle(paths);
        for k in 0..4 {
            let a = ((best + f64::from(k) * PI / 2.0) % (2.0 * PI) + 2.0 * PI) % (2.0 * PI);
            if list.iter().all(|b| (b - a).abs() > 0.01) {
                list.push(a);
            }
        }
    }
    list
}

/// Antwort `{ rec: Teil des Auftrags für nest_check, half, stockCells, units: [{ at: [[Satz, Form]], cx, cy, same?, sx, sy, angles }] }`
pub fn run(job: &Job) -> Result<Value, String> {
    let s = job.stock.as_ref();
    let nums = [job.bed[0], job.bed[1], job.gap_mm, job.margin_mm].into_iter();
    if !nums.chain(s.into_iter().flat_map(|s| [s.x, s.y, s.w, s.h, s.cell, s.cols, s.rows])).all(f64::is_finite) {
        return Err("not a number".into());
    }
    // Satz, Stellen darin und ob das Teil gedreht werden darf
    let units: Vec<(usize, Vec<usize>, bool)> = job
        .sets
        .iter()
        .enumerate()
        .flat_map(|(k, l)| nest::units_at(l).into_iter().map(move |(m, rot)| (k, m, rot)))
        .collect();

    // Gerechnet wird immer „ab unten links, nach rechts“ in einem gedachten Bett. Für andere Startpunkte und
    // Richtungen wird das Bett dafür gespiegelt (mx, my) bzw. über Eck gedreht (tr = erst nach oben/unten).
    // „Mitte“: von einer Seite aus legen, danach den fertigen Block mittig schieben.
    let anchor = Some(job.anchor)
        .filter(|x| ["tl", "tc", "tr", "ml", "mc", "mr", "bl", "bc", "br"].contains(x))
        .unwrap_or("bl");
    let (row, col) = anchor.split_at(1);
    // eine Richtung, die vom Startpunkt aus in die Wand zeigen würde, gilt nicht
    let into_wall = |d: &str| {
        matches!((col, d), ("l", "left") | ("r", "right"))
            || matches!((row, d), ("t", "up") | ("b", "down"))
    };
    let dir = Some(job.dir)
        .filter(|d| !into_wall(d))
        .unwrap_or(if col == "r" { "left" } else { "right" });
    let tr = dir == "up" || dir == "down";
    let mx = col == "r" || (col == "c" && dir == "left");
    let my = row == "t" || (row == "m" && dir == "down");
    let (centre_x, centre_y) = (col == "c", row == "m");

    let [bw, bh] = job.bed.map(|v| v * MM);
    // Raster: höchstens ca. 600 Zellen je Seite, aber nicht feiner als 0,25 mm
    let cell = f64::max(0.25, f64::max(job.bed[0], job.bed[1]) / 600.0) * MM;
    // + 0,05 mm je Seite: Rundung im Raster, damit der Abstand nie kleiner als eingestellt wird
    let half = (f64::max(0.0, job.gap_mm) / 2.0 + 0.05) * MM;
    let (vw, vh) = if tr { (bh, bw) } else { (bw, bh) };
    let (cols, rows) = ((vw / cell).floor() as i64, (vh / cell).floor() as i64);
    let margin = f64::max(0.0, job.margin_mm) * MM;
    // Die Maske ist schon um den halben Abstand dicker → Rand entsprechend kleiner
    let lo = (((margin - half) / cell).ceil() as i64).max(0);

    // gesperrte Zellen als Läufe [Anfang, Länge]; blocked bekommt die Mitte der Zelle (Welt-Pixel)
    let runs = |blocked: &dyn Fn(f64, f64) -> bool| {
        let mut out: Vec<[i64; 2]> = vec![];
        for i in 0..cols.max(0) * rows.max(0) {
            let (vx, vy) = (
                ((i % cols) as f64 + 0.5) * cell,
                ((i / cols) as f64 + 0.5) * cell,
            );
            let (px, py) = if tr { (vy, vx) } else { (vx, vy) };
            if blocked(if mx { bw - px } else { px }, if my { bh - py } else { py }) {
                match out.last_mut() {
                    Some(l) if l[0] + l[1] == i => l[1] += 1,
                    _ => out.push([i, 1]),
                }
            }
        }
        out
    };
    let stock_cells = job.stock.as_ref().map(|s| {
        let used = stockgrid::decode(&s.used, (s.cols * s.rows) as usize);
        runs(&|x, y| {
            let (x, y) = (x / MM - s.x, y / MM - s.y);
            if x < 0.0 || y < 0.0 || x >= s.w || y >= s.h {
                return true;
            }
            let k = (y / s.cell).floor() * s.cols + (x / s.cell).floor();
            used.get(k as usize).is_some_and(|u| *u != 0)
        })
    });
    // Eigene Kontur: alles außerhalb sperren, mit dem Rand-Abstand nach innen (Löcher darin sind normale Hindernisse)
    let outline = job.container.and_then(|c| {
        shape_to_paths(c)
            .into_iter()
            .find(|p| p.closed && p.pts.len() >= 3)
    });
    let outline = outline.map(|p| json!({ "cells": runs(&|x, y| !point_in_path(x, y, &p.pts)), "grow": ((margin - half) / cell).ceil() as i64 }));

    let mut seen: Vec<(String, usize, Bounds)> = vec![];
    let mut out: Vec<Value> = vec![];
    for (set, at, can_rotate) in &units {
        let members: Vec<&Value> = at.iter().map(|&i| job.sets[*set][i]).collect();
        let members = &members[..];
        let Some(b) = bounds_of(members.iter().copied()) else {
            continue;
        };
        let (paths, boxes) = geometry(members);
        let key = part_key(members, &paths, &boxes, &b);
        let mut u = json!({
            "at": at.iter().map(|&i| [*set, i]).collect::<Vec<_>>(),
            "cx": (b.min_x + b.max_x) / 2.0, "cy": (b.min_y + b.max_y) / 2.0,
        });
        // Gleiche Teile nur einmal rastern: dieselben Masken, verschoben um (sx, sy) im gedachten Bett
        if let Some((_, k, hb)) = seen.iter().find(|(q, ..)| *q == key) {
            let (dx, dy) = (b.min_x - hb.min_x, b.min_y - hb.min_y);
            let (x, y) = (if mx { -dx } else { dx }, if my { -dy } else { dy });
            let (sx, sy) = if tr { (y, x) } else { (x, y) };
            u["same"] = json!(k);
            u["sx"] = json!(sx);
            u["sy"] = json!(sy);
        } else {
            u["angles"] = json!(angles(
                members,
                *can_rotate,
                &paths,
                job.rotate
            ));
            seen.push((key, out.len(), b));
        }
        out.push(u);
    }
    Ok(json!({
        "rec": {
            "cols": cols, "rows": rows, "lo": lo, "hiX": cols - lo, "hiY": rows - lo, "cell": cell, "tr": tr, "mx": mx, "my": my,
            "cx": if tr { centre_y } else { centre_x }, "cy": if tr { centre_x } else { centre_y },
        },
        "half": half, "stockCells": stock_cells, "outline": outline, "units": out,
    }))
}
