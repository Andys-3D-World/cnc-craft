//! SEHR VIELE FORMEN AUF MEHRERE KERNE VERTEILEN: eine Zeichnung mit 50.000 Linien einmal durchzugehen dauert auf einem Kern
//! 10 bis 30 ms – beim Ziehen mit der Maus wäre das bei jedem Bild zu viel. Die Liste wird in Stücke geteilt, die Antworten
//! kommen in der Reihenfolge der Liste zurück. Kleine Zeichnungen rechnet der Aufrufer selbst, ohne Umweg.

/// so viele Formen schafft ein Kern in etwa 1 ms; darunter lohnt sich das Verteilen nicht
const PART: usize = 2_500;

/// `f` bekommt die Stelle, an der das Stück anfängt, und das Stück. `f` darf nichts aus `thread_local` fragen
/// (z. B. laserview::unseen): dort steht im anderen Faden nichts
pub fn parts<I: Sync, T: Send>(list: &[I], f: impl Fn(usize, &[I]) -> T + Sync) -> Vec<T> {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    split(list, cores.min(list.len() / PART).max(1), f)
}

fn split<I: Sync, T: Send>(list: &[I], n: usize, f: impl Fn(usize, &[I]) -> T + Sync) -> Vec<T> {
    if n < 2 {
        return vec![f(0, list)];
    }
    let (step, f) = (list.len().div_ceil(n).max(1), &f);
    std::thread::scope(|sc| {
        let mut rest = list.chunks(step).enumerate();
        // das erste Stück rechnet der Aufrufer, solange die anderen laufen
        let first = rest.next();
        let run: Vec<_> = rest.map(|(k, part)| sc.spawn(move || f(k * step, part))).collect();
        let mut out: Vec<T> = first.map(|(_, part)| f(0, part)).into_iter().collect();
        out.extend(run.into_iter().map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e))));
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_come_back_in_order() {
        for len in [0, 1, 7, 100, 20_011] {
            let list: Vec<usize> = (0..len).collect();
            for n in [1, 2, 3, 8] {
                let got = split(&list, n, |at, part| (at, part.to_vec()));
                assert!(got.iter().all(|(at, p)| p.first().is_none_or(|x| x == at)));
                assert_eq!(got.into_iter().flat_map(|g| g.1).collect::<Vec<_>>(), list);
            }
            assert_eq!(parts(&list, |_, p| p.len()).iter().sum::<usize>(), len);
        }
    }
}
