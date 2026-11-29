//! EARCUT – Fläche mit Löchern in Dreiecke zerlegen. Übertragung von earcut 3.0.2 (Mapbox, ISC-Lizenz), das im Fenster
//! benutzt wird (`node_modules/earcut/src/earcut.js`), Zeile für Zeile, damit dieselben Dreiecke herauskommen.
//! Die verketteten Knoten liegen in einem Feld; Verweise sind Stellen darin.
//!
//! ISC License – Copyright (c) 2024, Mapbox. Permission to use, copy, modify, and/or distribute this software for any
//! purpose with or without fee is hereby granted, provided that the above copyright notice and this permission notice
//! appear in all copies. THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES WITH REGARD TO THIS
//! SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS.

use crate::gcodesim::{mn, mx};

#[derive(Clone, Debug)]
struct Node {
    i: usize,
    x: f64,
    y: f64,
    prev: usize,
    next: usize,
    z: i32,
    prev_z: Option<usize>,
    next_z: Option<usize>,
    steiner: bool,
}

struct E {
    n: Vec<Node>,
}

/// JavaScript `| 0`
fn to_int32(v: f64) -> i32 {
    if !v.is_finite() {
        return 0;
    }
    let t = v.trunc();
    let m = t.rem_euclid(4294967296.0);
    (m as u64 as u32) as i32
}
fn truthy(v: f64) -> bool {
    v != 0.0 && !v.is_nan()
}

impl E {
    fn create(&mut self, i: usize, x: f64, y: f64) -> usize {
        let k = self.n.len();
        self.n.push(Node { i, x, y, prev: k, next: k, z: 0, prev_z: None, next_z: None, steiner: false });
        k
    }
    fn insert(&mut self, i: usize, x: f64, y: f64, last: Option<usize>) -> usize {
        let p = self.create(i, x, y);
        match last {
            None => {
                self.n[p].prev = p;
                self.n[p].next = p;
            }
            Some(l) => {
                let ln = self.n[l].next;
                self.n[p].next = ln;
                self.n[p].prev = l;
                self.n[ln].prev = p;
                self.n[l].next = p;
            }
        }
        p
    }
    fn remove(&mut self, p: usize) {
        let (pp, pn) = (self.n[p].prev, self.n[p].next);
        self.n[pn].prev = pp;
        self.n[pp].next = pn;
        if let Some(pz) = self.n[p].prev_z {
            self.n[pz].next_z = self.n[p].next_z;
        }
        if let Some(nz) = self.n[p].next_z {
            self.n[nz].prev_z = self.n[p].prev_z;
        }
    }
    fn area(&self, p: usize, q: usize, r: usize) -> f64 {
        let (p, q, r) = (&self.n[p], &self.n[q], &self.n[r]);
        (q.y - p.y) * (r.x - q.x) - (q.x - p.x) * (r.y - q.y)
    }
    fn equals(&self, a: usize, b: usize) -> bool {
        self.n[a].x == self.n[b].x && self.n[a].y == self.n[b].y
    }
    fn next(&self, p: usize) -> usize {
        self.n[p].next
    }
    fn prev(&self, p: usize) -> usize {
        self.n[p].prev
    }

    fn linked_list(&mut self, data: &[f64], start: usize, end: usize, dim: usize, clockwise: bool) -> Option<usize> {
        let mut last: Option<usize> = None;
        if clockwise == (signed_area(data, start, end, dim) > 0.0) {
            let mut i = start;
            while i < end {
                last = Some(self.insert(i / dim, data[i], data[i + 1], last));
                i += dim;
            }
        } else {
            let mut i = end as isize - dim as isize;
            while i >= start as isize {
                let iu = i as usize;
                last = Some(self.insert(iu / dim, data[iu], data[iu + 1], last));
                i -= dim as isize;
            }
        }
        if let Some(l) = last {
            if self.equals(l, self.next(l)) {
                self.remove(l);
                last = Some(self.next(l));
            }
        }
        last
    }

