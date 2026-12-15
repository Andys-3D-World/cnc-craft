//! USB-KAMERA (WEBCAM) IM PROBESTÜCK:
//! - Kameras auflisten und eine öffnen: am Mac direkt über AVFoundation (objc2-av-foundation, gepflegt; nokhwa zieht am
//!   Mac das alte Paket `block` mit einer künftig verbotenen Stelle), unter Windows/Linux über nokhwa (Media Foundation, V4L2),
//! - Bilder in einem eigenen Faden holen; nur das neueste Bild wird behalten (wie ein <video> in der App),
//! - sauber anhalten, wenn das Fenster zugeht oder eine andere Kamera gewählt wird (der Faden hält die Kamera selbst an).
//! Am Mac fragt das System beim ersten Mal nach dem Kamera-Recht. Das Probestück ist ein nacktes Programm ohne eigenes
//! App-Paket: das Recht gehört dann dem Programm, das es gestartet hat (z. B. Terminal). Ohne Recht kommt eine Meldung
//! (nat.cam.denied) – kein Absturz. Nicht mit einer echten Kamera ausprobiert (keine hier).
//! Die Kamera fährt nichts an der Maschine.
use crate::camcore::Frame;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// eine gefundene Kamera: Kennung (am Mac uniqueID, sonst Index wie nokhwa) und Name zum Anzeigen
#[derive(Clone, Debug, PartialEq)]
pub struct CamInfo {
    pub id: String,
    pub name: String,
}

/// Fehler als Schlüssel: "denied", "notFound", "busy" oder "other:<Text>" (Texte cam.err.* der App, nat.cam.denied)
pub fn err_key(msg: &str) -> String {
    let m = msg.to_ascii_lowercase();
    if m.contains("permission") || m.contains("denied") || m.contains("not authorized") || m.contains("unauthori") || (m.contains("access") && m.contains("camera")) {
        "denied".into()
    } else if m.contains("in use") || m.contains("busy") || m.contains("already") || m.contains("locked") {
        "busy".into()
    } else if m.contains("no device") || m.contains("not found") || m.contains("no camera") || m.contains("out of range") || m.contains("no such") {
        "notFound".into()
    } else {
        // eine Zeile, nicht zu lang (kommt aus dem Treiber)
        let one: String = msg.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect();
        format!("other:{one}")
    }
}

fn panic_text(p: &(dyn std::any::Any + Send)) -> String {
    p.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.downcast_ref::<String>().cloned()).unwrap_or_else(|| "panic".into())
}

/// Art der Rohdaten einer Kamera (am Mac kommt nur BGRA vor, die anderen liefert nokhwa unter Windows/Linux)
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub enum Raw {
    Mjpeg,
    /// YUYV 4:2:2 (Y0 U Y1 V)
    Yuyv,
    /// NV12: Y-Ebene, dann U/V abwechselnd in halber Auflösung
    Nv12,
    Gray,
    Rgb,
    Bgr,
    /// BGRA mit `stride` Bytes je Zeile (Mac: kCVPixelFormatType_32BGRA)
    Bgra { stride: usize },
}

/// YUV (BT.601, begrenzter Bereich wie Webcams) → RGB
fn yuv(y: u8, u: u8, v: u8) -> [u8; 3] {
    let c = (y as f32 - 16.0) * 1.164;
    let (d, e) = (u as f32 - 128.0, v as f32 - 128.0);
    let k = |x: f32| x.round().clamp(0.0, 255.0) as u8;
    [k(c + 1.596 * e), k(c - 0.392 * d - 0.813 * e), k(c + 2.017 * d)]
}

