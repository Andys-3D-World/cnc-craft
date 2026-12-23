//! DREHBANK: in der Bohrung drehen (Bohrstange) und Gewinde schneiden, außen und innen (Teil von lathe.rs).
//!
//! Innen wird gespiegelt gerechnet: aus dem Halbmesser r wird AXIS − r. So liegt das Material wie beim Drehen außen
//! unter der Schneide, und dieselben Prüfungen (Eilfahrt ins Material, freie Höhe) gelten ohne Änderung.
//!
//! Gewinde: metrisch, 60°, gerade, rechts (von vorne zum Futter hin geschnitten). Jeder Durchgang ist eine Fahrt G33:
//! Z hängt an der Spindel. Das kann nur eine Steuerung, die einen Drehgeber an der Spindel mitliest.

use crate::gcodesim::{mn, mx};
use crate::jsmath::js_round;
use crate::lathe::{dilate, i_of, right_end, simplify, tool_edge, z_of, Arr, Grid, Issues, Op, OpState, Pt, Run, AXIS, DRILL_TAN, EPS, HUGE, P2};

/// Höhe des scharfen 60°-Dreiecks je mm Steigung (√3 / 2)
const H60: f64 = 0.866_025_403_784_438_6;
/// tan 29,5°: der Stahl geht fast an der Flanke entlang tiefer, dann schneidet vor allem eine Seite
const FLANK: f64 = 0.565_772_956_159_796_6;
/// so weit darf eine Bohrstange im Verhältnis zu ihrer kleinsten Bohrung hineinragen, ohne dass gewarnt wird
const LONG: f64 = 3.0;

/// Kerndurchmesser der Mutter: so groß muss die Bohrung vor dem Innengewinde sein
pub fn core_d(d: f64, pitch: f64) -> f64 {
    d - 1.25 * H60 * pitch
}

/// Tiefe des Gewindes je Seite, gemessen bis zum tiefsten Punkt der gerundeten Spitze (r = Spitzenradius).
/// Außen vom Nenndurchmesser: die scharfe Spitze läge 7/8 der Dreieckshöhe tief. Innen vom Kernloch: 3/4
pub fn thread_depth(inside: bool, pitch: f64, r: f64) -> f64 {
    (if inside { 0.75 } else { 0.875 }) * H60 * pitch - r
}

/// Gesamttiefe nach jedem Durchgang: jeder nimmt etwa gleich viel Span ab, der erste höchstens `first`. Zuletzt noch
/// einmal auf derselben Tiefe, ohne Zustellung
pub fn infeed(depth: f64, first: f64) -> Vec<f64> {
    let n = (1.0 + (0.3 * (depth / first).powi(2)).ceil()).clamp(4.0, 100.0);
    let mut out: Vec<f64> = (1..=n as usize).map(|k| depth * (if k == 1 { 0.3 } else { k as f64 - 1.0 } / (n - 1.0)).sqrt()).collect();
    out.push(depth);
    out
}

/// Innenkontur aus der Zeichnung: Halbmesser der Bohrung je Stelle und ihre Tiefe. Ein Loch ist, wo die Zeichnung unter
/// der Außenlinie noch eine zweite Linie hat. Linien auf der Drehmitte zählen nicht. None = keine Bohrung ab Planfläche
fn inner_line(lines: &[Vec<Pt>], g: &Grid) -> Option<(Arr, f64)> {
    let (mut lo, mut hi) = (vec![HUGE; g.n], vec![-HUGE; g.n]);
    for l in lines {
        for w in l.windows(2) {
            let (a, b) = if w[0].z <= w[1].z { (w[0], w[1]) } else { (w[1], w[0]) };
            if mx(a.r, b.r) < 0.05 {
                continue;
            }
            let i0 = mx(0.0, ((a.z - g.z0) / g.h - 0.5 - EPS).ceil());
            let i1 = mn(g.n as f64 - 1.0, mx(((b.z - g.z0) / g.h + 0.5 - 1e-3).floor(), js_round((a.z - g.z0) / g.h)));
            let mut i = i0;
            while i <= i1 {
                let z = g.z0 + i * g.h;
                let at = |z: f64| if b.z - a.z < EPS { a.r } else { a.r + (b.r - a.r) * ((z - a.z) / (b.z - a.z)).clamp(0.0, 1.0) };
                let (r1, r2) = if b.z - a.z < EPS { (a.r, b.r) } else { (at(z - g.h / 2.0), at(z + g.h / 2.0)) };
                lo[i as usize] = mn(lo[i as usize], mn(r1, r2));
                hi[i as usize] = mx(hi[i as usize], mx(r1, r2));
                i += 1.0;
            }
        }
    }
    let hole = |i: usize| lo[i] > 0.05 && hi[i] - lo[i] > 0.1;
    let front = i_of(g, 0.0);
    let start = (i_of(g, -0.3)..=front).rev().find(|&i| hole(i))?;
    let mut end = start;
    while end > 0 && hole(end - 1) {
        end -= 1;
    }
    let mut t = vec![0.0; g.n];
    t[end..=start].copy_from_slice(&lo[end..=start]);
    for v in t.iter_mut().take(front + 1).skip(start + 1) {
        *v = lo[start];
    }
    let mut depth = -z_of(g, end);
    // genau bis zu der Ecke, an der die Bohrung in der Zeichnung endet
    if let Some(q) = lines.iter().flatten().find(|q| (q.z + depth).abs() < 1.5 * g.h) {
        depth = -q.z;
    }
    (depth > 0.3).then_some((t, depth))
}

/// Eine Bearbeitung mit Bohrstange oder Gewindestahl
pub(crate) struct Work<'a, 'b> {
    pub st: OpState<'a>,
    /// Außenform (Halbmesser je Stelle) und Bohrung (0 = voll)
    pub s: &'b mut Arr,
    pub b: &'b mut Arr,
    pub z_end: f64,
    pub vc: f64,
    pub op: &'a Op,
    /// hier beginnt und endet die Bearbeitung: vor dem Teil, außerhalb des Rohteils (z der Schneide, Halbmesser)
    pub out: [f64; 2],
    pub profile: &'a [Vec<Pt>],
}