    fn filter_points(&mut self, start: Option<usize>, end: Option<usize>) -> Option<usize> {
        let start = start?;
        let mut end = end.unwrap_or(start);
        let mut p = start;
        loop {
            let mut again = false;
            if !self.n[p].steiner && (self.equals(p, self.next(p)) || self.area(self.prev(p), p, self.next(p)) == 0.0) {
                self.remove(p);
                p = self.prev(p);
                end = p;
                if p == self.next(p) {
                    break;
                }
                again = true;
            } else {
                p = self.next(p);
            }
            if !(again || p != end) {
                break;
            }
        }
        Some(end)
    }

    #[allow(clippy::too_many_arguments)]
    fn earcut_linked(&mut self, ear: Option<usize>, tris: &mut Vec<usize>, dim: usize, min_x: f64, min_y: f64, inv: f64, pass: u8) {
        let Some(mut ear) = ear else { return };
        if pass == 0 && truthy(inv) {
            self.index_curve(ear, min_x, min_y, inv);
        }
        let mut stop = ear;
        while self.prev(ear) != self.next(ear) {
            let (prev, next) = (self.prev(ear), self.next(ear));
            let is_ear = if truthy(inv) { self.is_ear_hashed(ear, min_x, min_y, inv) } else { self.is_ear(ear) };
            if is_ear {
                tris.push(self.n[prev].i);
                tris.push(self.n[ear].i);
                tris.push(self.n[next].i);
                self.remove(ear);
                ear = self.next(next);
                stop = self.next(next);
                continue;
            }
            ear = next;
            if ear == stop {
                if pass == 0 {
                    let f = self.filter_points(Some(ear), None);
                    self.earcut_linked(f, tris, dim, min_x, min_y, inv, 1);
                } else if pass == 1 {
                    let f = self.filter_points(Some(ear), None).unwrap();
                    let e = self.cure_local_intersections(f, tris);
                    self.earcut_linked(e, tris, dim, min_x, min_y, inv, 2);
                } else if pass == 2 {
                    self.split_earcut(ear, tris, dim, min_x, min_y, inv);
                }
                break;
            }
        }
    }

    fn is_ear(&self, ear: usize) -> bool {
        let (a, b, c) = (self.prev(ear), ear, self.next(ear));
        if self.area(a, b, c) >= 0.0 {
            return false;
        }
        let (ax, bx, cx, ay, by, cy) = (self.n[a].x, self.n[b].x, self.n[c].x, self.n[a].y, self.n[b].y, self.n[c].y);
        let (x0, y0, x1, y1) = (mn(mn(ax, bx), cx), mn(mn(ay, by), cy), mx(mx(ax, bx), cx), mx(mx(ay, by), cy));
        let mut p = self.next(c);
        while p != a {
            let (px, py) = (self.n[p].x, self.n[p].y);
            if px >= x0 && px <= x1 && py >= y0 && py <= y1 && point_in_triangle_except_first(ax, ay, bx, by, cx, cy, px, py) && self.area(self.prev(p), p, self.next(p)) >= 0.0 {
                return false;
            }
            p = self.next(p);
        }
        true
    }

    fn is_ear_hashed(&self, ear: usize, min_x: f64, min_y: f64, inv: f64) -> bool {
        let (a, b, c) = (self.prev(ear), ear, self.next(ear));
        if self.area(a, b, c) >= 0.0 {
            return false;
        }
        let (ax, bx, cx, ay, by, cy) = (self.n[a].x, self.n[b].x, self.n[c].x, self.n[a].y, self.n[b].y, self.n[c].y);
        let (x0, y0, x1, y1) = (mn(mn(ax, bx), cx), mn(mn(ay, by), cy), mx(mx(ax, bx), cx), mx(mx(ay, by), cy));
        let min_z = z_order(x0, y0, min_x, min_y, inv);
        let max_z = z_order(x1, y1, min_x, min_y, inv);
        let (mut p, mut n) = (self.n[ear].prev_z, self.n[ear].next_z);
        let hit = |q: usize| -> bool {
            let (qx, qy) = (self.n[q].x, self.n[q].y);
            qx >= x0 && qx <= x1 && qy >= y0 && qy <= y1 && q != a && q != c && point_in_triangle_except_first(ax, ay, bx, by, cx, cy, qx, qy) && self.area(self.prev(q), q, self.next(q)) >= 0.0
        };
        while let (Some(pp), Some(nn)) = (p, n) {
            if !(self.n[pp].z >= min_z && self.n[nn].z <= max_z) {
                break;
            }
            if hit(pp) {
                return false;
            }
            p = self.n[pp].prev_z;
            if hit(nn) {
                return false;
            }
            n = self.n[nn].next_z;
        }
        while let Some(pp) = p {
            if self.n[pp].z < min_z {
                break;
            }
            if hit(pp) {
                return false;
            }
            p = self.n[pp].prev_z;
        }
        while let Some(nn) = n {
            if self.n[nn].z > max_z {
                break;
            }
            if hit(nn) {
                return false;
            }
            n = self.n[nn].next_z;
        }
        true
    }

