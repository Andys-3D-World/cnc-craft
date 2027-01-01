//! ARBEIT AUF MEHRERE KERNE VERTEILEN: gleiche, voneinander unabhängige Rechnungen nebeneinander, die Antworten in der
//! alten Reihenfolge. Ohne Fenster, damit das Ergebnis immer dasselbe ist wie nacheinander gerechnet.
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// `f` für 0 … n rechnen
pub fn each<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    // einen Kern frei lassen: das Fenster soll dabei flüssig bleiben
    let threads = std::thread::available_parallelism().map_or(1, |c| c.get().saturating_sub(1)).clamp(1, 8).min(n);
    if threads < 2 {
        return (0..n).map(f).collect();
    }
    let next = AtomicUsize::new(0);
    let mut all: Vec<(usize, T)> = std::thread::scope(|s| {
        let work = || {
            let mut own = Vec::new();
            loop {
                let i = next.fetch_add(1, Relaxed);
                if i >= n {
                    return own;
                }
                own.push((i, f(i)));
            }
        };
        let hands: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
        hands.into_iter().flat_map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    all.sort_by_key(|x| x.0);
    all.into_iter().map(|x| x.1).collect()
}

/// `f` für 0, 1, 2 … rechnen, bis es das erste Mal None gibt (oder `most` erreicht ist): die Antworten davor, der Reihe nach.
/// Für Ringe, die immer weiter nach innen wandern, bis nichts mehr übrig ist. Ist es schnell vorbei, rechnet nur ein Kern, denn
/// neue Helfer zu starten dauert länger als ein paar kleine Ringe
pub fn until<T: Send>(most: usize, f: impl Fn(usize) -> Option<T> + Sync) -> Vec<T> {
    let start = std::time::Instant::now();
    let mut out = Vec::new();
    while out.len() < most && start.elapsed().as_millis() < 3 {
        match f(out.len()) {
            Some(x) => out.push(x),
            None => return out,
        }
    }
    let threads = std::thread::available_parallelism().map_or(1, |c| c.get().saturating_sub(1)).clamp(1, 8);
    // die nächste freie Nummer und die erste, bei der nichts mehr kam
    let (next, end) = (AtomicUsize::new(out.len()), AtomicUsize::new(most));
    let work = || {
        let mut own = Vec::new();
        loop {
            let i = next.fetch_add(1, Relaxed);
            if i >= end.load(Relaxed) {
                return own;
            }
            match f(i) {
                Some(x) => own.push((i, x)),
                None => _ = end.fetch_min(i, Relaxed),
            }
        }
    };
    let mut rest: Vec<(usize, T)> = std::thread::scope(|s| {
        let hands: Vec<_> = (1..threads).map(|_| s.spawn(&work)).collect();
        let mut all = work();
        all.extend(hands.into_iter().flat_map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e))));
        all
    });
    // was hinter dem Ende schon gerechnet war, zählt nicht
    let end = end.into_inner();
    rest.retain(|x| x.0 < end);
    rest.sort_by_key(|x| x.0);
    out.extend(rest.into_iter().map(|x| x.1));
    out
}

#[cfg(test)]
mod tests {
    /// exactly what one after another gives, also when later numbers would answer again
    #[test]
    fn until_stops_at_the_first_gap() {
        for slow in [false, true] {
            for end in [0, 1, 2, 7, 40] {
                let f = |i: usize| {
                    if slow {
                        std::thread::sleep(std::time::Duration::from_micros(1500 - 300 * (i as u64 % 4)));
                    }
                    (i != end && i != end + 3).then_some(i * 2)
                };
                assert_eq!(super::until(100, f), (0..end).map(|i| i * 2).collect::<Vec<_>>(), "{slow} {end}");
                assert_eq!(super::until(5, f).len(), end.min(5), "{slow} {end}");
            }
        }
    }

    /// every number exactly once and in order, also with less work than cores
    #[test]
    fn answers_keep_their_order() {
        for n in [0, 1, 3, 1000] {
            assert_eq!(super::each(n, |i| i * i), (0..n).map(|i| i * i).collect::<Vec<_>>());
        }
    }
}