impl Work<'_, '_> {
    /// Material gespiegelt: in der Bohrung zeigt die Drehmitte nach oben
    fn flipped(&self) -> Arr {
        self.s.iter().zip(self.b.iter()).map(|(s, b)| if *s > -HUGE / 2.0 { AXIS - b } else { -HUGE }).collect()
    }
    fn keep(&mut self, m: &Arr) {
        for (b, m) in self.b.iter_mut().zip(m) {
            if *m > -HUGE / 2.0 {
                *b = mx(*b, AXIS - m);
            }
        }
    }
    /// ab jetzt gespiegelt rechnen und vor dem Teil auf die Höhe r in der Bohrung fahren
    fn enter(&mut self, r: f64) {
        let st = &mut self.st;
        st.flip = Some(AXIS);
        st.big_r = 2.0 * AXIS;
        st.cz = self.out[0];
        st.cr = AXIS - self.out[1];
        st.stale = true;
        st.free(self.out[0], AXIS - r);
    }
    /// zur Mitte hin frei fahren, dann längs heraus, erst vor dem Teil nach außen
    fn leave(&mut self, m: &mut Arr, iss: &mut Issues) {
        let (cz, cr) = (self.st.cz, self.st.cr);
        let up = mx(cr, self.st.top(m, cz, self.out[0]) + self.st.job.clear);
        self.st.push(m, iss, true, cz, up, 0.0);
        self.st.push(m, iss, true, self.out[0], up, 0.0);
        self.st.free(self.out[0], AXIS - self.out[1]);
    }
    /// Zellen von der Tiefe `deep` bis zur Stelle z
    fn cells(&self, deep: f64, z: f64) -> (usize, usize) {
        let g = &self.st.g;
        (mx(0.0, ((deep - g.z0) / g.h - EPS).ceil()) as usize, i_of(g, z))
    }
    /// Passt die Stange hinein, und reicht sie weit genug? Antwort: kleinster Halbmesser der Bohrung bis zur Tiefe
    fn fits(&self, iss: &mut Issues, depth: f64) -> Option<f64> {
        let (job, tool, oi) = (self.st.job, self.st.tool, self.st.oi);
        if job.tail_on {
            iss.bad("tailBore", oi, None, true);
        }
        if depth > job.stick_out + EPS {
            iss.bad("boreChuck", oi, Some(js_round(depth * 100.0) / 100.0), true);
            return None;
        }
        if depth > tool.reach + EPS {
            iss.bad("boreReach", oi, Some(tool.reach), true);
        } else if depth > LONG * tool.dia {
            iss.bad("boreLong", oi, Some(js_round(depth / tool.dia * 10.0) / 10.0), false);
        }
        // beim Zurückfahren geht die Schneide um den Sicherheitsabstand zur Mitte: auch dann muss die Rückseite frei sein
        let need = (tool.dia + job.clear) / 2.0;
        let (ia, ib) = self.cells(-depth, 0.0);
        let least = self.b[ia..=ib].iter().fold(HUGE, |m, v| mn(m, *v));
        if self.b[ib] < need - EPS {
            iss.bad("holeSmall", oi, Some((need * 20.0 - EPS).ceil() / 10.0), true);
            return None;
        }
        if least < need - EPS {
            iss.bad("boreDrill", oi, Some(((depth + need / DRILL_TAN) * 10.0).ceil() / 10.0), true);
            return None;
        }
        Some(least)
    }

    /// Soll-Bohrung je Stelle (vor der Planfläche weitergeführt) und ihre Tiefe
    fn target(&self, iss: &mut Issues) -> Option<(Arr, f64)> {
        let (g, op, oi) = (self.st.g, self.op, self.st.oi);
        let (mut t, mut depth);
        let slope;
        let front = i_of(&g, 0.0);
        if op.draw {
            let Some(found) = inner_line(self.profile, &g) else {
                iss.bad("boreNoLine", oi, None, true);
                return None;
            };
            (t, depth) = found;
            // nach innen darf die Bohrung nur enger werden: hinter eine engere Stelle kommt die Stange nicht
            let (mut cur, mut under) = (HUGE, 0.0);
            for v in t[..=front].iter_mut().rev().take_while(|v| **v > 0.0) {
                cur = mn(cur, *v);
                under = mx(under, *v - cur);
                *v = cur;
            }
            if under > 0.02 {
                iss.bad("boreUnder", oi, Some(js_round(under * 100.0) / 100.0), false);
            }
            slope = ((t[front] - t[i_of(&g, -0.2)]) / 0.2).clamp(0.0, 3.0);
        } else {
            let (d, cham) = (op.d.unwrap_or(0.0), mx(0.0, op.cham.unwrap_or(0.0)));
            depth = op.depth.unwrap_or(0.0);
            if !(d > 0.0) || !(depth > 0.0) {
                iss.bad("boreDepth", oi, None, true);
                return None;
            }
            t = (0..g.n).map(|i| d / 2.0 + mx(0.0, cham + mn(0.0, z_of(&g, i)))).collect();
            slope = if cham > 0.0 { 1.0 } else { 0.0 };
        }
        // geht die Bohrung durch das ganze Teil, dann auch mit der Rundung der Schneide noch hindurch
        let nose = self.st.sh.nose;
        if depth > -self.z_end - 0.05 {
            let (ia, ib) = self.cells(self.z_end, 0.0);
            let last = t[ia.min(ib)..=ib].iter().copied().find(|v| *v > 0.0).unwrap_or(0.0);
            depth = mx(depth, -self.z_end + nose + 0.3);
            for (i, v) in t.iter_mut().enumerate() {
                if z_of(&g, i) < self.z_end + 1.5 * g.h && (op.draw || *v == 0.0) {
                    *v = last;
                }
            }
        }
        // eine Fase am Eingang läuft vor der Planfläche noch ein Stück weiter, sonst bliebe dort eine Rundung stehen
        for i in front + 1..g.n {
            t[i] = t[front] + slope * mn(z_of(&g, i), 2.0 * nose + 0.5);
        }
        Some((t, depth))
    }

