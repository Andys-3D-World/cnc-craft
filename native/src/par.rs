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

#[cfg(test)]
mod tests {
    /// every number exactly once and in order, also with less work than cores
    #[test]
    fn answers_keep_their_order() {
        for n in [0, 1, 3, 1000] {
            assert_eq!(super::each(n, |i| i * i), (0..n).map(|i| i * i).collect::<Vec<_>>());
        }
    }
}
