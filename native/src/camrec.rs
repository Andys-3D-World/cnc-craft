//! VIDEO AUFNEHMEN im Probestück (Knopf „⏺ Aufnehmen“ wie start_recording/stop_recording in src-ui/camtech.rs).
//!
//! Die App nimmt mit dem MediaRecorder des Browsers WebM auf. Ohne Browser schreibt das Probestück eine
//! **AVI-Datei mit MJPEG** (jedes Bild ein JPEG) – ein kleiner Schreiber in reinem Rust, ohne zusätzliche Bibliothek
//! (JPEG über das `image`-Paket, das schon da ist). Läuft in VLC, Windows (Filme & TV), ffmpeg; QuickTime spielt
//! MJPEG-AVI nicht immer ab. Wie in der App nur bei USB-Kameras.
//!
//! Ablauf: Bilder gehen über einen Kanal an einen eigenen Faden (JPEG rechnen und schreiben bremst die Oberfläche nicht)
//! in eine Zwischendatei im Temp-Ordner. Beim Stoppen schreibt der Faden Index und Kopf (Bildrate aus der echten Dauer)
//! und gibt die Datei zurück; dann fragt der Speichern-Dialog, wohin. Der Pfad aus dem Dialog bleibt unverändert.
use crate::camcore::Frame;
use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Instant;

/// AVI 1.0: 32-Bit-Stellen – bei knapp 2 GB ist Schluss (dann hält die Aufnahme von selbst an)
const MAX_BYTES: u64 = 1_900_000_000;
/// Länge der Kopfteile bis zum Anfang der Bilder (siehe write_header)
const HEADER: u64 = 12 + 8 + 192 + 12;

/// AVI-Datei mit MJPEG-Bildern schreiben
pub struct AviWriter<W: Write + Seek> {
    out: W,
    w: u32,
    h: u32,
    /// (Stelle ab „movi“, Größe) je Bild
    index: Vec<(u32, u32)>,
    pos: u64,
}

fn le32(v: u32) -> [u8; 4] {
    v.to_le_bytes()
}

impl<W: Write + Seek> AviWriter<W> {
    pub fn new(mut out: W, w: u32, h: u32) -> std::io::Result<Self> {
        out.write_all(&vec![0u8; HEADER as usize])?;
        Ok(AviWriter { out, w, h, index: vec![], pos: HEADER })
    }
    pub fn frames(&self) -> usize {
        self.index.len()
    }
    pub fn bytes(&self) -> u64 {
        self.pos
    }
    /// ein JPEG anhängen
    pub fn add(&mut self, jpeg: &[u8]) -> std::io::Result<()> {
        let n = jpeg.len() as u32;
        // Stelle relativ zum Wort „movi“ (4 Bytes vor dem ersten Bild)
        self.index.push(((self.pos - (HEADER - 4)) as u32, n));
        self.out.write_all(b"00dc")?;
        self.out.write_all(&le32(n))?;
        self.out.write_all(jpeg)?;
        self.pos += 8 + n as u64;
        if n % 2 == 1 {
            self.out.write_all(&[0])?;
            self.pos += 1;
        }
        Ok(())
    }
    /// Index und Kopf schreiben; secs = echte Dauer (für die Bildrate)
    pub fn finish(mut self, secs: f64) -> std::io::Result<W> {
        let movi_len = (self.pos - (HEADER - 4)) as u32;
        self.out.write_all(b"idx1")?;
        self.out.write_all(&le32(self.index.len() as u32 * 16))?;
        for (off, n) in &self.index {
            self.out.write_all(b"00dc")?;
            self.out.write_all(&le32(0x10))?;
            self.out.write_all(&le32(*off))?;
            self.out.write_all(&le32(*n))?;
        }
        let total = self.pos + 8 + self.index.len() as u64 * 16;
        let frames = self.index.len() as u32;
        let fps = if secs > 0.0 && frames > 1 { (frames as f64 / secs).clamp(0.5, 120.0) } else { 10.0 };
        let biggest = self.index.iter().map(|x| x.1).max().unwrap_or(0) + 8;
        self.out.seek(SeekFrom::Start(0))?;
        let mut h: Vec<u8> = Vec::with_capacity(HEADER as usize);
        h.extend(b"RIFF");
        h.extend(le32((total - 8) as u32));
        h.extend(b"AVI LIST");
        h.extend(le32(192)); // 'hdrl' (4) + avih (64) + LIST strl (124)
        h.extend(b"hdrlavih");
        h.extend(le32(56));
        for v in [(1e6 / fps).round() as u32, (biggest as f64 * fps) as u32, 0, 0x10, frames, 0, 1, biggest, self.w, self.h, 0, 0, 0, 0] {
            h.extend(le32(v));
        }
        h.extend(b"LIST");
        h.extend(le32(116));
        h.extend(b"strlstrh");
        h.extend(le32(56));
        h.extend(b"vidsMJPG");
        h.extend(le32(0)); // Flags
        h.extend([0u8; 4]); // Priorität, Sprache
        for v in [0, 1000, (fps * 1000.0).round() as u32, 0, frames, biggest, u32::MAX, 0] {
            h.extend(le32(v));
        }
        for v in [0u16, 0, self.w as u16, self.h as u16] {
            h.extend(v.to_le_bytes());
        }
        h.extend(b"strf");
        h.extend(le32(40));
        h.extend(le32(40));
        h.extend(le32(self.w));
        h.extend(le32(self.h));
        h.extend(1u16.to_le_bytes());
        h.extend(24u16.to_le_bytes());
        h.extend(b"MJPG");
        h.extend(le32(self.w * self.h * 3));
        h.extend([0u8; 16]);
        h.extend(b"LIST");
        h.extend(le32(movi_len));
        h.extend(b"movi");
        debug_assert_eq!(h.len() as u64, HEADER);
        self.out.write_all(&h)?;
        self.out.flush()?;
        Ok(self.out)
    }
}