    /// Innen ausdrehen: in Lagen von der Bohrung nach außen, dann ein Schlichtgang samt Grund
    pub(crate) fn bore(mut self, iss: &mut Issues) -> Option<Run> {
        let (job, g, sh, oi, tool) = (self.st.job, self.st.g, self.st.sh, self.st.oi, self.st.tool);
        let (t, depth) = self.target(iss)?;
        let pilot = self.fits(iss, depth)?;
        let (ia, ib) = self.cells(-depth, 0.0);
        let over = (ia..=ib).fold(0.0, |m, i| mx(m, self.b[i] - t[i]));
        if self.op.draw && over > 0.02 {
            iss.bad("boreOver", oi, Some(js_round(over * 200.0) / 100.0), true);
        }
        if (ia..=ib).all(|i| t[i] - self.b[i] < 0.01) {
            iss.bad("boreNothing", oi, Some(js_round(pilot * 200.0) / 100.0), true);
            return None;
        }
        let mut m = self.flipped();
        // was stehen bleiben muss: bis zur Tiefe die Soll-Bohrung, dahinter das Loch, wie es ist
        let p: Arr = (0..g.n).map(|i| AXIS - if i >= ia { mx(t[i], self.b[i]) } else { self.b[i] }).collect();
        self.enter(self.b[ib] - job.clear);
        let dia = |r: f64| 2.0 * (AXIS - r);

        // Schruppen
        // so weit nach links darf die Mitte des Schneidenradius: dann steht die Schneide am Grund (nie dahinter)
        let end = self.cells(-depth + sh.nose, 0.0).0.min(ib);
        let w = js_round(job.allow_z / g.h) as usize;
        let pa: Arr = (0..g.n).map(|i| p[i.saturating_sub(w)..=(i + w).min(g.n - 1)].iter().fold(-HUGE, |m, v| mx(m, *v)) + job.allow_x).collect();
        let f = dilate(&pa, &g, &sh);
        let z_right = mx(0.0, right_end(self.s, &g)) + job.clear + sh.nose;
        let cs = i_of(&g, z_right);
        let st = &mut self.st;
        let hi = AXIS - pilot;
        let low = f[ia..=ib].iter().fold(hi, |m, v| mn(m, *v));
        let n = mx(1.0, ((hi - low) / tool.ap - EPS).ceil());
        let step = (hi - low) / n;
        let mut k = 1.0;
        while k <= n && step > 1e-4 {
            let r = hi - step * k;
            let r_prev = r + step;
            k += 1.0;
            let mut a = cs;
            while a > end && f[a - 1] <= r + EPS {
                a -= 1;
            }
            // erst dort anfangen, wo in dieser Lage noch etwas steht
            let Some(last) = (a..=cs).rev().find(|&i| m[i] > r + 2e-3) else { continue };
            let b = cs.min(last + ((job.clear + sh.nose) / g.h).ceil() as usize);
            st.set_rpm(self.vc, dia(r));
            st.travel(&mut m, iss, z_of(&g, b), r, tool.feed, AXIS);
            st.push(&mut m, iss, false, z_of(&g, a), r, tool.feed);
            // am Ende der Kontur nach bis zur vorigen Lage: keine Stufen
            let mut e = a;
            let mut up = vec![P2 { z: z_of(&g, a), r }];
            while e > end && f[e - 1] <= r_prev {
                e -= 1;
                up.push(P2 { z: z_of(&g, e), r: mx(r, f[e]) });
            }
            for q in simplify(&up, 0.005).into_iter().skip(1) {
                st.push(&mut m, iss, false, q.z, q.r, tool.feed);
            }
            if st.cr < r_prev {
                let cz = st.cz;
                st.push(&mut m, iss, false, cz, r_prev, tool.feed);
            }
            let (cz, cr, off) = (st.cz, st.cr, mn(0.3, job.clear));
            st.push(&mut m, iss, false, cz + off, cr + off, tool.feed * 3.0);
            st.run.passes += 1;
        }

        // Schlichten: an der Kontur entlang bis zum Grund, dort zur Mitte hin bis ins vorhandene Loch
        let f = dilate(&p, &g, &sh);
        let mut pts: Vec<P2> = Vec::new();
        for c in (end..=cs).rev() {
            if f[c] >= hi - EPS {
                break;
            }
            pts.push(P2 { z: z_of(&g, c), r: f[c] });
        }
        if let Some(q) = pts.last().copied() {
            pts.push(P2 { z: q.z, r: hi });
            st.set_rpm(self.vc, 2.0 * t[ia..=ib].iter().fold(0.0, |m, v| mx(m, *v)));
            st.travel(&mut m, iss, pts[0].z, pts[0].r, tool.feed, AXIS);
            for q in simplify(&pts, 0.002).into_iter().skip(1) {
                st.push(&mut m, iss, false, q.z, q.r, tool.feed);
            }
            let (cz, cr, off) = (st.cz, st.cr, mn(0.3, job.clear));
            st.push(&mut m, iss, false, cz + off, cr + off, tool.feed * 3.0);
            st.run.passes += 1;
        }
        self.leave(&mut m, iss);
        // was die Schneide nicht erreicht. Ihr Radius in Ecken zählt nicht, die Zelle direkt am Grund auch nicht: liegt die
        // Tiefe zwischen zwei Zellen, steht der Radius an der nächsten
        let rest = (self.cells(-depth + 1.5 * g.h, 0.0).0.min(ib)..=ib).fold(0.0, |r, i| mx(r, m[i] - p[i]));
        if rest > mx(0.05, sh.nose + 2.0 * g.h) {
            iss.bad("rest", oi, Some(js_round(rest * 100.0) / 100.0), false);
        }
        self.keep(&m);
        Some(self.st.run)
    }

