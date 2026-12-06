/**
 * Text für HTML vorbereiten (für T/tip/ph in i18n.ts und die Gerüste ohne Fenster, z. B. ui/rightPanelHtml.ts).
 * Eigene Datei ohne Sprachdateien, damit die Tests sie laden können. Rust macht dasselbe in src-wasm/rightpanel.rs.
 */
export function escapeHtml(s: string): string {
  return s.replace(/[&<>]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" }[c]!));
}
export function escapeAttr(s: string): string {
  return s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]!));
}