    fn cure_local_intersections(&mut self, start: usize, tris: &mut Vec<usize>) -> Option<usize> {
        let (mut p, mut start) = (start, start);
        loop {
            let a = self.prev(p);
            let b = self.next(self.next(p));
            if !self.equals(a, b) && self.intersects(a, p, self.next(p), b) && self.locally_inside(a, b) && self.locally_inside(b, a) {
                tris.push(self.n[a].i);
                tris.push(self.n[p].i);
                tris.push(self.n[b].i);
                self.remove(p);
                let pn = self.next(p);
                self.remove(pn);
                p = b;
                start = b;
            }
            p = self.next(p);
            if p == start {
                break;
            }
        }
        self.filter_points(Some(p), None)
    }

    fn split_earcut(&mut self, start: usize, tris: &mut Vec<usize>, dim: usize, min_x: f64, min_y: f64, inv: f64) {
        let mut a = start;
        loop {
            let mut b = self.next(self.next(a));
            while b != self.prev(a) {
                if self.n[a].i != self.n[b].i && self.is_valid_diagonal(a, b) {
                    let c = self.split_polygon(a, b);
                    let an = self.next(a);
                    let a2 = self.filter_points(Some(a), Some(an));
                    let cn = self.next(c);
                    let c2 = self.filter_points(Some(c), Some(cn));
                    self.earcut_linked(a2, tris, dim, min_x, min_y, inv, 0);
                    self.earcut_linked(c2, tris, dim, min_x, min_y, inv, 0);
                    return;
                }
                b = self.next(b);
            }
            a = self.next(a);
            if a == start {
                break;
            }
        }
    }

