/**
 * Beim Anzeigen: Emojis in allen Texten durch eigene Symbole ersetzen (Zuordnung: emojiMap.ts).
 * Beobachtet die ganze Seite – auch neue Fenster und Texte, die sich später ändern (z. B. Pause/Weiter). Der Text bleibt echter Text,
 * nur das Emoji-Zeichen wird zu einer Grafik aus unseren eigenen Symbolen; fremder Text (Dateinamen …) wird nie als HTML gelesen.
 * Auswahllisten können keine Grafik zeigen: Dort fällt das Emoji weg.
 * Eingabefelder, Konsole und Editoren bleiben unberührt. Das Ersetzen und Beobachten macht src-ui/emojih.rs.
 */
import { icon } from "./icons";
import { ICON_COLORS, splitEmoji, stripEmoji } from "./emojiMap";
import { loadRustUi, rustUiNow } from "../rustUi";

/** was src-ui/emojih.rs braucht: die eigenen Symbole (SVG) und das Zerlegen der Texte */
const H = { icon: (n: string, px: number) => icon(n as any, px), colors: ICON_COLORS, splitEmoji, stripEmoji };

/** Einmal beim Start aufrufen */
export function initEmojiIcons() {
  const ui = rustUiNow();
  if (ui) ui.emoji_init(H);
  else void loadRustUi().then(u => u?.emoji_init(H));
}