/// Rohbild der Kamera → RGBA (Zeile 0 = oben); Fehler als Schlüssel ("other:…"), nie ein Absturz
pub fn to_rgba(fmt: Raw, w: usize, h: usize, data: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
    let n = w * h;
    let short = || Err(format!("other:short frame ({fmt:?})"));
    let rgba: Vec<u8> = match fmt {
        Raw::Mjpeg => {
            let img = image::load_from_memory_with_format(data, image::ImageFormat::Jpeg).map_err(|e| format!("other:{e}"))?.to_rgba8();
            let (iw, ih) = (img.width() as usize, img.height() as usize);
            return if iw == 0 || ih == 0 { Err("other:empty frame".into()) } else { Ok((iw, ih, img.into_raw())) };
        }
        Raw::Yuyv => {
            if w % 2 != 0 || data.len() < n * 2 {
                return short();
            }
            let mut out = Vec::with_capacity(n * 4);
            for q in data[..n * 2].chunks_exact(4) {
                for y in [q[0], q[2]] {
                    out.extend_from_slice(&yuv(y, q[1], q[3]));
                    out.push(255);
                }
            }
            out
        }
        Raw::Nv12 => {
            if w % 2 != 0 || h % 2 != 0 || data.len() < n + n / 2 {
                return short();
            }
            let mut out = Vec::with_capacity(n * 4);
            for row in 0..h {
                for col in 0..w {
                    let uv = n + (row / 2) * w + (col / 2) * 2;
                    out.extend_from_slice(&yuv(data[row * w + col], data[uv], data[uv + 1]));
                    out.push(255);
                }
            }
            out
        }
        Raw::Gray => {
            if data.len() < n {
                return short();
            }
            data[..n].iter().flat_map(|&g| [g, g, g, 255]).collect()
        }
        Raw::Rgb | Raw::Bgr => {
            if data.len() < n * 3 {
                return short();
            }
            let bgr = fmt == Raw::Bgr;
            data[..n * 3].chunks_exact(3).flat_map(|c| if bgr { [c[2], c[1], c[0], 255] } else { [c[0], c[1], c[2], 255] }).collect()
        }
        Raw::Bgra { stride } => {
            if stride < w * 4 || h > 0 && data.len() < stride * (h - 1) + w * 4 {
                return short();
            }
            let mut out = Vec::with_capacity(n * 4);
            for row in 0..h {
                for p in data[row * stride..row * stride + w * 4].chunks_exact(4) {
                    // Kamera-Bilder sind deckend: Alpha immer 255
                    out.extend_from_slice(&[p[2], p[1], p[0], 255]);
                }
            }
            out
        }
    };
    if w == 0 || h == 0 || rgba.len() != n * 4 {
        return Err("other:bad frame size".into());
    }
    Ok((w, h, rgba))
}

#[derive(Default)]
struct Slot {
    frame: Option<Frame>,
    err: Option<String>,
}

fn put(slot: &Mutex<Slot>, r: Result<(usize, usize, Vec<u8>), String>) {
    if let Ok(mut s) = slot.lock() {
        match r {
            Ok((w, h, rgba)) => {
                s.frame = Some(Frame { w, h, rgba, jpeg: Vec::new() });
                s.err = None;
            }
            Err(e) => s.err = Some(e),
        }
    }
}

// ------------------------------------------------------------------ Mac: AVFoundation

#[cfg(target_os = "macos")]
mod avf {
    use super::*;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{define_class, msg_send, AllocAnyThread, DefinedClass};
    use objc2_av_foundation::{
        AVAuthorizationStatus, AVCaptureConnection, AVCaptureDevice, AVCaptureDeviceInput, AVCaptureOutput, AVCaptureSession,
        AVCaptureSessionPreset1280x720, AVCaptureVideoDataOutput, AVCaptureVideoDataOutputSampleBufferDelegate, AVMediaTypeVideo,
    };
    use objc2_core_media::CMSampleBuffer;
    use objc2_core_video::{
        kCVPixelBufferPixelFormatTypeKey, kCVPixelFormatType_32BGRA, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow,
        CVPixelBufferGetHeight, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
    };
    use objc2_foundation::{NSDictionary, NSNumber, NSString};

    pub struct Ivars {
        slot: Arc<Mutex<Slot>>,
    }

