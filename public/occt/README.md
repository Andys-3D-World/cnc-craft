# OpenCascade für STEP-Import

`occt-import-js.wasm` stammt unverändert aus
[occt-import-js](https://github.com/kovacsv/occt-import-js) (Version 0.0.24) und enthält
[Open CASCADE Technology](https://www.opencascade.com). Beide stehen unter der
GNU LGPL 2.1 (siehe `license.occt-import-js.txt` und `license.occt.txt`).

Die Datei wird zur Laufzeit geladen (nicht in das Programm einkompiliert) und kann durch eine andere
Version derselben Bibliothek ersetzt werden. Was sonst das JavaScript daneben macht, steht in `native/src/stepocct.rs`.