    /// Gewinde: mehrere Durchgänge auf derselben Schraubenlinie, jeder etwas tiefer
    pub(crate) fn thread(mut self, iss: &mut Issues) -> Option<Run> {
        let (job, g, sh, oi, tool, op) = (self.st.job, self.st.g, self.st.sh, self.st.oi, self.st.tool, self.op);
        let inside = tool.inside();
        let (d, p) = (op.d.unwrap_or(0.0), op.pitch.unwrap_or(0.0));
        let (z, len) = (op.z.unwrap_or(0.0), op.width.unwrap_or(0.0));
        if !(d > 0.0 && p > 0.05 && len > 0.0 && p <= d / 3.0) {
            iss.bad("threadBad", oi, None, true);
            return None;
        }
        let zl = z - len;
        let hundredth = |v: f64| Some(js_round(v * 100.0) / 100.0);
        // zu rund für diese Steigung: am Grund bliebe so viel stehen, dass die Mutter oder die Schraube klemmt
        let r_max = p * if inside { 0.11 } else { 0.2 };
        if tool.nose > r_max + EPS {
            iss.bad("threadNose", oi, hundredth(r_max), true);
        }
        if tool.p_max > 0.0 && (p < tool.p_min - EPS || p > tool.p_max + EPS) {
            iss.bad("threadPitch", oi, None, false);
        }
        if z > EPS || !inside && zl < self.z_end - EPS {
            iss.bad("threadOutside", oi, None, true);
        }
        let r_core = core_d(d, p) / 2.0;
        // Kamm: hier fängt das Gewinde an, tip: tiefster Punkt der Schneide beim letzten Durchgang
        let crest = if inside { AXIS - r_core } else { d / 2.0 };
        let deep = thread_depth(inside, p, tool.nose) + mx(0.0, op.play.unwrap_or(0.0)) / 2.0;
        if !(deep > 0.0) {
            return None;
        }
        let tip = crest - deep;
        let mut m = if inside { self.flipped() } else { self.s.clone() };
        let (ia, ib) = self.cells(zl, mn(0.0, z));
        let surf = m[ia.min(ib)..=ib].iter().fold(-HUGE, |m, v| mx(m, *v));
        if surf > crest + 0.05 {
            // zu dick (zu eng) erst am Ende, neben der Platte: ein Bund, auch wenn dort noch der Radius der Ecke steht
            let past = self.cells(zl + sh.left(), 0.0).0;
            if past < ib && m[past..=ib].iter().all(|v| *v <= crest + 0.05) {
                iss.bad("threadShoulder", oi, hundredth(sh.left()), true);
                return None;
            }
            let v = if inside { r_core * 2.0 } else { surf * 2.0 };
            iss.bad(if inside { "threadBoreSmall" } else { "threadBig" }, oi, hundredth(v), true);
            return None;
        }
        if surf < crest - 0.1 * p {
            let v = if inside { r_core * 2.0 } else { surf * 2.0 };
            iss.bad(if inside { "threadBoreBig" } else { "threadThin" }, oi, hundredth(mx(0.0, v)), false);
        }
        let pilot = if inside { self.fits(iss, mx(0.3, -zl))? } else { 0.0 };
        // Anlauf, damit Z schon im Takt der Spindel läuft, bevor der Stahl schneidet
        let steps = infeed(deep, tool.ap);
        let shift = |dk: f64| (deep - dk) * FLANK;
        let z_far = z + mx(3.0 * p, 2.0) + shift(steps[0]);
        for i in 0..g.n {
            let zi = z_of(&g, i);
            if m[i] <= tip + 0.02 {
                continue;
            }
            // vor dem Anfang: beim Anlauf steht der Stahl schon auf Tiefe
            if zi > z + 0.05 && m[i] > tip + 0.02 + tool_edge(&sh, mx(0.0, zi - z_far)) {
                iss.bad("threadLead", oi, hundredth(z_far - z + sh.left()), true);
            }
            // links vom Ende: Bund oder Grund der Bohrung neben der Platte
            if zi < zl - EPS && m[i] > crest + 0.05 && m[i] > tip + 0.02 + tool_edge(&sh, zi - zl) {
                iss.bad("threadShoulder", oi, hundredth(sh.left()), true);
            }
        }
        if m[i_of(&g, zl)] > tip + 0.05 {
            iss.bad("threadRunout", oi, None, false);
        }
        if inside {
            self.enter(pilot - job.clear);
        }
        let st = &mut self.st;
        st.set_rpm_max(self.vc, d, mn(job.max_rpm, job.thread_feed / p));
        let safe = if inside { AXIS } else { self.out[1] };
        for dk in steps {
            st.travel(&mut m, iss, z + mx(3.0 * p, 2.0) + shift(dk), crest - dk, tool.feed, safe);
            st.thread(&mut m, iss, zl + shift(dk), p);
            st.run.passes += 1;
        }
        if inside {
            self.leave(&mut m, iss);
            self.keep(&m);
        } else {
            let cz = st.cz;
            st.push(&mut m, iss, true, cz, safe, 0.0);
            st.push(&mut m, iss, true, self.out[0], safe, 0.0);
            *self.s = m;
        }
        Some(self.st.run)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lathe::{generate, material_state, plan_for, Job, Output, StateJob};
    use crate::latheset;
    use serde_json::{json, Value};

    /// Drehteil Ø 30 × 20 (halbe Kontur als Linie), Rohteil Ø 30 schon plan; ops = was gemacht wird
    fn job_with(ops: Vec<Value>, more: &dyn Fn(&mut Value)) -> Job {
        let mut tools = latheset::default_tools();
        for (i, k) in latheset::MORE_OPS.iter().enumerate() {
            let mut t = latheset::new_tool(k).unwrap();
            t["id"] = json!(format!("l{}", i + 5));
            tools.push(t);
        }
        tools.push(json!({ "id": "d11", "num": 9, "name": "HSS 11", "type": "drill", "hand": "N", "nose": 0, "kappa": 90, "eps": 0, "width": 0, "dia": 11.0, "ap": 4, "feed": 0.1, "vcPct": 25 }));
        let mut s = latheset::clean(&json!({ "out": { "sync": true }, "job": { "stockD": 30, "faceAllow": 0, "stickOut": 40 } }));
        s["job"]["ops"] = json!(ops);
        let mut a = json!({ "s": s, "tools": latheset::clean_tools(&json!(tools)), "texts": {}, "profile": [[{ "z": -20, "r": 15 }, { "z": 0, "r": 15 }]] });
        more(&mut a);
        serde_json::from_value(latheset::job(&a)).unwrap()
    }
    fn drill(depth: f64) -> Value {
        json!({ "kind": "drill", "on": true, "tool": "d11", "depth": depth })
    }
    fn bore(d: f64, depth: f64) -> Value {
        json!({ "kind": "bore", "on": true, "tool": "l5", "d": d, "depth": depth })
    }
    fn thread(kind: &str, d: f64, pitch: f64, z: f64, len: f64) -> Value {
        json!({ "kind": kind, "on": true, "tool": if kind == "thread" { "l6" } else { "l7" }, "d": d, "pitch": pitch, "z": z, "width": len, "play": 0 })
    }
    fn codes(o: &Output) -> Vec<(String, Option<f64>, bool)> {
        o.issues.iter().map(|i| (i.code.clone(), i.v, i.hard)).collect()
    }
    fn hard(o: &Output) -> Vec<String> {
        o.issues.iter().filter(|i| i.hard).map(|i| i.code.clone()).collect()
    }
    /// Zahl hinter einem Buchstaben
    fn word(l: &str, c: char) -> Option<f64> {
        l.split(' ').find(|w| w.starts_with(c)).and_then(|w| w[1..].parse().ok())
    }

    /// Beispiel von Sandvik (Steigung 1,5, Tiefe 0,94, 6 Durchgänge): 0,23 / 0,42 / 0,59 / 0,73 / 0,84 / 0,94
    #[test]
    fn passes_like_the_book() {
        // sechs Durchgänge: 0,3 · (0,94 / 0,2302)² = 5,0
        let got = infeed(0.94, 0.2303);
        let want = [0.23, 0.42, 0.59, 0.73, 0.84, 0.94, 0.94];
        assert_eq!(got.len(), 7);
        for (a, b) in got.iter().zip(want) {
            assert!((a - b).abs() < 0.006, "{got:?}");
        }
        assert!(infeed(1.0, 5.0).len() == 5 && infeed(1.0, 0.001).len() == 101);
    }

    /// Steigung 1,5: Dreieck 1,299 hoch. Außen 7/8 = 1,137 − 0,06 = 1,077 (Kyocera nennt 1,08); innen 3/4 = 0,974 − 0,06
    #[test]
    fn depth_and_core_hole() {
        assert!((thread_depth(false, 1.5, 0.06) - 1.0767).abs() < 1e-3);
        assert!((thread_depth(true, 1.5, 0.06) - 0.9143).abs() < 1e-3);
        // Kernloch: M10 → 8,376, M8 → 6,647, M6 → 4,917
        for (d, p, k) in [(10.0, 1.5, 8.376), (8.0, 1.25, 6.647), (6.0, 1.0, 4.917)] {
            assert!((core_d(d, p) - k).abs() < 1e-3);
        }
    }

    /// Bohrung Ø 16 × 15 aus einem Bohrloch Ø 11: Lagen ab 5,5 mit höchstens 0,3 bis 7,8 (Aufmaß 0,2), dann 8,0
    #[test]
    fn bore_from_the_drill_hole() {
        let j = job_with(vec![drill(20.0), bore(16.0, 15.0)], &|_| {});
        let o = generate(&j).unwrap();
        assert_eq!(codes(&o), vec![], "{:?}", codes(&o));
        let g = o.gcode.unwrap();
        let own: Vec<&str> = g.lines().skip_while(|l| !l.contains("op.bore")).take_while(|l| !l.starts_with("M9") && !l.starts_with("M5")).collect();
        // größter Halbmesser im Schnitt genau 8, weiter außen nur vor dem Teil (Z ≥ 5)
        let (mut z, mut deepest, mut widest) = (99.0, 0.0f64, 0.0f64);
        let mut levels: Vec<f64> = Vec::new();
        for l in &own {
            let nz = word(l, 'Z').unwrap_or(z);
            if let Some(x) = word(l, 'X') {
                if nz < 4.9 {
                    widest = widest.max(x);
                    assert!(x > 0.0, "{l}");
                } else if l.starts_with("G1") {
                    panic!("cutting in the air: {l}");
                }
                if l.starts_with("G0") && nz > 0.0 && nz < 4.9 {
                    levels.push(x);
                }
            }
            z = nz;
            deepest = deepest.min(z);
        }
        assert_eq!(widest, 8.0);
        // Schneide links am Grund: höchstens eine Rasterzelle davor, nie dahinter
        assert!((-15.0..=-14.97).contains(&deepest), "{deepest}");
        // 2,3 / 0,3 = 8 Lagen zu 0,2875
        assert!(levels.iter().any(|x| (x - 5.788).abs() < 2e-3), "{levels:?}");
        assert!(levels.iter().any(|x| (x - 7.8).abs() < 2e-3), "{levels:?}");
        // zuerst vor dem Teil nach innen, zuletzt erst heraus und dann nach außen
        assert_eq!(own[1], "G0 X18.000");
        assert!(own[2..].iter().find(|l| l.starts_with("G0 X")).unwrap().starts_with("G0 X5.000"), "{}", own[..6].join("\n"));
        assert_eq!(own[own.len() - 2..], ["G0 Z5.000", "G0 X18.000"]);
        // stehen bleibt: Bohrung 8,0 bis zum Grund, dahinter das Bohrloch
        let p = serde_json::to_value(plan_for(&j).unwrap()).unwrap();
        let b = after(&j, &p);
        assert!((at(&b, &p, -7.0) - 8.0).abs() < 0.005);
        assert!((at(&b, &p, -16.0) - 5.5).abs() < 1e-9);
        // Spitze des Bohrers bei −20: 3 mm davor ist das Loch 3 · tan 59° = 4,993 im Halbmesser
        assert!((at(&b, &p, -17.0) - 4.993).abs() < 1e-2);
    }
    /// Bohrung nach allen Bearbeitungen (über dieselbe Rechnung wie die Vorschau)
    fn after(j: &Job, p: &Value) -> Vec<f64> {
        serde_json::from_value(state(j, p)["b"].clone()).unwrap()
    }
    fn state(j: &Job, p: &Value) -> Value {
        let g = &p["grid"];
        let n = g["n"].as_u64().unwrap() as usize;
        let tools = serde_json::to_value(&j.job.ops.iter().map(|o| o.tool.clone()).collect::<Vec<_>>()).unwrap();
        assert!(tools.is_array());
        let runs: Vec<Value> = p["runs"].as_array().unwrap().iter().map(|r| json!({ "tool": tool_json(j, r["tool"].as_u64().unwrap() as usize), "moves": r["moves"] })).collect();
        let hole = p.get("hole").cloned().unwrap_or(json!(vec![0.0; n]));
        let s: StateJob = serde_json::from_value(json!({ "z0": g["z0"], "h": g["h"], "n": n, "s": p["stock"], "b": hole, "drill": [0, 0], "runs": runs, "from": 0, "to": 1_000_000, "startZ": 5, "startR": 18 })).unwrap();
        material_state(&s)
    }
    fn tool_json(j: &Job, i: usize) -> Value {
        let t = &j.tools[i];
        json!({ "id": t.id, "num": t.num, "name": t.name, "type": t.kind, "hand": t.hand, "nose": t.nose, "width": t.width, "dia": t.dia, "ap": t.ap, "feed": t.feed, "vcPct": t.vc_pct,
            "aL": t.a_l, "aR": t.a_r, "trigL": t.trig_l, "trigR": t.trig_r })
    }
    fn at(a: &[f64], p: &Value, z: f64) -> f64 {
        let g = &p["grid"];
        a[((z - g["z0"].as_f64().unwrap()) / g["h"].as_f64().unwrap()).round() as usize]
    }

    /// Eine Tiefe zwischen zwei Rasterzellen ist kein Rest, der stehen bleibt
    #[test]
    fn a_depth_between_two_cells_leaves_nothing() {
        for depth in [15.0, 15.004, 15.011, 15.017, 15.023, 15.029] {
            let o = generate(&job_with(vec![drill(20.0), bore(16.0, depth)], &|_| {})).unwrap();
            assert_eq!(codes(&o), vec![], "{depth}");
        }
    }

    /// Das Gewinde geht genau bis zum Absatz: dort steht noch der Radius der Bohrstange. Die Bohrung ist nicht zu eng,
    /// es fehlt Platz neben der Platte
    #[test]
    fn a_thread_up_to_the_step_needs_room() {
        let with = |d: f64, len: f64| hard(&generate(&job_with(vec![drill(22.0), bore(d, 12.0), thread("threadIn", 16.0, 1.5, 0.0, len)], &|_| {})).unwrap());
        assert_eq!(with(14.4, 12.0), ["threadShoulder"]);
        assert_eq!(with(14.4, 10.5), Vec::<String>::new());
        assert_eq!(with(14.0, 10.5), ["threadBoreSmall"]);
    }

    #[test]
    fn bore_with_chamfer_and_through() {
        let mut op = bore(16.0, 20.0);
        op["cham"] = json!(1);
        // Loch Ø 12 im Rohteil, geht durch
        let j = job_with(vec![op], &|a| a["s"]["job"]["holeD"] = json!(12));
        let o = generate(&j).unwrap();
        assert_eq!(codes(&o), vec![]);
        let p = serde_json::to_value(plan_for(&j).unwrap()).unwrap();
        let b = after(&j, &p);
        // Fase 1 × 45°: an der Planfläche 9, einen halben Millimeter tiefer 8,5, ab 1 mm 8
        for (z, r) in [(0.0, 9.0), (-0.5, 8.5), (-1.5, 8.0), (-19.9, 8.0)] {
            assert!((at(&b, &p, z) - r).abs() < 0.02, "z {z}: {}", at(&b, &p, z));
        }
        // geht durch: mit der Rundung der Schneide (0,4) noch 0,3 weiter
        assert!((at(&b, &p, -20.2) - 8.0).abs() < 0.02 && at(&b, &p, -20.9) == 6.0);
        assert_eq!(p["hole"].as_array().unwrap().len(), b.len());
    }

    #[test]
    fn bore_is_refused() {
        let run = |ops: Vec<Value>, f: &dyn Fn(&mut Value)| generate(&job_with(ops, f)).unwrap();
        // ohne Loch: die Stange (Ø 10,5) braucht mit 0,5 Abstand Ø 11
        let o = run(vec![bore(16.0, 15.0)], &|_| {});
        assert_eq!((codes(&o), o.gcode), (vec![("holeSmall".to_string(), Some(11.0), true)], None));
        // zu kurz gebohrt: bei Tiefe 15 muss die Spitze 5,5 / tan 59° = 3,305 tiefer
        assert_eq!(codes(&run(vec![drill(16.0), bore(16.0, 15.0)], &|_| {})), vec![("boreDrill".to_string(), Some(18.4), true)]);
        // tiefer als die Stange reicht (32), näher am Futter als erlaubt, nichts zu tun
        let long = |a: &mut Value| {
            a["s"]["job"]["stickOut"] = json!(80);
            a["profile"] = json!([[{ "z": -60, "r": 15 }, { "z": 0, "r": 15 }]]);
        };
        assert_eq!(hard(&run(vec![drill(50.0), bore(16.0, 34.0)], &long)), ["boreReach"]);
        assert_eq!(codes(&run(vec![drill(50.0), bore(16.0, 31.6)], &long)), vec![("slender".into(), Some(2.7), false)][..0].to_vec().into_iter().chain([("boreLong".to_string(), Some(3.0), false)]).collect::<Vec<_>>());
        assert_eq!(hard(&run(vec![drill(50.0), bore(16.0, 41.0)], &|_| {})), ["boreChuck"]);
        assert_eq!(codes(&run(vec![drill(20.0), bore(11.0, 15.0)], &|_| {})), vec![("boreNothing".to_string(), Some(11.0), true)]);
        assert_eq!(hard(&run(vec![drill(20.0), bore(16.0, 0.0)], &|_| {})), ["boreDepth"]);
        assert_eq!(hard(&run(vec![bore(16.0, 15.0)], &|a| {
            a["s"]["job"]["holeD"] = json!(12);
            a["s"]["job"]["tailOn"] = json!(true);
        })), ["tailBore"]);
        // Wand: Teil Ø 30, Bohrung 28,8 lässt 0,6 stehen, 29,8 nur 0,1
        assert_eq!(codes(&run(vec![drill(20.0), bore(28.8, 15.0)], &|_| {})), vec![("wallThin".to_string(), Some(0.6), false)]);
        assert_eq!(codes(&run(vec![drill(20.0), bore(29.8, 15.0)], &|_| {})), vec![("wallGone".to_string(), Some(0.1), true)]);
        assert_eq!(hard(&run(vec![bore(16.0, 15.0)], &|a| a["s"]["job"]["holeD"] = json!(30))), ["holeBig"]);
    }

    /// Topf aus der Zeichnung: außen 15, innen 9 bis −6, dann 7 bis −12
    #[test]
    fn inner_contour_from_the_drawing() {
        let cup = |a: &mut Value| {
            let pts = [(-20.0, 0.0), (-20.0, 15.0), (0.0, 15.0), (0.0, 9.0), (-6.0, 9.0), (-6.0, 7.0), (-12.0, 7.0), (-12.0, 0.0), (-20.0, 0.0)];
            a["profile"] = json!([pts.iter().map(|(z, r)| json!({ "z": z, "r": r })).collect::<Vec<_>>()]);
        };
        let mut op = bore(1.0, 1.0);
        op["draw"] = json!(true);
        let j = job_with(vec![drill(17.0), op.clone()], &cup);
        let o = generate(&j).unwrap();
        assert_eq!(codes(&o), vec![]);
        let p = serde_json::to_value(plan_for(&j).unwrap()).unwrap();
        let b = after(&j, &p);
        for (z, r) in [(-3.0, 9.0), (-8.0, 7.0), (-11.0, 7.0), (-12.5, 5.5)] {
            assert!((at(&b, &p, z) - r).abs() < 0.02, "z {z}: {}", at(&b, &p, z));
        }
        // ohne zweite Linie keine Bohrung; mit Hinterschnitt (hinten weiter) bleibt etwas stehen
        assert_eq!(hard(&generate(&job_with(vec![drill(17.0), op.clone()], &|_| {})).unwrap()), ["boreNoLine"]);
        let under = |a: &mut Value| {
            let pts = [(-20.0, 0.0), (-20.0, 15.0), (0.0, 15.0), (0.0, 7.0), (-6.0, 7.0), (-6.0, 9.0), (-12.0, 9.0), (-12.0, 0.0), (-20.0, 0.0)];
            a["profile"] = json!([pts.iter().map(|(z, r)| json!({ "z": z, "r": r })).collect::<Vec<_>>()]);
        };
        assert_eq!(codes(&generate(&job_with(vec![drill(17.0), op.clone()], &under)).unwrap()), vec![("boreUnder".to_string(), Some(2.0), false)]);
        // Loch im Rohteil weiter als die engste Stelle der Zeichnung
        let wide = |a: &mut Value| {
            cup(a);
            a["s"]["job"]["holeD"] = json!(15);
        };
        assert_eq!(hard(&generate(&job_with(vec![op], &wide)).unwrap()), ["boreOver"]);
    }

    /// Bolzen: vorne Ø 10 × 14 mit Einstich Ø 7 bei −14 … −12, dahinter Ø 30; Gewinde M10 × 1,5 von 0 bis −13
    fn bolt(a: &mut Value) {
        let pts = [(-20.0, 15.0), (-14.0, 15.0), (-14.0, 5.0), (0.0, 5.0), (0.0, 0.0)];
        a["profile"] = json!([pts.iter().map(|(z, r)| json!({ "z": z, "r": r })).collect::<Vec<_>>()]);
    }
    fn turned(more: Vec<Value>) -> Vec<Value> {
        let mut ops = vec![json!({ "kind": "rough", "on": true, "tool": "l1" }), json!({ "kind": "finish", "on": true, "tool": "l2" }), json!({ "kind": "groove", "on": true, "tool": "l3", "z": -14, "width": 3, "d": 7 })];
        ops.extend(more);
        ops
    }

    #[test]
    fn outside_thread() {
        let j = job_with(turned(vec![thread("thread", 10.0, 1.5, 0.0, 12.0)]), &bolt);
        let o = generate(&j).unwrap();
        assert_eq!(hard(&o), Vec::<String>::new());
        assert!(!o.issues.iter().any(|i| i.code.starts_with("thread")), "{:?}", codes(&o));
        let g = o.gcode.unwrap();
        let own: Vec<&str> = g.lines().skip_while(|l| !l.contains("op.thread")).collect();
        let cuts: Vec<usize> = (0..own.len()).filter(|&i| own[i].starts_with("G33")).collect();
        // Tiefe 1,0767, erster höchstens 0,2: 0,3 · 28,98 = 8,7 → 9 + 1 = 10 Durchgänge und einer ohne Zustellung
        assert_eq!(cuts.len(), 11);
        // letzter: Spitze bei 5 − 1,0767 = 3,923, von +4,5 (drei Steigungen) bis −12, ein Gang 1,5 je Umdrehung
        assert_eq!(own[*cuts.last().unwrap()], "G33 Z-12.000 K1.5");
        assert_eq!(own[cuts[9]], "G33 Z-12.000 K1.5");
        // vor jedem Schnitt im Eilgang vor das Teil und auf Tiefe, danach quer heraus
        let mut x = 0.0;
        let mut z = 0.0;
        let mut depths = Vec::new();
        for (i, l) in own.iter().enumerate() {
            if l.starts_with("G33") {
                assert_eq!(word(l, 'X'), None);
                // Start und Ende sind gleich weit verschoben: Weg immer 16,5
                assert!((z - word(l, 'Z').unwrap() - 16.5).abs() < 2e-3, "{l}");
                depths.push(x);
                assert!(own[i + 1].starts_with("G0 X"), "{}", own[i + 1]);
            }
            x = word(l, 'X').unwrap_or(x);
            z = word(l, 'Z').unwrap_or(z);
        }
        assert!((depths[10] - 3.923).abs() < 1e-3 && depths[9] == depths[10], "{depths:?}");
        // erster Durchgang: 1,0767 · √(0,3 / 9) = 0,1966
        assert!((depths[0] - (5.0 - 0.1966)).abs() < 1e-3, "{depths:?}");
        // Drehzahl: 500 mm/min ÷ 1,5 mm = 333 U/min, bei allen Durchgängen gleich, und sie steht vor dem ersten Schnitt
        let speeds: Vec<f64> = own[..=cuts[10]].iter().filter(|l| l.starts_with("M3")).map(|l| word(l, 'S').unwrap()).collect();
        assert_eq!(speeds, [333.0]);
        assert!(own[..cuts[0]].iter().any(|l| l.starts_with("G4 P")));
        // Rillen im Abstand der Steigung: tief bei −12, −10,5 …, Kamm dazwischen
        let p = serde_json::to_value(plan_for(&j).unwrap()).unwrap();
        let s: Vec<f64> = serde_json::from_value(state(&j, &p)["s"].clone()).unwrap();
        for k in 0..7 {
            let z = -10.5 + 1.5 * k as f64;
            assert!((at(&s, &p, z) - 3.923).abs() < 0.03, "{z}: {}", at(&s, &p, z));
            assert!(at(&s, &p, z + 0.75) > 4.9, "{z}: {}", at(&s, &p, z + 0.75));
        }
    }

    #[test]
    fn threads_are_refused() {
        let run = |ops: Vec<Value>, f: &dyn Fn(&mut Value)| generate(&job_with(ops, f)).unwrap();
        let t = |d: f64, p: f64, z: f64, l: f64| turned(vec![thread("thread", d, p, z, l)]);
        // Steuerung liest die Spindel nicht mit
        assert_eq!(hard(&run(t(10.0, 1.5, 0.0, 12.0), &|a| {
            bolt(a);
            a["s"]["out"] = json!({ "xMode": "radius", "xSign": 1, "spindle": "auto", "dir": "M3" });
        })), ["threadSync"]);
        // Bolzen zu dick für M8, zu dünn für M12, zu nah am Bund, nicht auf dem Teil
        assert_eq!(hard(&run(t(8.0, 1.25, 0.0, 12.0), &bolt)), ["threadBig"]);
        assert!(run(t(12.0, 1.75, 0.0, 12.0), &bolt).issues.iter().any(|i| i.code == "threadThin" && !i.hard));
        assert_eq!(hard(&run(t(10.0, 1.5, 0.0, 13.0), &bolt)), ["threadShoulder"]);
        assert!(hard(&run(t(10.0, 1.5, 0.0, 25.0), &bolt)).contains(&"threadOutside".to_string()));
        // fängt mitten auf dem Bolzen an: beim Anlauf wäre der Stahl schon im Material
        assert_eq!(hard(&run(t(10.0, 1.5, -5.0, 7.0), &bolt)), ["threadLead"]);
        assert_eq!(hard(&run(t(10.0, 0.0, 0.0, 12.0), &bolt)), ["threadBad"]);
        // Spitze 0,06 zu rund für Steigung 0,25 (höchstens 0,05); 0,25 liegt auch nicht im Bereich der Platte
        let o = run(t(10.0, 0.25, 0.0, 12.0), &bolt);
        assert_eq!(hard(&o), ["threadNose"]);
        assert!(o.issues.iter().any(|i| i.code == "threadPitch" && !i.hard));
        // ohne Einstich am Ende nur ein Hinweis
        let o = run(t(10.0, 1.5, 0.0, 8.0), &bolt);
        assert_eq!((hard(&o).len(), o.issues.iter().any(|i| i.code == "threadRunout")), (0, true));
    }

    /// M16 × 1,5 innen: Kernloch 14,376; Spitze am Ende bei 8 + 1,299 / 8 − 0,05 = 8,112
    #[test]
    fn inside_thread() {
        let ops = |d: f64, l: f64| vec![drill(24.0), bore(d, 16.0), thread("threadIn", 16.0, 1.5, 0.0, l)];
        let thick = |a: &mut Value| a["profile"] = json!([[{ "z": -30, "r": 15 }, { "z": 0, "r": 15 }]]);
        let j = job_with(ops(14.4, 12.0), &thick);
        let o = generate(&j).unwrap();
        assert_eq!(codes(&o), vec![("threadRunout".to_string(), None, false)]);
        let g = o.gcode.unwrap();
        let own: Vec<&str> = g.lines().skip_while(|l| !l.contains("op.threadIn")).collect();
        let last = own.iter().rposition(|l| l.starts_with("G33")).unwrap();
        assert_eq!(own[last], "G33 Z-12.000 K1.5");
        let deep = own[..last].iter().rev().find_map(|l| word(l, 'X')).unwrap();
        assert!((deep - 8.112).abs() < 2e-3, "{deep}");
        // nach dem Schnitt zur Mitte hin, nie nach außen; heraus erst längs, dann quer
        let out = word(own[last + 1], 'X').unwrap();
        assert!(own[last + 1].starts_with("G0 X") && out < 7.2 && out > 6.0, "{}", own[last + 1]);
        assert!(own[last + 2].starts_with("G0 Z5.000") && own[last + 3].starts_with("G0 X18.000"), "{}", own[last..].join("\n"));
        let p = serde_json::to_value(plan_for(&j).unwrap()).unwrap();
        let b = after(&j, &p);
        assert!((at(&b, &p, -6.0) - 8.112).abs() < 0.03 && at(&b, &p, -6.75) < 7.3);
        // Loch zu klein (nur gebohrt) oder zu groß; am Grund der Bohrung braucht die Platte Platz (0,9)
        assert_eq!(codes(&generate(&job_with(ops(13.6, 12.0), &thick)).unwrap()), vec![("threadBoreSmall".to_string(), Some(14.38), true)]);
        assert!(codes(&generate(&job_with(ops(15.0, 12.0), &thick)).unwrap()).iter().any(|c| c.0 == "threadBoreBig" && !c.2));
        assert_eq!(hard(&generate(&job_with(ops(14.4, 15.5), &thick)).unwrap()), ["threadShoulder"]);
    }

    /// Jede Form, die sich eingeben lässt, gibt ein Programm oder eine Meldung – nie einen Absturz, nie einen Schnitt ins Futter
    #[test]
    fn odd_values_do_not_crash() {
        let vals = [0.0, 0.1, 3.0, 14.4, 16.0, 29.9, 40.0, 1000.0];
        let mut programs = 0;
        for (i, d) in vals.iter().enumerate() {
            for (k, l) in vals.iter().enumerate() {
                for kind in ["bore", "thread", "threadIn"] {
                    let mut op = if kind == "bore" { bore(*d, *l) } else { thread(kind, *d, vals[(i + k) % 3] + 0.5, -vals[k % 3], *l) };
                    op["cham"] = json!(vals[(i * k) % 4]);
                    let o = generate(&job_with(vec![drill(24.0), op], &|_| {})).unwrap();
                    assert!(o.gcode.is_some() || !o.issues.is_empty() || o.runs == 0);
                    for l in o.gcode.iter().flat_map(|g| g.lines()) {
                        assert!(!l.contains("NaN") && !l.contains("inf"), "{l}");
                        assert!(word(l, 'Z').is_none_or(|z| z > -40.0 + 2.9), "{kind} {d} {l}");
                    }
                    programs += o.gcode.is_some() as usize;
                }
            }
        }
        assert!(programs > 10, "{programs}");
    }
}
