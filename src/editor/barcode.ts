/**
 * BARCODES (own small encoder, no foreign library): Code 128 (text, digits paired) and EAN-13.
 * Result: bar positions in modules from the left. Quiet zones are not part of it. Made only in Rust (src-tauri/src/barcode.rs).
 */
export interface Bars { width: number; bars: { x: number; w: number }[]; text: string }
