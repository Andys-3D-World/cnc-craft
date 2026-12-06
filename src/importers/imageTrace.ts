/**
 * BILD NACHZEICHNEN (wie "Trace Image" in LightBurn)
 *
 * Ein Foto, Logo oder Scan (PNG, JPG, BMP, GIF, WEBP) wird in Schwarz/Weiß
 * umgewandelt und die Umrisse werden als Konturen eingefügt.
 * Im Dialog: Schwelle, Umkehren, Weichzeichnen, Glätten, kleine Flecken ignorieren, Breite in mm.
 * „Mittellinie“: statt der Umrisse eine einzige Linie in der Mitte jedes Strichs (Handschrift, Skizzen – imagetrace.rs).
 */
import { ImportResult, emptyResult } from "./common";
import { t } from "../i18n/i18n";
import { imageFailText, imageMime } from "../raster/imageShape";
import { otsu } from "./traceCalc";
import { makeTracer } from "./traceRust";
import { loadRustUi } from "../rustUi";

const MAX_SIDE = 2000;


/** Fenster öffnen – ein Rust-Teil (src-ui/tracew.rs); hier nur das Bild, der Tracer und die Werkzeuge des Fensters */
export async function openImageTraceDialog(fileName: string, bytes: Uint8Array): Promise<ImportResult | null> {
  const img = await loadImage(fileName, bytes);
  const { gray, W, H } = toGray(img);
  const auto = otsu(gray);
  const ui = await loadRustUi();
  const tracer = makeTracer(gray, W, H);
  return new Promise(resolve => ui!.trace_open({ t, img, W, H, auto, fileName, tracer, emptyResult, resolve }));
}

export async function loadImage(name: string, bytes: Uint8Array): Promise<CanvasImageSource & { width: number; height: number }> {
  const ext = name.split(".").pop()?.toLowerCase() || "png";
  const blob = new Blob([bytes as BlobPart], { type: imageMime(ext) });
  const url = URL.createObjectURL(blob);
  try {
    // onload statt decode(): decode() bleibt in manchen WebViews hängen, wenn das Bild nicht im Dokument ist
    const img = new Image();
    await new Promise<void>((res, rej) => { img.onload = () => res(); img.onerror = () => rej(new Error(ext === "avif" ? imageFailText(ext) : t("imp.error"))); img.src = url; });
    return img;
  } finally {
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }
}

export function toGray(img: CanvasImageSource & { width: number; height: number }) {
  const scale = Math.min(1, MAX_SIDE / Math.max(img.width, img.height));
  const W = Math.max(1, Math.round(img.width * scale)), H = Math.max(1, Math.round(img.height * scale));
  const c = document.createElement("canvas");
  c.width = W; c.height = H;
  const ctx = c.getContext("2d", { willReadFrequently: true })!;
  ctx.fillStyle = "#fff"; // Transparenz = weiß
  ctx.fillRect(0, 0, W, H);
  ctx.drawImage(img, 0, 0, W, H);
  const d = ctx.getImageData(0, 0, W, H).data;
  const gray = new Float32Array(W * H);
  for (let i = 0; i < W * H; i++) gray[i] = 0.299 * d[i * 4] + 0.587 * d[i * 4 + 1] + 0.114 * d[i * 4 + 2];
  return { gray, W, H };
}
