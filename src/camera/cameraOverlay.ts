/**
 * KAMERABILD UNTER DER ZEICHNUNG (wird von render.ts gezeichnet)
 *
 * camera.ts legt hier das fertig entzerrte Bild ab (Bett von oben, links unten = Nullpunkt).
 * render.ts zeichnet es direkt nach der Bettfläche – also unter Raster, Formen und Fräsbahnen.
 * Eigenes kleines Modul, damit render.ts nichts von Kamera, WebGL und Fenstern wissen muss.
 */
export const cameraUnderlay: { image: CanvasImageSource | null; on: boolean; opacity: number } = {
  image: null,
  on: false,
  opacity: 0.85
};