    define_class!(
        // Empfänger der Bilder (läuft auf der eigenen Warteschlange der Kamera)
        #[unsafe(super(NSObject))]
        #[name = "CncCraftNativeCamDelegate"]
        #[ivars = Ivars]
        struct Delegate;

        unsafe impl NSObjectProtocol for Delegate {}

        unsafe impl AVCaptureVideoDataOutputSampleBufferDelegate for Delegate {
            #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
            fn did_output(&self, _o: &AVCaptureOutput, sb: &CMSampleBuffer, _c: &AVCaptureConnection) {
                // nie in Objective-C hinein abstürzen
                let slot = self.ivars().slot.clone();
                let _ = catch_unwind(AssertUnwindSafe(|| {
                    if let Some(r) = copy_frame(sb) {
                        put(&slot, r);
                    }
                }));
            }
        }
    );

    impl Delegate {
        fn new(slot: Arc<Mutex<Slot>>) -> Retained<Self> {
            let this = Self::alloc().set_ivars(Ivars { slot });
            unsafe { msg_send![super(this), init] }
        }
    }

    /// Bildpunkte aus dem Puffer der Kamera kopieren (BGRA, wie in den videoSettings verlangt)
    fn copy_frame(sb: &CMSampleBuffer) -> Option<Result<(usize, usize, Vec<u8>), String>> {
        let pb = unsafe { sb.image_buffer() }?;
        if unsafe { CVPixelBufferLockBaseAddress(&pb, CVPixelBufferLockFlags::ReadOnly) } != 0 {
            return None;
        }
        let (w, h, stride) = (CVPixelBufferGetWidth(&pb), CVPixelBufferGetHeight(&pb), CVPixelBufferGetBytesPerRow(&pb));
        let base = CVPixelBufferGetBaseAddress(&pb) as *const u8;
        let r = if base.is_null() || w == 0 || h == 0 {
            None
        } else {
            // Puffer ist bis zum Entsperren gültig und stride × h Bytes groß
            let data = unsafe { std::slice::from_raw_parts(base, stride * h) };
            Some(to_rgba(Raw::Bgra { stride }, w, h, data))
        };
        unsafe { CVPixelBufferUnlockBaseAddress(&pb, CVPixelBufferLockFlags::ReadOnly) };
        r
    }

