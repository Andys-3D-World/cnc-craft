//! ZEITEN MESSEN: wo hängt das Programm? Nur zum Messen, läuft bei den normalen Tests nicht mit:
//!  `cargo test --release lagtimes -- --ignored --nocapture`
//!  - `every_generator_at_its_limits`: jeder Generator mit jedem Wert einmal am oberen und unteren Ende: Rechnung + erstes Bild
//!  - `model_in_slices_and_nesting`: großes Modell in allen Bauarten zerlegen, 3D-Bild malen, auf Betten verschachteln
//! `CNC_LAG=slatWall` nur dieser Generator, `CNC_LAG_PART=0/6` nur jeder sechste (nebeneinander laufen lassen),
//! `CNC_LAG_CAP=5000` größter Wert, `CNC_LAG_MS=200` ab wann eine Zeile kommt.
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

/// ein Bild des offenen Fensters ohne Bildschirm: Oberfläche bauen und in Dreiecke zerlegen
fn frame(win: &mut GenWin, ctx: &egui::Context, c: &Ctx) -> f64 {
    let t = Instant::now();
    let mut seed = 1;
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1400.0, 900.0))), ..Default::default() };
    let out = ctx.run_ui(input, |ui| {
        win.ui(ui.ctx(), c, None, &mut seed);
    });
    let _ = ctx.tessellate(out.shapes, 1.0);
    ms(t)
}

