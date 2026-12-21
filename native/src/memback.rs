//! GROSSE SPEICHERBLÖCKE DIREKT VOM SYSTEM (nur macOS): die Speicherverwaltung von macOS behält große, schon freigegebene
//! Blöcke auf Vorrat – nach dem Lesen eines Fotos für den Laser (Millionen Zeilen) über 1 GB. Blöcke ab `BIG` kommen
//! deshalb mit mmap vom System und gehen beim Freigeben sofort zurück; alles Kleinere läuft wie immer über `System`.
//! Linux (glibc) und Windows machen das bei großen Blöcken von selbst.
#![cfg(target_os = "macos")]
use std::alloc::{GlobalAlloc, Layout, System};
use std::ffi::{c_int, c_void};
use std::ptr;

/// ab hier direkt vom System. Groß genug, dass beim Zeichnen nichts davon betroffen ist
const BIG: usize = 16 << 20;
/// Seitengröße: 16 KB bei Apple-Chips, 4 KB bei Intel – Vielfache von 16 KB passen bei beiden
const PAGE: usize = 16 << 10;

const PROT_READ_WRITE: c_int = 1 | 2;
const MAP_PRIVATE_ANON: c_int = 0x0002 | 0x1000;

extern "C" {
    fn mmap(addr: *mut c_void, len: usize, prot: c_int, flags: c_int, fd: c_int, offset: i64) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> c_int;
}

pub struct Memory;

/// Nur Größe und Ausrichtung entscheiden: Freigeben kommt so immer auf denselben Weg wie Anfordern
fn direct(size: usize, align: usize) -> bool {
    size >= BIG && align <= 4096
}

/// auf ganze Seiten aufgerundet (Layout erlaubt höchstens isize::MAX, das läuft nicht über)
fn pages(size: usize) -> usize {
    size.div_ceil(PAGE) * PAGE
}

// SAFETY: große Blöcke gehören genau einer mmap-Zuordnung mit `pages(size)` Bytes; alles andere geht unverändert an `System`
unsafe impl GlobalAlloc for Memory {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if !direct(l.size(), l.align()) {
            return System.alloc(l);
        }
        let p = mmap(ptr::null_mut(), pages(l.size()), PROT_READ_WRITE, MAP_PRIVATE_ANON, -1, 0);
        // MAP_FAILED = −1
        if p as isize == -1 {
            ptr::null_mut()
        } else {
            p.cast()
        }
    }

    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        // frische Seiten sind schon 0
        if direct(l.size(), l.align()) {
            self.alloc(l)
        } else {
            System.alloc_zeroed(l)
        }
    }

    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if direct(l.size(), l.align()) {
            munmap(p.cast(), pages(l.size()));
        } else {
            System.dealloc(p, l);
        }
    }

    unsafe fn realloc(&self, p: *mut u8, l: Layout, size: usize) -> *mut u8 {
        let (was, now) = (direct(l.size(), l.align()), direct(size, l.align()));
        if !was && !now {
            return System.realloc(p, l, size);
        }
        if was && now && pages(size) <= pages(l.size()) {
            // kleiner: nur die Seiten am Ende zurückgeben
            let (old, new) = (pages(l.size()), pages(size));
            if new < old {
                munmap(p.add(new).cast(), old - new);
            }
            return p;
        }
        let q = self.alloc(Layout::from_size_align_unchecked(size, l.align()));
        if !q.is_null() {
            ptr::copy_nonoverlapping(p, q, l.size().min(size));
            self.dealloc(p, l);
        }
        q
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_grow_and_shrink_without_losing_anything() {
        // über die Grenze wachsen (klein → groß → größer), dann kürzen: in den Seiten und wieder unter die Grenze
        let n = 3 * BIG / 4;
        let mut v: Vec<u32> = Vec::new();
        for i in 0..n as u32 {
            v.push(i);
        }
        let ok = |v: &[u32]| v.iter().enumerate().all(|(i, x)| i as u32 == *x);
        assert!(ok(&v));
        for len in [n / 2, BIG / 4 + 1, BIG / 4 - 1, 10] {
            v.truncate(len);
            v.shrink_to_fit();
            assert!(v.len() == len && ok(&v), "{len}");
        }
        assert!(vec![0u8; BIG + 5].iter().all(|b| *b == 0));
        assert_eq!((pages(BIG), pages(BIG + 1)), (BIG, BIG + PAGE));
    }

    #[test]
    fn many_threads_at_once() {
        std::thread::scope(|s| {
            for t in 0..4u8 {
                s.spawn(move || {
                    for k in 0..6 {
                        let v = vec![t; BIG + k * 12345];
                        assert!(v.iter().step_by(4096).all(|b| *b == t) && v.last() == Some(&t));
                    }
                });
            }
        });
    }
}