    fn eliminate_holes(&mut self, data: &[f64], holes: &[usize], outer: usize, dim: usize) -> usize {
        let mut queue: Vec<usize> = Vec::new();
        for i in 0..holes.len() {
            let start = holes[i] * dim;
            let end = if i < holes.len() - 1 { holes[i + 1] * dim } else { data.len() };
            let Some(list) = self.linked_list(data, start, end, dim, false) else { continue };
            if list == self.next(list) {
                self.n[list].steiner = true;
            }
            queue.push(self.get_leftmost(list));
        }
        queue.sort_by(|&a, &b| {
            let r = self.compare_xy_slope(a, b);
            r.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut outer = outer;
        for &h in &queue {
            outer = self.eliminate_hole(h, outer);
        }
        outer
    }

    fn compare_xy_slope(&self, a: usize, b: usize) -> f64 {
        let (na, nb) = (&self.n[a], &self.n[b]);
        let mut r = na.x - nb.x;
        if r == 0.0 {
            r = na.y - nb.y;
            if r == 0.0 {
                let (an, bn) = (&self.n[na.next], &self.n[nb.next]);
                let a_slope = (an.y - na.y) / (an.x - na.x);
                let b_slope = (bn.y - nb.y) / (bn.x - nb.x);
                r = a_slope - b_slope;
            }
        }
        r
    }

    fn eliminate_hole(&mut self, hole: usize, outer: usize) -> usize {
        let Some(bridge) = self.find_hole_bridge(hole, outer) else { return outer };
        let br = self.split_polygon(bridge, hole);
        let brn = self.next(br);
        self.filter_points(Some(br), Some(brn));
        let bn = self.next(bridge);
        self.filter_points(Some(bridge), Some(bn)).unwrap()
    }

    fn find_hole_bridge(&self, hole: usize, outer: usize) -> Option<usize> {
        let mut p = outer;
        let (hx, hy) = (self.n[hole].x, self.n[hole].y);
        let mut qx = f64::NEG_INFINITY;
        let mut m: Option<usize> = None;
        if self.equals(hole, p) {
            return Some(p);
        }
        loop {
            let pn = self.next(p);
            if self.equals(hole, pn) {
                return Some(pn);
            } else if hy <= self.n[p].y && hy >= self.n[pn].y && self.n[pn].y != self.n[p].y {
                let x = self.n[p].x + (hy - self.n[p].y) * (self.n[pn].x - self.n[p].x) / (self.n[pn].y - self.n[p].y);
                if x <= hx && x > qx {
                    qx = x;
                    let mm = if self.n[p].x < self.n[pn].x { p } else { pn };
                    m = Some(mm);
                    if x == hx {
                        return Some(mm);
                    }
                }
            }
            p = pn;
            if p == outer {
                break;
            }
        }
        let mut m = m?;
        let stop = m;
        let (mxx, myy) = (self.n[m].x, self.n[m].y);
        let mut tan_min = f64::INFINITY;
        p = m;
        loop {
            let (px, py) = (self.n[p].x, self.n[p].y);
            if hx >= px && px >= mxx && hx != px && point_in_triangle(if hy < myy { hx } else { qx }, hy, mxx, myy, if hy < myy { qx } else { hx }, hy, px, py) {
                let tan = (hy - py).abs() / (hx - px);
                if self.locally_inside(p, hole) && (tan < tan_min || (tan == tan_min && (px > self.n[m].x || (px == self.n[m].x && self.sector_contains_sector(m, p))))) {
                    m = p;
                    tan_min = tan;
                }
            }
            p = self.next(p);
            if p == stop {
                break;
            }
        }
        Some(m)
    }

    fn sector_contains_sector(&self, m: usize, p: usize) -> bool {
        self.area(self.prev(m), m, self.prev(p)) < 0.0 && self.area(self.next(p), m, self.next(m)) < 0.0
    }

    fn index_curve(&mut self, start: usize, min_x: f64, min_y: f64, inv: f64) {
        let mut p = start;
        loop {
            if self.n[p].z == 0 {
                self.n[p].z = z_order(self.n[p].x, self.n[p].y, min_x, min_y, inv);
            }
            self.n[p].prev_z = Some(self.n[p].prev);
            self.n[p].next_z = Some(self.n[p].next);
            p = self.next(p);
            if p == start {
                break;
            }
        }
        let pz = self.n[p].prev_z.unwrap();
        self.n[pz].next_z = None;
        self.n[p].prev_z = None;
        self.sort_linked(p);
    }

    fn sort_linked(&mut self, list: usize) -> Option<usize> {
        let mut list = Some(list);
        let mut in_size = 1;
        loop {
            let mut p = list;
            list = None;
            let mut tail: Option<usize> = None;
            let mut num_merges = 0;
            while let Some(pp) = p {
                num_merges += 1;
                let mut q = Some(pp);
                let mut p_size = 0;
                for _ in 0..in_size {
                    p_size += 1;
                    q = q.and_then(|x| self.n[x].next_z);
                    if q.is_none() {
                        break;
                    }
                }
                let mut q_size = in_size;
                let mut pcur = Some(pp);
                while p_size > 0 || (q_size > 0 && q.is_some()) {
                    let e;
                    if p_size != 0 && (q_size == 0 || q.is_none() || self.n[pcur.unwrap()].z <= self.n[q.unwrap()].z) {
                        e = pcur.unwrap();
                        pcur = self.n[e].next_z;
                        p_size -= 1;
                    } else {
                        e = q.unwrap();
                        q = self.n[e].next_z;
                        q_size -= 1;
                    }
                    match tail {
                        Some(t) => self.n[t].next_z = Some(e),
                        None => list = Some(e),
                    }
                    self.n[e].prev_z = tail;
                    tail = Some(e);
                }
                p = q;
            }
            if let Some(t) = tail {
                self.n[t].next_z = None;
            }
            in_size *= 2;
            if num_merges <= 1 {
                break;
            }
        }
        list
    }

    fn get_leftmost(&self, start: usize) -> usize {
        let (mut p, mut left) = (start, start);
        loop {
            if self.n[p].x < self.n[left].x || (self.n[p].x == self.n[left].x && self.n[p].y < self.n[left].y) {
                left = p;
            }
            p = self.next(p);
            if p == start {
                break;
            }
        }
        left
    }

    fn is_valid_diagonal(&self, a: usize, b: usize) -> bool {
        let (an, ap, bp) = (self.next(a), self.prev(a), self.prev(b));
        self.n[an].i != self.n[b].i
            && self.n[ap].i != self.n[b].i
            && !self.intersects_polygon(a, b)
            && ((self.locally_inside(a, b) && self.locally_inside(b, a) && self.middle_inside(a, b) && (truthy(self.area(ap, a, bp)) || truthy(self.area(a, bp, b))))
                || (self.equals(a, b) && self.area(ap, a, an) > 0.0 && self.area(bp, b, self.next(b)) > 0.0))
    }

    fn intersects(&self, p1: usize, q1: usize, p2: usize, q2: usize) -> bool {
        let o1 = sign(self.area(p1, q1, p2));
        let o2 = sign(self.area(p1, q1, q2));
        let o3 = sign(self.area(p2, q2, p1));
        let o4 = sign(self.area(p2, q2, q1));
        if o1 != o2 && o3 != o4 {
            return true;
        }
        (o1 == 0 && self.on_segment(p1, p2, q1)) || (o2 == 0 && self.on_segment(p1, q2, q1)) || (o3 == 0 && self.on_segment(p2, p1, q2)) || (o4 == 0 && self.on_segment(p2, q1, q2))
    }

    fn on_segment(&self, p: usize, q: usize, r: usize) -> bool {
        let (p, q, r) = (&self.n[p], &self.n[q], &self.n[r]);
        q.x <= mx(p.x, r.x) && q.x >= mn(p.x, r.x) && q.y <= mx(p.y, r.y) && q.y >= mn(p.y, r.y)
    }

    fn intersects_polygon(&self, a: usize, b: usize) -> bool {
        let mut p = a;
        loop {
            let pn = self.next(p);
            if self.n[p].i != self.n[a].i && self.n[pn].i != self.n[a].i && self.n[p].i != self.n[b].i && self.n[pn].i != self.n[b].i && self.intersects(p, pn, a, b) {
                return true;
            }
            p = pn;
            if p == a {
                break;
            }
        }
        false
    }

    fn locally_inside(&self, a: usize, b: usize) -> bool {
        if self.area(self.prev(a), a, self.next(a)) < 0.0 {
            self.area(a, b, self.next(a)) >= 0.0 && self.area(a, self.prev(a), b) >= 0.0
        } else {
            self.area(a, b, self.prev(a)) < 0.0 || self.area(a, self.next(a), b) < 0.0
        }
    }

    fn middle_inside(&self, a: usize, b: usize) -> bool {
        let mut p = a;
        let mut inside = false;
        let (px, py) = ((self.n[a].x + self.n[b].x) / 2.0, (self.n[a].y + self.n[b].y) / 2.0);
        loop {
            let pn = self.next(p);
            let (q, r) = (&self.n[p], &self.n[pn]);
            if (q.y > py) != (r.y > py) && r.y != q.y && px < (r.x - q.x) * (py - q.y) / (r.y - q.y) + q.x {
                inside = !inside;
            }
            p = pn;
            if p == a {
                break;
            }
        }
        inside
    }

    fn split_polygon(&mut self, a: usize, b: usize) -> usize {
        let a2 = self.create(self.n[a].i, self.n[a].x, self.n[a].y);
        let b2 = self.create(self.n[b].i, self.n[b].x, self.n[b].y);
        let (an, bp) = (self.n[a].next, self.n[b].prev);
        self.n[a].next = b;
        self.n[b].prev = a;
        self.n[a2].next = an;
        self.n[an].prev = a2;
        self.n[b2].next = a2;
        self.n[a2].prev = b2;
        self.n[bp].next = b2;
        self.n[b2].prev = bp;
        b2
    }
}

fn z_order(x: f64, y: f64, min_x: f64, min_y: f64, inv: f64) -> i32 {
    let mut x = to_int32((x - min_x) * inv);
    let mut y = to_int32((y - min_y) * inv);
    x = (x | x.wrapping_shl(8)) & 0x00FF00FF;
    x = (x | x.wrapping_shl(4)) & 0x0F0F0F0F;
    x = (x | x.wrapping_shl(2)) & 0x33333333;
    x = (x | x.wrapping_shl(1)) & 0x55555555;
    y = (y | y.wrapping_shl(8)) & 0x00FF00FF;
    y = (y | y.wrapping_shl(4)) & 0x0F0F0F0F;
    y = (y | y.wrapping_shl(2)) & 0x33333333;
    y = (y | y.wrapping_shl(1)) & 0x55555555;
    x | y.wrapping_shl(1)
}

#[allow(clippy::too_many_arguments)]
fn point_in_triangle(ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64, px: f64, py: f64) -> bool {
    (cx - px) * (ay - py) >= (ax - px) * (cy - py) && (ax - px) * (by - py) >= (bx - px) * (ay - py) && (bx - px) * (cy - py) >= (cx - px) * (by - py)
}
#[allow(clippy::too_many_arguments)]
fn point_in_triangle_except_first(ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64, px: f64, py: f64) -> bool {
    !(ax == px && ay == py) && point_in_triangle(ax, ay, bx, by, cx, cy, px, py)
}
fn sign(v: f64) -> i32 {
    if v > 0.0 {
        1
    } else if v < 0.0 {
        -1
    } else {
        0
    }
}
fn signed_area(data: &[f64], start: usize, end: usize, dim: usize) -> f64 {
    let mut sum = 0.0;
    let mut i = start;
    let mut j = end - dim;
    while i < end {
        sum += (data[j] - data[i]) * (data[i + 1] + data[j + 1]);
        j = i;
        i += dim;
    }
    sum
}

/// Dreiecke (Stellen der Punkte) wie `earcut(data, holeIndices, dim)`
pub fn earcut(data: &[f64], holes: &[usize], dim: usize) -> Vec<usize> {
    let mut e = E { n: Vec::new() };
    let has_holes = !holes.is_empty();
    let outer_len = if has_holes { holes[0] * dim } else { data.len() };
    let mut tris = Vec::new();
    let Some(mut outer) = e.linked_list(data, 0, outer_len, dim, true) else { return tris };
    if e.next(outer) == e.prev(outer) {
        return tris;
    }
    let (mut min_x, mut min_y, mut inv) = (0.0, 0.0, 0.0);
    if has_holes {
        outer = e.eliminate_holes(data, holes, outer, dim);
    }
    if data.len() > 80 * dim {
        min_x = data[0];
        min_y = data[1];
        let (mut max_x, mut max_y) = (min_x, min_y);
        let mut i = dim;
        while i < outer_len {
            let (x, y) = (data[i], data[i + 1]);
            if x < min_x {
                min_x = x;
            }
            if y < min_y {
                min_y = y;
            }
            if x > max_x {
                max_x = x;
            }
            if y > max_y {
                max_y = y;
            }
            i += dim;
        }
        inv = mx(max_x - min_x, max_y - min_y);
        inv = if inv != 0.0 { 32767.0 / inv } else { 0.0 };
    }
    e.earcut_linked(Some(outer), &mut tris, dim, min_x, min_y, inv, 0);
    tris
}