    fn video() -> Result<&'static objc2_av_foundation::AVMediaType, String> {
        unsafe { AVMediaTypeVideo }.ok_or_else(|| "other:AVMediaTypeVideo".to_string())
    }

    pub fn list() -> Result<Vec<CamInfo>, String> {
        let mt = video()?;
        // devicesWithMediaType gibt es auf jedem macOS (die neuen Gerätearten erst ab macOS 14)
        #[allow(deprecated)]
        let devs = unsafe { AVCaptureDevice::devicesWithMediaType(mt) };
        Ok(devs.iter().map(|d| unsafe { CamInfo { id: d.uniqueID().to_string(), name: d.localizedName().to_string() } }).collect())
    }

    /// Kamera-Recht: erteilt → Ok; noch nicht gefragt → fragen und höchstens `wait` auf die Antwort warten
    pub fn permission(stop: &AtomicBool, wait: Duration) -> Result<(), String> {
        let mt = video()?;
        let st = unsafe { AVCaptureDevice::authorizationStatusForMediaType(mt) };
        if st == AVAuthorizationStatus::Authorized {
            return Ok(());
        }
        if st != AVAuthorizationStatus::NotDetermined || stop.load(Ordering::Relaxed) {
            return Err("denied".into());
        }
        let answer: Arc<Mutex<Option<bool>>> = Arc::default();
        let a = answer.clone();
        let block = block2::RcBlock::new(move |ok: Bool| {
            if let Ok(mut g) = a.lock() {
                *g = Some(ok.as_bool());
            }
        });
        unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(mt, &block) };
        let t0 = Instant::now();
        loop {
            if let Some(ok) = answer.lock().ok().and_then(|g| *g) {
                return if ok { Ok(()) } else { Err("denied".into()) };
            }
            if stop.load(Ordering::Relaxed) || t0.elapsed() > wait {
                return Err("denied".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    pub fn run(id: &str, stop: &AtomicBool, slot: &Arc<Mutex<Slot>>) -> Result<(), String> {
        permission(stop, Duration::from_secs(120))?;
        let dev = unsafe { AVCaptureDevice::deviceWithUniqueID(&NSString::from_str(id)) }.ok_or_else(|| "notFound".to_string())?;
        let input = unsafe { AVCaptureDeviceInput::deviceInputWithDevice_error(&dev) }.map_err(|e| err_key(&e.localizedDescription().to_string()))?;
        let session = unsafe { AVCaptureSession::new() };
        unsafe {
            let preset = AVCaptureSessionPreset1280x720;
            if session.canSetSessionPreset(preset) {
                session.setSessionPreset(preset);
            }
            if !session.canAddInput(&input) {
                return Err("busy".into());
            }
            session.addInput(&input);
        }
        let out = unsafe { AVCaptureVideoDataOutput::new() };
        // BGRA verlangen: dann ist das Umrechnen nur ein Tausch der Farben
        let key: &NSString = unsafe { &*(kCVPixelBufferPixelFormatTypeKey as *const _ as *const NSString) };
        let fmt = NSNumber::new_u32(kCVPixelFormatType_32BGRA);
        let obj: &AnyObject = &fmt;
        let settings = NSDictionary::from_slices(&[key], &[obj]);
        let queue = dispatch2::DispatchQueue::new("cnc-craft.native.camera", None);
        let del = Delegate::new(slot.clone());
        unsafe {
            out.setVideoSettings(Some(&settings));
            out.setAlwaysDiscardsLateVideoFrames(true);
            out.setSampleBufferDelegate_queue(Some(ProtocolObject::from_ref(&*del)), Some(&queue));
            if !session.canAddOutput(&out) {
                out.setSampleBufferDelegate_queue(None, None);
                return Err("other:output".into());
            }
            session.addOutput(&out);
            session.startRunning();
        }
        while !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(40));
        }
        unsafe {
            session.stopRunning();
            out.setSampleBufferDelegate_queue(None, None);
        }
        Ok(())
    }
}

// ------------------------------------------------------------------ Windows/Linux: nokhwa

#[cfg(not(target_os = "macos"))]
mod nok {
    use super::*;
    use nokhwa::utils::{FrameFormat, Resolution};

    pub fn list() -> Result<Vec<CamInfo>, String> {
        let v = nokhwa::query(nokhwa::utils::ApiBackend::Auto).map_err(|e| err_key(&e.to_string()))?;
        Ok(v.iter().map(|c| CamInfo { id: c.index().to_string(), name: c.human_name() }).collect())
    }

    fn index_of(id: &str) -> nokhwa::utils::CameraIndex {
        match id.trim().parse::<u32>() {
            Ok(n) => nokhwa::utils::CameraIndex::Index(n),
            Err(_) => nokhwa::utils::CameraIndex::String(id.to_string()),
        }
    }

    /// gewünschtes Format: 1280 × 720 bei 30 Bildern, sonst das nächstbeste
    fn open(id: &str) -> Result<nokhwa::Camera, nokhwa::NokhwaError> {
        use nokhwa::pixel_format::RgbAFormat;
        use nokhwa::utils::{CameraFormat, RequestedFormat, RequestedFormatType as R};
        let want = CameraFormat::new(Resolution::new(1280, 720), FrameFormat::MJPEG, 30);
        nokhwa::Camera::new(index_of(id), RequestedFormat::new::<RgbAFormat>(R::Closest(want)))
            .or_else(|_| nokhwa::Camera::new(index_of(id), RequestedFormat::new::<RgbAFormat>(R::AbsoluteHighestFrameRate)))
    }

