/**
 * QR-CODE erzeugen (eigener kleiner Encoder nach ISO/IEC 18004, keine fremde Bibliothek)
 *
 * Byte-Modus (UTF-8), Fehlerkorrektur L/M/Q/H, Versionen 1–40 (kleinste passende wird gewählt),
 * alle 8 Masken werden probiert, die mit den wenigsten Strafpunkten gewinnt.
 * Die Umrisse fassen die dunklen Module zu geschlossenen Flächen zusammen (Löcher inklusive) – so lasert/fräst die
 * Maschine zusammenhängende Flächen statt hunderter Einzelquadrate. Gerechnet nur in Rust (src-tauri/src/qrencode.rs).
 */

export type QrEcc = "L" | "M" | "Q" | "H";

export interface QrCode { version: number; size: number; modules: boolean[][] }
