# Open CASCADE for the STEP import

`occt-import-js.wasm` is the unmodified file from [occt-import-js](https://github.com/kovacsv/occt-import-js)
(version 0.0.24) and contains [Open CASCADE Technology](https://www.opencascade.com) 7.6.1. Both are under the GNU LGPL 2.1:
`license.occt-import-js.txt`, `license.occt.txt` and the additional exception in `license.occt-exception.txt`.
Links to the source code are in `THIRD_PARTY_NOTICES.md`.

The program loads this file while it runs (it is not compiled in), so it can be replaced with another version of the same
library. What the JavaScript next to it normally does is in `native/src/stepocct.rs`.