    pub fn run(id: &str, stop: &AtomicBool, slot: &Arc<Mutex<Slot>>) -> Result<(), String> {
        let mut cam = open(id).map_err(|e| err_key(&e.to_string()))?;
        cam.open_stream().map_err(|e| err_key(&e.to_string()))?;
        let mut fails = 0;
        while !stop.load(Ordering::Relaxed) {
            match cam.frame() {
                Ok(b) => {
                    fails = 0;
                    let r = b.resolution();
                    let raw = match b.source_frame_format() {
                        FrameFormat::MJPEG => Raw::Mjpeg,
                        FrameFormat::YUYV => Raw::Yuyv,
                        FrameFormat::NV12 => Raw::Nv12,
                        FrameFormat::GRAY => Raw::Gray,
                        FrameFormat::RAWRGB => Raw::Rgb,
                        FrameFormat::RAWBGR => Raw::Bgr,
                    };
                    put(slot, to_rgba(raw, r.width() as usize, r.height() as usize, b.buffer()));
                }
                Err(e) => {
                    fails += 1;
                    if fails >= 30 {
                        let _ = cam.stop_stream();
                        return Err(err_key(&e.to_string()));
                    }
                    std::thread::sleep(Duration::from_millis(30));
                }
            }
        }
        let _ = cam.stop_stream();
        Ok(())
    }
}

#[cfg(target_os = "macos")]
use avf as backend;
#[cfg(not(target_os = "macos"))]
use nok as backend;

/// alle Kameras; Fehler als Schlüssel (err_key)
pub fn list() -> Result<Vec<CamInfo>, String> {
    catch_unwind(backend::list).unwrap_or_else(|p| Err(err_key(&panic_text(p.as_ref()))))
}

/// eine geöffnete USB-Kamera, Bilder im eigenen Faden
pub struct Grabber {
    stop: Arc<AtomicBool>,
    slot: Arc<Mutex<Slot>>,
    h: Option<JoinHandle<()>>,
}

impl Grabber {
    /// Kamera `id` (aus list) öffnen und Bilder holen
    pub fn start(id: &str) -> Grabber {
        let stop = Arc::new(AtomicBool::new(false));
        let slot: Arc<Mutex<Slot>> = Arc::default();
        let (st, sl, id) = (stop.clone(), slot.clone(), id.to_string());
        let h = std::thread::Builder::new().name("nat-usbcam".into()).spawn(move || {
            let r = catch_unwind(AssertUnwindSafe(|| backend::run(&id, &st, &sl))).unwrap_or_else(|p| Err(err_key(&panic_text(p.as_ref()))));
            if let Err(e) = r {
                if let Ok(mut s) = sl.lock() {
                    s.err = Some(e);
                }
            }
        });
        match h {
            Ok(h) => Grabber { stop, slot, h: Some(h) },
            Err(e) => {
                if let Ok(mut s) = slot.lock() {
                    s.err = Some(err_key(&e.to_string()));
                }
                Grabber { stop, slot, h: None }
            }
        }
    }
    /// neuestes Bild (seit dem letzten Abholen) und letzter Fehler
    pub fn take(&self) -> (Option<Frame>, Option<String>) {
        match self.slot.lock() {
            Ok(mut s) => (s.frame.take(), s.err.clone()),
            Err(_) => (None, Some("other:lock".into())),
        }
    }
    /// läuft der Faden noch?
    pub fn running(&self) -> bool {
        self.h.as_ref().is_some_and(|h| !h.is_finished())
    }
    /// anhalten; höchstens `wait` auf das Ende des Fadens warten (danach läuft er allein zu Ende)
    pub fn stop(&mut self, wait: Duration) {
        self.stop.store(true, Ordering::Relaxed);
        let t0 = Instant::now();
        while self.running() && t0.elapsed() < wait {
            std::thread::sleep(Duration::from_millis(10));
        }
        if let Some(h) = self.h.take() {
            if h.is_finished() {
                let _ = h.join();
            }
        }
    }
}