/// Bild als JPEG: das der Kamera, wenn es eins ist, sonst aus den Bildpunkten (Qualität 85)
pub fn jpeg_of(f: &Frame) -> Option<Vec<u8>> {
    if f.jpeg.starts_with(&[0xFF, 0xD8]) {
        return Some(f.jpeg.clone());
    }
    let rgb: Vec<u8> = f.rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    let mut out = Vec::new();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85);
    enc.encode(&rgb, f.w as u32, f.h as u32, image::ExtendedColorType::Rgb8).ok()?;
    Some(out)
}

/// laufende Aufnahme
pub struct Recorder {
    tx: Option<Sender<Arc<Frame>>>,
    job: Option<JoinHandle<Result<(PathBuf, usize), String>>>,
    pub started: Instant,
    /// Zeitraffer: Takt der Bilder (lapse.rs); None = gewöhnliches Video
    pub beat: Option<crate::lapse::Beat>,
    /// Zeitraffer: nach einem Bild gefragt (Zähler des Feeds, Zeit)
    pub asked: Option<(u64, f64)>,
    /// so viele Bilder sind unterwegs in die Datei
    pub shots: usize,
    /// zuletzt geschicktes Bild (Zähler des Feeds)
    pub last_gen: u64,
}

fn temp_path() -> PathBuf {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    // zwei Aufnahmen in derselben Millisekunde bekommen trotzdem zwei Dateien
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    std::env::temp_dir().join(format!("cnc-craft-native-rec-{}-{ms}-{n}.avi", std::process::id()))
}

impl Recorder {
    /// Aufnahme anfangen; Fehler als Text (für cam.recFailed). `every` = Zeitraffer: Sekunden von Bild zu Bild
    pub fn start(gen: u64, every: Option<f64>) -> Result<Recorder, String> {
        let path = temp_path();
        let file = File::create(&path).map_err(|e| e.to_string())?;
        let (tx, rx): (Sender<Arc<Frame>>, Receiver<Arc<Frame>>) = channel();
        let started = Instant::now();
        let job = std::thread::spawn(move || {
            let mut avi: Option<AviWriter<BufWriter<File>>> = None;
            let mut file = Some(file);
            let fail = |p: &Path, e: String| {
                let _ = std::fs::remove_file(p);
                Err(e)
            };
            for f in rx {
                let Some(jpg) = jpeg_of(&f) else { continue };
                if avi.is_none() {
                    match AviWriter::new(BufWriter::new(file.take().expect("file")), f.w as u32, f.h as u32) {
                        Ok(a) => avi = Some(a),
                        Err(e) => return fail(&path, e.to_string()),
                    }
                }
                let a = avi.as_mut().expect("avi");
                // andere Bildgröße (Kamera umgestellt): Bild auslassen
                if (a.w, a.h) != (f.w as u32, f.h as u32) {
                    continue;
                }
                if let Err(e) = a.add(&jpg) {
                    return fail(&path, e.to_string());
                }
                if a.bytes() > MAX_BYTES {
                    break;
                }
            }
            let Some(a) = avi else { return fail(&path, "no frames".into()) };
            let n = a.frames();
            let secs = if every.is_some() { n as f64 / crate::lapse::FPS } else { started.elapsed().as_secs_f64() };
            match a.finish(secs) {
                Ok(_) => Ok((path, n)),
                Err(e) => fail(&path, e.to_string()),
            }
        });
        Ok(Recorder { tx: Some(tx), job: Some(job), started, beat: every.map(crate::lapse::Beat::new), asked: None, shots: 0, last_gen: gen })
    }
    /// neues Bild der Kamera; false = Aufnahme ist von selbst zu Ende (Datei voll / Fehler)
    pub fn push(&mut self, f: Arc<Frame>, gen: u64) -> bool {
        if gen == self.last_gen {
            return true;
        }
        self.last_gen = gen;
        self.shots += 1;
        self.tx.as_ref().is_some_and(|t| t.send(f).is_ok())
    }
    /// Sekunden seit dem Start
    pub fn secs(&self) -> u64 {
        self.started.elapsed().as_secs()
    }
    /// anhalten: fertige Zwischendatei und Zahl der Bilder
    pub fn stop(mut self) -> Result<(PathBuf, usize), String> {
        drop(self.tx.take());
        self.job.take().map(|j| j.join().unwrap_or_else(|_| Err("thread".into()))).unwrap_or_else(|| Err("thread".into()))
    }
}