#[test]
#[ignore]
fn every_generator_at_its_limits() {
    let from = std::env::var("CNC_LAG_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(150.0);
    let only = std::env::var("CNC_LAG").ok();
    let part = std::env::var("CNC_LAG_PART").ok().and_then(|v| { let (a, b) = v.split_once('/')?; Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)) });
    let cap = std::env::var("CNC_LAG_CAP").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(1e5);
    let keys: Vec<&'static str> = all().iter().map(|g| g.key()).filter(|k| only.as_deref().is_none_or(|o| o == *k)).enumerate().filter(|(i, _)| part.is_none_or(|(a, b)| i % b == a)).map(|(_, k)| k).collect();
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let rows: Mutex<Vec<(f64, f64, f64, usize, String)>> = Mutex::new(vec![]);
    let now: Vec<Mutex<Option<(Instant, String)>>> = (0..if part.is_some() { 2 } else { 8 }).map(|_| Mutex::new(None)).collect();
    std::thread::scope(|s| {
        for w in 0..now.len() {
            let (next, done, rows, now, keys) = (&next, &done, &rows, &now, &keys);
            s.spawn(move || {
                let tx = Texts::new("de");
                loop {
                    let Some(k) = keys.get(next.fetch_add(1, Ordering::Relaxed)) else { break };
                    let c = Ctx { tx: &tx, bed: [600.0, 400.0], mode: "laser", tool_d: Some(3.0) };
                    let mut win = GenWin::new(|_| None);
                    let i = win.gens.iter().position(|g| g.key() == *k).unwrap();
                    win.gens[i].reset();
                    let base: Value = serde_json::from_str(&win.gens[i].save()).unwrap_or_default();
                    let mut cases: Vec<(String, Value)> = vec![("Vorgabe".into(), base.clone())];
                    for (n, l) in limits_of(&mut *win.gens[i]) {
                        for v in [&l["min"], &l["max"]].into_iter().filter(|v| v.is_number()).chain(l["options"].as_array().into_iter().flatten()) {
                            let mut b = base.clone();
                            b[&n] = if v.as_f64().is_some_and(|x| x > cap) { json!(cap) } else { v.clone() };
                            cases.push((format!("{n}={}", b[&n]), b));
                        }
                    }
                    let ctx = egui::Context::default();
                    for (name, v) in cases {
                        *now[w].lock().unwrap() = Some((Instant::now(), format!("{k} {name}")));
                        win.gens[i].reset();
                        win.gens[i].load(&v.to_string());
                        let t = Instant::now();
                        let out = win.base(i, &c);
                        let a = ms(t);
                        let n = out.parts.iter().flat_map(|p| &p.lines).map(|l| l.pts.len()).sum::<usize>();
                        win.open(k);
                        win.view3d = true;
                        win.flat3 = false;
                        win.gens[i].load(&v.to_string());
                        let first = frame(&mut win, &ctx, &c);
                        let again = frame(&mut win, &ctx, &c);
                        rows.lock().unwrap().push((a, first, again, n, format!("{k} {name}")));
                    }
                    *now[w].lock().unwrap() = None;
                    done.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
        // Wächter: was hängt gerade?
        let (done, now, keys) = (&done, &now, &keys);
        s.spawn(move || {
            while done.load(Ordering::Relaxed) < keys.len() {
                std::thread::sleep(std::time::Duration::from_secs(5));
                for n in now {
                    if let Some((t, what)) = &*n.lock().unwrap() {
                        if t.elapsed().as_secs() >= 5 {
                            println!("HANG? {what}: {} s", t.elapsed().as_secs());
                        }
                    }
                }
            }
        });
    });
    let mut rows = rows.into_inner().unwrap();
    println!("{} Fälle", rows.len());
    rows.sort_by(|a, b| b.0.max(b.1).max(b.2).total_cmp(&a.0.max(a.1).max(a.2)));
    for (a, f, g, n, what) in rows.iter().filter(|r| r.0.max(r.1) > from || r.2 > 16.0).take(150) {
        println!("Rechnung {a:7.0}  erstes Bild {f:7.0}  Bild {g:6.1} ms  Punkte {n:7}  {what}");
    }
}

/// Kugel mit Beulen: `n` Dreiecke ungefähr, 200 mm groß
fn blob(n: usize) -> Vec<[f32; 9]> {
    let u = ((n as f64).sqrt() as usize).max(8);
    let v = u / 2;
    let p = |i: usize, j: usize| -> [f32; 3] {
        let (a, b) = (i as f64 / u as f64 * std::f64::consts::TAU, j as f64 / v as f64 * std::f64::consts::PI);
        let r = 85.0 + 9.0 * (5.0 * a).sin() * b.sin() + 6.0 * (7.0 * b).cos();
        [(r * b.sin() * a.cos()) as f32, (r * b.sin() * a.sin()) as f32, (r * b.cos()) as f32]
    };
    let mut out = vec![];
    for i in 0..u {
        for j in 0..v {
            let (a, b, c, d) = (p(i % u, j), p((i + 1) % u, j), p((i + 1) % u, j + 1), p(i % u, j + 1));
            if j > 0 {
                out.push([a[0], a[1], a[2], c[0], c[1], c[2], b[0], b[1], b[2]]);
            }
            if j + 1 < v {
                out.push([a[0], a[1], a[2], d[0], d[1], d[2], c[0], c[1], c[2]]);
            }
        }
    }
    out
}

#[test]
#[ignore]
fn model_in_slices_and_nesting() {
    use crate::stllay::{self, LayOpts};
    let tx = Texts::new("de");
    let bed = [600.0, 400.0];
    for size in [20_000usize, 200_000] {
        let bytes = crate::modelcore::tests::stl_bytes(&blob(size));
        let t = Instant::now();
        let (m, _) = crate::modelcore::read(&tx, "blob.stl", &bytes).unwrap();
        println!("== {size} Dreiecke, einlesen {:.0} ms", ms(t));
        let vc = crate::stlslice::view_coords(&m.welded, "top").unwrap();
        let std = LayOpts::load(None);
        for (name, o) in [
            ("stack", std.clone()),
            ("stack 1 mm", LayOpts { thick: 1.0, ..std.clone() }),
            ("stack Ring", LayOpts { ring: true, pins: true, ..std.clone() }),
            ("grid", LayOpts { kind: "grid".into(), ..std.clone() }),
            ("grid 25x25", LayOpts { kind: "grid".into(), grid_x: 25.0, grid_y: 25.0, ..std.clone() }),
            ("radial 24x8", LayOpts { kind: "radial".into(), fan: 24.0, rings: 8.0, ..std.clone() }),
            ("curve 40", LayOpts { kind: "curve".into(), ribs: 40.0, ..std.clone() }),
            ("plaque 60", LayOpts { kind: "plaque".into(), slices: 60.0, ..std.clone() }),
            ("bands 12x12x6", LayOpts { kind: "bands".into(), bx: 12.0, by: 12.0, bz: 6.0, ..std.clone() }),
            ("fold 600", LayOpts { kind: "fold".into(), faces: 600.0, ..std.clone() }),
        ] {
            let t = Instant::now();
            let (l, sc) = if o.woven().is_some() {
                let (r, _, w) = stllay::compute_woven(&m, &vc, 1.0, &o, bed, &tx);
                let calc = ms(t);
                let Some(r) = r else {
                    println!("{name}: {calc:.0} ms, kein Ergebnis {w:?}");
                    continue;
                };
                let t = Instant::now();
                let sc = stllay::scene_of(&r, &stllay::pieces_of(&r), o.thick, 0.0, usize::MAX);
                print!("{name}: rechnen {calc:.0} ms, 3D-Bild bauen {:.0} ms", ms(t));
                (r.layers, sc)
            } else {
                let (r, _, w) = stllay::compute(&m, &vc, 1.0, &o, bed, &tx);
                let calc = ms(t);
                let Some(r) = r else {
                    println!("{name}: {calc:.0} ms, kein Ergebnis {w:?}");
                    continue;
                };
                let t = Instant::now();
                let sc = stllay::scene_stack(&r, o.thick, o.pin_dia, 0.0);
                print!("{name}: rechnen {calc:.0} ms, 3D-Bild bauen {:.0} ms", ms(t));
                (r, sc)
            };
            let ctx = egui::Context::default();
            let mut paint = 0.0;
            for _ in 0..2 {
                let t = Instant::now();
                let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1400.0, 900.0))), ..Default::default() };
                let out = ctx.run_ui(input, |ui| box3d::paint(ui.painter(), Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(520.0, 370.0)), &sc, box3d::Cam::default()));
                let _ = ctx.tessellate(out.shapes, 2.0);
                paint = ms(t);
            }
            let mut seed = 1;
            let all = stllay::shapes_of(&l, o.thick, o.pin_dia, "laser", Some("a"), Some("m"), "blob.stl", &mut seed);
            let pts: usize = all.iter().map(|s| s["points"].as_array().map_or(0, Vec::len)).sum();
            println!(", ein Bild malen {paint:.0} ms, {} Teile, {} Formen, {pts} Punkte", l.sheets.len(), all.len());
            if size > 20_000 {
                continue;
            }
            for rot in ["90", "auto"] {
                // der ganze Weg des Fensters, mit allen weiteren Betten
                let mut t = crate::slots::tests::app();
                t.app.project = crate::project::Project::empty();
                t.app.project.bed = bed;
                *t.app.project.shapes_mut() = all.clone();
                t.app.ed.reset();
                let t0 = Instant::now();
                t.app.nest_run(crate::nestwin::Opts { rotate: rot.into(), overflow: true, ..Default::default() }, false);
                println!("    verschachteln {rot}: {} Betten {:.0} ms", t.app.project.beds.len(), ms(t0));
            }
        }
    }
}