impl Drop for Grabber {
    fn drop(&mut self) {
        self.stop(Duration::from_millis(800));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_become_the_app_messages() {
        assert_eq!(err_key("Could not open device 0: Permission denied"), "denied");
        assert_eq!(err_key("AVCaptureDevice: not authorized"), "denied");
        assert_eq!(err_key("Device or resource busy"), "busy");
        assert_eq!(err_key("Could not open device 3: index out of range"), "notFound");
        assert_eq!(err_key("strange\n  thing"), "other:strange thing");
    }

    #[test]
    fn raw_frames_to_rgba() {
        assert_eq!(to_rgba(Raw::Gray, 2, 1, &[10, 200]).unwrap(), (2, 1, vec![10, 10, 10, 255, 200, 200, 200, 255]));
        assert_eq!(to_rgba(Raw::Rgb, 1, 1, &[1, 2, 3]).unwrap().2, vec![1, 2, 3, 255]);
        assert_eq!(to_rgba(Raw::Bgr, 1, 1, &[1, 2, 3]).unwrap().2, vec![3, 2, 1, 255]);
        // BGRA mit Füll-Bytes am Zeilenende (Mac-Puffer): nur die Bildpunkte, Alpha 255
        let data = [1, 2, 3, 0, 9, 9, 9, 9, 4, 5, 6, 7, 9, 9, 9, 9];
        assert_eq!(to_rgba(Raw::Bgra { stride: 8 }, 1, 2, &data).unwrap().2, vec![3, 2, 1, 255, 6, 5, 4, 255]);
        // zu kurz: Fehler statt Absturz
        assert!(to_rgba(Raw::Rgb, 4, 4, &[0; 5]).is_err());
        assert!(to_rgba(Raw::Yuyv, 4, 4, &[0; 5]).is_err());
        assert!(to_rgba(Raw::Nv12, 4, 4, &[0; 5]).is_err());
        assert!(to_rgba(Raw::Bgra { stride: 2 }, 1, 1, &[0; 8]).is_err());
        assert!(to_rgba(Raw::Bgra { stride: 4 }, 2, 2, &[0; 8]).is_err());
        // YUYV/NV12: Grau bleibt grau, Weiß (Y 235) wird weiß, Schwarz (Y 16) schwarz
        let (w, h, px) = to_rgba(Raw::Yuyv, 2, 1, &[235, 128, 16, 128]).unwrap();
        assert_eq!((w, h), (2, 1));
        assert_eq!(px, vec![255, 255, 255, 255, 0, 0, 0, 255]);
        let (_, _, px) = to_rgba(Raw::Nv12, 2, 2, &[126, 126, 126, 126, 128, 128]).unwrap();
        assert!(px.chunks(4).all(|p| p == [128, 128, 128, 255]), "{px:?}");
        // reines Rot in YUV (Y 81, U 90, V 240) → fast reines Rot
        let p = yuv(81, 90, 240);
        assert!(p[0] > 245 && p[1] < 10 && p[2] < 10, "{p:?}");
        // MJPEG über das image-Paket
        let img = image::RgbImage::from_pixel(8, 6, image::Rgb([200, 30, 30]));
        let mut j = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img).write_to(&mut j, image::ImageFormat::Jpeg).unwrap();
        let (w, h, px) = to_rgba(Raw::Mjpeg, 0, 0, &j.into_inner()).unwrap();
        assert_eq!((w, h), (8, 6));
        assert!(px[0] > 150 && px[1] < 80);
        assert!(to_rgba(Raw::Mjpeg, 8, 6, b"not a jpeg").is_err());
    }

    #[test]
    fn newest_frame_only_and_errors_stay() {
        let slot = Mutex::new(Slot::default());
        put(&slot, Ok((1, 1, vec![1, 2, 3, 255])));
        put(&slot, Ok((1, 1, vec![4, 5, 6, 255])));
        let g = Grabber { stop: Arc::new(AtomicBool::new(false)), slot: Arc::new(slot), h: None };
        let (f, e) = g.take();
        assert_eq!((f.map(|f| f.rgba), e), (Some(vec![4, 5, 6, 255]), None));
        assert!(g.take().0.is_none());
        put(&g.slot, Err("busy".into()));
        assert_eq!(g.take().1.as_deref(), Some("busy"));
        assert!(!g.running());
    }
}