/// Anzeige „⏺ m:ss“
pub fn clock(secs: u64) -> String {
    format!("⏺ {}:{:02}", secs / 60, secs % 60)
}

/// Dateiname wie die App (cnc-craft-video-<Zeit>), Endung avi
pub fn file_name(lapse: bool) -> String {
    let (date, created) = crate::libtab::today();
    let time: String = created.get(11..19).unwrap_or("").chars().filter(|c| *c != ':').collect();
    format!("cnc-craft-{}-{date}-{time}.avi", if lapse { "timelapse" } else { "video" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn frame(w: usize, h: usize, v: u8) -> Frame {
        Frame { w, h, rgba: vec![v; w * h * 4], jpeg: vec![] }
    }

    #[test]
    fn avi_layout_is_readable() {
        let mut a = AviWriter::new(Cursor::new(Vec::new()), 32, 24).unwrap();
        let j1 = jpeg_of(&frame(32, 24, 40)).unwrap();
        let j2 = jpeg_of(&frame(32, 24, 200)).unwrap();
        assert_eq!(&j1[..2], &[0xFF, 0xD8]);
        a.add(&j1).unwrap();
        a.add(&j2).unwrap();
        let b = a.finish(0.2).unwrap().into_inner();
        let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        assert_eq!(&b[0..4], b"RIFF");
        assert_eq!(u32_at(4) as usize, b.len() - 8);
        assert_eq!(&b[8..12], b"AVI ");
        assert_eq!(&b[12..16], b"LIST");
        assert_eq!(u32_at(16), 192);
        assert_eq!(&b[20..28], b"hdrlavih");
        // 10 Bilder je Sekunde → 100000 µs, 2 Bilder, 32 × 24
        assert_eq!(u32_at(32), 100_000);
        assert_eq!(u32_at(48), 2);
        assert_eq!((u32_at(64), u32_at(68)), (32, 24));
        assert_eq!(&b[88..92], b"LIST");
        assert_eq!(&b[96..104], b"strlstrh");
        assert_eq!(&b[108..116], b"vidsMJPG");
        assert_eq!(&b[212..216], b"LIST");
        assert_eq!(&b[220..224], b"movi");
        let movi_len = u32_at(216) as usize;
        let idx = 220 + movi_len;
        assert_eq!(&b[idx..idx + 4], b"idx1");
        assert_eq!(u32_at(idx + 4), 32);
        // erster Eintrag zeigt auf „00dc“ des ersten Bilds
        let off = u32_at(idx + 16) as usize;
        assert_eq!(&b[220 + off..220 + off + 4], b"00dc");
        assert_eq!(u32_at(220 + off + 4) as usize, j1.len());
        assert_eq!(&b[220 + off + 8..220 + off + 10], &[0xFF, 0xD8]);
        // Bildrate in strh: 10000/1000
        assert_eq!((u32_at(128), u32_at(132)), (1000, 10_000));
    }

    #[test]
    fn recorder_writes_a_file_in_its_thread() {
        let mut r = Recorder::start(0, None).unwrap();
        for g in 1..=3 {
            assert!(r.push(Arc::new(frame(16, 16, g as u8 * 50)), g));
        }
        // gleiches Bild zweimal: nur einmal
        assert!(r.push(Arc::new(frame(16, 16, 1)), 3));
        let (p, n) = r.stop().unwrap();
        assert_eq!(n, 3);
        let b = std::fs::read(&p).unwrap();
        assert_eq!(&b[0..4], b"RIFF");
        let _ = std::fs::remove_file(p);
        assert_eq!(clock(75), "⏺ 1:15");
        assert!(file_name(false).starts_with("cnc-craft-video-") && file_name(false).ends_with(".avi"));
        assert!(file_name(true).starts_with("cnc-craft-timelapse-"));
        // ohne Bilder: Fehler, keine Datei bleibt liegen
        assert!(Recorder::start(0, None).unwrap().stop().is_err());
    }

    /// time lapse: ten pictures make 0.4 s of video, no matter how long the job took
    #[test]
    fn a_time_lapse_plays_at_25_pictures_a_second() {
        let mut r = Recorder::start(0, Some(5.0)).unwrap();
        for g in 1..=10 {
            assert!(r.push(Arc::new(frame(16, 8, g as u8 * 20)), g));
        }
        assert_eq!(r.shots, 10);
        let (p, n) = r.stop().unwrap();
        let b = std::fs::read(&p).unwrap();
        let _ = std::fs::remove_file(&p);
        // Mikrosekunden je Bild im Kopf (avih, erstes Feld): 1/25 s
        let at = b.windows(4).position(|w| w == b"avih").unwrap() + 8;
        assert_eq!((n, u32::from_le_bytes(b[at..at + 4].try_into().unwrap())), (10, 40_000));
    }
}
