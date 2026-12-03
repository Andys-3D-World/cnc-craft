# Changelog

## Next version (unreleased)

**New**
- **Mandala window in Rust (test switch, now called "Rust").** With the switch in the toolbar on, the mandala generator opens a window built in Rust (fields, preview and calculation; Leptos). It looks and works like the previous one and gives the same mandala; the shapes are still put into the drawing by the window. First of the generator windows; the previous window stays as fallback. The vent / hole pattern window followed (same window, same results in a 19-step comparison), then ruler / protractor / clock face (17 steps the same) the slot-together shelf (13 steps the same) the living hinge (15 steps the same, including the suggestion button) and finger joints / dovetails (13 of 14 steps the same; when no joint can be made, e.g. a 10 mm cutter with T-bones, the Rust window shows no picture and locks "place" instead of keeping the last picture) and the folding box (laser and mill, 15 steps the same), then the 3D slot-together ornament with its theme picker (shape and decoration lists follow the theme as before; 25 steps the same, the hole diameter field also switches to inches), and the puzzle (19 steps the same without a selection, with a selected shape and with a selected image under the lines; "Load image …" and "Create" give the same lines, image and mask – the image file is still read by the window), then the gear generator (spur gear, rack, belt pulley and sprocket; 24 steps the same in mill and laser mode, including the DIN key sizes in the locked fields and the cutter warning, and "Place on bed" gives the same parts), then the box dividers (23 steps the same with laser and mill, in mm and inches, including "size of the last box" and the base plate), then the box generator (41 steps the same across all 26 box kinds, including the fields shown per kind and the "too low" / cutter hints; the 3D view gives the same picture – it is still drawn by the window – and "Create panels" gives the same parts), then the birdhouse (nest box and ornament; 28 steps the same, each kind keeps its own values when switching, the 3D view gives the same picture and "Create birdhouse" gives the same parts and remembered values), then the laser test card (25 steps the same, also with a connected board that reports no Z travel – the focus ladder stays locked exactly as before; "Create test card" gives the same 1705 shapes with the same power, speed and focus offsets), then label, key chain and photo frame (22 steps the same across the three parts, including the engraved text and the font picker – the text is still traced by the window – and "OK" gives the same parts and remembered values), then the family decoration (20 steps the same: all three layouts, motifs, bar, size, hole, bold, inner, more than 12 names, too small, no names, bigger than the bed – each name is still traced by the window, once – and "Place on bed" gives the same 24 shapes and remembered values), then the decoration ornament (33 steps the same: themes with their shape, scene, topper and decoration lists, one to three layers, the dice, own shape from the selection, all inner and hanger kinds, limits – the name is still traced by the window – and "Place on bed" gives the same 18 shapes and remembered values), then the shadow box (23 steps the same: themes with their outline and scene lists, height, layer count and frame limits, the dice, sky, text in front or engraved at the back, bow, cable hole, stand – the text is still traced by the window – and "Create" gives the same 21 shapes, messages and remembered values), then the letter toppers (23 steps the same: one topper per character or all on one, the A–Z / a–z / 0–9 buttons, every frame shape, edge and mount, limits – each character is still traced by the window, once – and "Place on bed" gives the same 15 shapes and remembered values), then the word tiles ornament (18 steps the same: words, family name and year, both fonts, shape, size, frame, foot, hole, letter points German / English / none, separate or engraved tiles, the dice, words that do not fit – the letters, numbers and foot lines are fitted in Rust, only the font tracing stays in the window – and "Place on bed" gives the same 33 shapes and remembered values), then the candy holder (28 steps the same: folding strip and layers, themes with their shape, topper and decoration lists, star points, round or square filling, bar, hanger, text and second line, inner kinds, the size suggestion and all warnings, plus 3 placings with 58 / 36 / 62 shapes, messages and remembered values the same – the text is still traced by the window), then the shape box (48 steps the same: every shape group, star points, letter or digit with font and bold, own shape from the selection and a saved own shape, width / depth / keep ratio, flex strip or wall pieces with cutter, lid, fingers, rim, kerf, every error and the bed warning, 2D and 3D view – the letter is still traced and the 3D view still drawn by the window – and "Create" gives the same 365 / 34 / 28 shapes, messages and remembered values), then the birth letter (28 steps the same: name, letter and both fonts, height, thickness, margin, date, time / length / weight, feet, info size, motifs, loading and removing pictures, every warning – the letter is thickened, laid out and drawn in Rust; the fonts, the date in your language and the pictures stay with the window – and "Place on bed" gives the same 14 shapes, or 26 with a picture, and remembered values), and last the name generator (32 steps the same: name, font, bold, height, finished width, spacing, thickening, score lines, all connections, inner parts and hangers, adding symbols from the grid, size and rotation of the selected symbol, dragging symbols in the preview, deselecting and deleting them, an own SVG symbol – the lettering is now built in Rust; the font tracing, the symbol paths, reading the SVG file and the mouse position stay with the window – and "Place on bed" gives the same 11 shapes and remembered values). With this every generator window has a Rust version behind the switch. Numbers in the Rust windows are now rounded exactly like in the previous windows (e.g. 129.625 → 129.63). The Rust windows now get the same size, layout and preset bar as the others (they appeared a moment later and were left smaller – found by Andreas).
- **Switch "Rust": the other windows follow.** After the generators, the remaining windows get a Rust version behind the same switch, the previous window stays as fallback. First the G-code reference from the simulation (19 steps the same with two start texts: search by code – "g01" also finds G1 – or by text, every group, no hit; closing with Escape, a click beside it or the button; same size and place), then "Close vectors" (4 cases with whole project, selection, nothing to close, wrong gap values and the joining itself: same texts, same new shapes, selection, log and remembered gap – the joining stays in Rust's path operations as before), then the workshop sync settings (3 cases, 17 steps the same: without and with a folder, a folder name with < > &, device name, automatic on/off, "Sync now" with a failing sync, status updates while open; choosing the folder needs the app and was not tried), then the material database with "My milling profiles" (19 steps the same, including field contents, focus and selection: change, reset, add, rename – also with < > " in the name –, delete materials; add profiles, change feed, empty speed and diameter, choose no tool and a tool, rename, delete; closing three ways. Data and rules stay in the material and profile store; every change redraws the rows as before, so a rejected value jumps back), then the cost calculator (2 × 22 steps the same, with and without a material guessed from the laser layers: quantity, markup, currency – also empty –, volume discount on/off, sheet area, price list: choose, change a price, save with an empty name, save new and with the same name in other case, delete; copying the text; closing. Reading the fields, calculating, remembering, number format, price list and CSV stay where they were; the browser preview can't make milling G-code, so the window was compared with a fixed run time and area, and saving the CSV needs the app), then "Report a bug" (13 and 12 steps the same, with and without console lines: empty title and text are marked and the mark goes away when typing, area, severity, system/machine/console on and off with the preview, copying, a report too long for the address and a short one; the browser opens through the same code as before), then the STL export for 3D printing (10 and 9 steps the same, whole drawing and selection: changing the kind proposes its default size, sizes empty or negative fall back, skipped groups lock their size, all skipped disables saving; size and triangle count of the body the same; the 3D preview draws into the new window; saving needs the app), then the material presets for laser and plasma with "My presets" (14 and 11 steps the same: adding presets, laser kind and watts – also empty – with the fiber note, plasma amps, presets already added stay marked; saving, applying and deleting own presets, the list follows changes of the library), then the 3D view (2 × 12 steps the same, with shapes and with an empty drawing: view, material, thickness – also invalid –, sheet and lift, spin; the fields show and hide as before; the 3D picture draws into the new window; the milling result needs G-code and so only the app), then the lathe tool library tab with its preset window (28 steps the same: choosing tools, new turning, grooving and drilling tools, changing shape and cutting values – also out of range or not a number, which blocks saving –, direction, name with < > in it, saving, duplicating, deleting, adding presets and closing the window two ways; the picture and the speed line are still made by the tab; jumping to a wrong field on saving could not be tried in the preview), then the plasma cut library tab (24 steps the same, also with stored data: choosing cuts, changing values with the live preview, layer colour, saving with an empty name or zero speed, a name with < > in it, default star, new cut and cancel, Enter in a field, duplicating, moving up and down, Z settings – also not a number –, deleting, Enter in the notes, a change from elsewhere while open, the preset window; the editor is drawn anew each time like before; focus could not be tried in the preview), then the laser layer library tab (36 steps the same: choosing layers, power field and slider, line/fill/both with the rows they show, line interval with dpi – also 0 –, angle, fill kind, colour, air, passes, saving with an empty name or zero speed, a name with < > in it, default star, new layer and cancel, Enter in a field, duplicating, moving, the laser settings – M4 on/off shows the corner power, corner values also invalid or too big, S max 0 is refused, kerf, scan offsets with a wrong entry –, deleting, Enter in the notes, a change from elsewhere while open, the preset window), then the "3D body" window (19 steps the same: adding steps from the selection, on/off, join/cut, from and height – also 0, not a number or with a comma –, chamfer and round edges with their size – also negative –, making milling shapes, deleting a step, closing with Escape; the step list, sizes, volume and the shapes made are the same; the 3D preview draws into the new window; saving the STL needs the app), then the milling tool library tab and the tool window from the CAM panel (46 steps in the tab and 2 × 7 in the window the same: choosing tools, every tool type with its default values and the rows it shows, diameter, real diameter and wear following each other, thread mill with single-point and flute buttons, calculating speeds from material and machine, missing name, angle, pitch or tip marked and focused, saving, filter chips, search, opening and closing groups, default star, new tool with Enter, duplicating, moving, the machine settings – also an invalid dial –, router model, material, deleting, calculating all tools, a change from elsewhere while open; in the window new and existing tools, a wrong tip size, Enter and Escape), then the circuit board window (30 steps the same with four files at once – one with < > & in its name –: side, position – also not a number or off the bed –, isolation depth, passes, overlap, isolation on/off, tool, file roles, hole tools – skip and new drill –, outline tool, tabs, drilling and outline on/off, a file added while open, inserting with the new drill tool; opening again with the remembered values, closing with Escape and the button; reading the files, the isolation paths, the preview and inserting stay where they were), then the font window (29 steps the same, also field contents, focus and selection: sample text with < > &, search, kind, favourites shown and starred, size, columns, filled, Polish letters, "Does the cutter fit?" with wrong and changed values – tiles that don't fit go away –, choosing a font with Enter or a click, the remembered values, closing three ways; collecting, filtering, loading and measuring the fonts stay where they were; own font files and system fonts need the app and were not tried), then the relief window for an image and for the selected shapes (32 steps the same: width and height with and without keeping the ratio, values not a number or out of range jump back, depth, base, invert, smoothing, contrast, gamma, border, fade and its direction, detail, the vector height, profile, width, smoothing and margin, remembered values, a flat image with its warning, "Continue" opening the 3D milling window, closing three ways; the 3D preview draws into the new window, building the relief stays where it was), then the "Info & updates" window (19 steps the same with made-up release lists: a newer beta with notes containing < > & and an update file, a plain newer version, up to date, no releases, a failing search, "Update now" – the installing itself needs the app –, release page, skip with the button above, betas and automatic search on/off, the licence texts and a missing one, GitHub and Ko-fi links, "Report a bug", closing three ways; searching, downloading and installing stay where they were; the download button needs a real system and was not tried), then the USB search window for controllers (24 steps the same with a made-up search: ports tried and skipped, controllers found with < > & in their names, "Connect" ignored while searching and used afterwards, a second search clearing the list, cancelling, failing searches, no controller found, closing with Escape during a search; opening the ports and connecting stay where they were, a real search needs the app and a board), then the long board window (33 steps the same, also field contents, focus and the picture: shift, start, overlap, pin size, pin positions – also outside the bed –, axis X and Y, pin tool – also one that doesn't fit –, values out of range or not a number jumping back, a field keeping what you type while the window updates, loading the spoilboard and section programs as a job, saving, a single section, keep-out zones, remembered values, closing; splitting the program, the picture, loading and saving stay where they were, nothing is started), then the three decoration windows – surface pattern, raised shapes with a ridge, profile moulding – in one Rust frame (52 steps the same, also field contents, focus and the pictures: every pattern kind with the rows it shows, a new random seed, spacing, angle, inset – also not a number –, tool, depth, soft ends, inserting the pattern as shapes; V-bit, maximum depth, ground on/off with its rows, ground tool, margin, corner radius, applying the ridge to the shapes; profile kind, side, width, height out of range, tool with its new default steps, step down, roughing and finishing step, allowance, saving and loading the moulding as a job; a pattern for the laser; remembered values, closing three ways; calculating, the pictures, inserting, loading and saving stay where they were, nothing is started), then the photo V-carve window in the same frame (30 steps the same, also the picture: tool, width and height keeping the photo's ratio, position – also off the bed –, line spacing too small and too many lines for the size, depth, step down, line direction, contrast, gamma – also not a number –, invert, a field keeping what you type, saving and loading as a job, remembered values, closing; preparing the image, the grooves, the picture, loading and saving stay where they were, nothing is started), then the lathe window (58 steps the same, compared with the window before this change too, also field contents, focus and the picture: stock, stick-out and other fields – also not a number or out of range, marked red and jumping back –, power, tailstock on/off with its rows, centre line, material with its cutting speed, spindle mode, direction, X mode, tool post, X sign, allowances, the position slider and play/pause, 2D/3D and the cut view, adding a groove and turning, grooving and drilling tools, operations on/off, their tool and values, deleting a groove, tool number, name with < > in it, cutting direction, tool values, deleting a tool, "Load as job" (only loads, never starts) and saving, remembered values, closing; the plan, the preview, the 3D view, the G-code and loading stay where they were), then the window for facing stock on both sides and for facing the spoilboard (2 × 28 steps the same, also compared with the window before this change: position – also negative or not a number –, size, size 0 locking "Load as job", depth with the step down following it, the warning when the stock gets thinner than the model, tool, own step down, step over, direction, the spoilboard texts and the bed limit, "Load as job" (only loads, never starts), remembered values, closing; the path, the G-code and loading stay where they were), then the keep-out zone window (21 steps the same, also compared with the window before this change, with focus: nothing or only a line selected, height and margin with the safe height, a margin not a number or negative refused, applying, opening on a zone – also with the other shape first –, removing the zones, the remembered values for a new zone, closing with Escape, a click beside it and Cancel; checking, setting and remembering stay where they were).
- **Test switch "GPU" (now "Rust"): the 2D view drawn by Rust on the graphics card.** In the toolbar next to the tool view. Rust draws the background, bed, grid, the shapes (colours of the milling mode, laser layer or lathe), the cutter width (also plasma kerf, filled pockets) and the laser layer fills on the graphics card – only what is on screen, with fewer points when zoomed out. The ruler numbers now come from Rust too (same font, also in inch steps); tabs, keep-out zones, plate, plasma leads and crosshair are drawn as before on top. In the browser preview on a fast Mac (400,000 line pieces) a frame takes about 5.5 ms instead of 6.8 ms – the gain should be larger on slower computers, which has not been measured yet. Off by default; images, material view and camera image always use the previous drawing.
- **AVIF images can be imported.** As engraving images, for tracing and in the birth letter and puzzle generators. The system's web view reads them (macOS from version 13, Windows, Linux depending on WebKitGTK); if it cannot, or the file is damaged, a clear message says to save the image as PNG or JPG (all 7 languages).

**Improved**
- **Puzzle with an image: engraving window right after placing.** When an image is loaded in the puzzle window, the image engraving window (type, sliders, preview) now opens after "Create", as when importing an image (asked for by Andreas). When editing a puzzle and keeping its image, the window does not open again and the engraving stays. Both windows (previous and "Rust"); checked in the browser preview, not yet in the app.

**Fixed**
- **Rust windows: a window opened from another one closed again at once.** Closing a Rust window happens a moment later; if the same click opened the next Rust window ("Report a bug" from "Info & updates"), that one was closed instead. Now only the window that asked to close goes.
- **Rust windows: changing texts with a symbol stayed old.** The program shows emojis such as ⚠ as its own symbols and did that by swapping the text for new pieces. A window built in Rust keeps writing into the original text, so a hint that changed afterwards was no longer shown (found in the circuit board window). The symbols now go in front of the text, which stays in place.
- **Box and birdhouse generators: corners of the front and back panels.** The front and back panels own the corner pieces, but the finger next to each corner pointed inwards, so every corner piece touched its panel only at one point and would break off after cutting (found by Andreas on the nest box). The first finger at each corner of the front and back panels now points outwards, and the bottom, lid and side panels start with a gap there instead. Affects all box kinds with finger joints (also shelf, cabinet drawers and slide book), the nest box and the birdhouse ornament. Tests now check that no panel corner hangs on a single point and that all walls fill the box once – without gaps or overlaps. Checked in the browser preview; not yet cut.
- **Tool, laser and plasma libraries: Enter also overwrote entries chosen earlier.** Every time another tool, laser layer or plasma cut was chosen in the library tab, its editor added one more Enter handler to the same container. Pressing Enter in a field then saved the values shown not only into the chosen entry but into every entry chosen before it too – e.g. the 3 mm end mill got the name and the diameter of the 6 mm cutter, or a laser layer the power of another. Enter now saves only the entry shown. Checked in the browser preview for all three libraries. **If you used Enter in these libraries, please check your tools, laser layers and plasma cuts.**
- **Switch "Rust": the Rust part did not load in Chromium web views.** The Rust part of the interface had grown past 8 MB, and Chromium (the browser preview, most likely also WebView2 on Windows) refuses to compile a module that big in one go on the main thread – so with the switch on, the windows and the 2D view quietly stayed with the previous drawing there. It is now compiled asynchronously, which has no such limit. The macOS app (WebKit) was not affected. Checked in the browser preview; not tried on Windows yet.
- **Switch "Rust": typing a decimal comma in number fields.** The Rust windows wrote every keystroke back into the field, so in the app "1," emptied it and the cursor jumped to the front before the "5" could be typed (found by Andreas). The fields are now only written when the value really changed from outside.
- **Switch "Rust": grid in inches.** With inches chosen as unit, the Rust 2D view still drew the grid in millimetre steps; it now uses the same round inch steps as the previous drawing.
- **Box dividers window stood still with "Dividers, frame and base".** The base plate has no slots, and the window took that empty field for a broken answer: the preview and the info kept showing the previous choice and the console said Rust was missing. It now shows the parts with the base.
- **Switch "Rust": window texts in inches.** With inches chosen as unit, the sizes in the info lines of the Rust windows (e.g. "pitch diameter 40 mm" in the gear window) stayed in millimetres; they are now converted like in the previous windows (gear window compared in 24 steps in inches: the same).
- **Switch "Rust": sharp ruler numbers.** On Retina screens the Rust 2D view drew the ruler numbers smaller and blurry (found by Andreas): the drawing area now has the screen's full pixel count, numbers and lines keep their size. Checked in the browser preview (same size and place as the previous drawing); not yet in the app.
- **Rust generator windows lost the old values when editing.** Opening a generated shape again (e.g. a puzzle with an image) with the switch "Rust" on started the window with the default values and without the image, so the image's engraving settings were gone (found by Andreas). The Rust windows now open with the values of the run being edited, keep the image with its engraving settings and show "– edit" in the title, like the previous windows. Checked in the browser preview; not yet in the app.
- **Switch "Rust": circles in the cutter width.** The cutter width showed rows of small circle arcs along every contour. Each short piece of the band has round ends, and their soft edges blocked the next piece from colouring the pixel; the band now has hard edges and looks like before (found by Andreas).
- **Vent generator stopped updating without a plate.** With "plate" unchecked the preview froze and the console said Rust was missing: the outline is deliberately empty then, and the window took that for a broken answer.
- **Simulation: engraving and cuts of big laser jobs are shown again.** Since the material removal runs only in Rust (1.12.2026), jobs over 300 000 moves – e.g. engraved images with millions of lines – stayed blank wood in the simulation. Rust now takes jobs up to 6 million moves (a 2.6 million line image job: about 1.6 s). Not tried at a machine.
- **Simulation: the material keeps up with the playback.** In the app Rust now keeps carving between two pictures of the window while it is behind (also when the playback moves on), in longer steps when it has to catch up, with at most four answers waiting – until now it waited for the next picture after every short step, so on big jobs the burn lagged behind the G-code line. Same result as before. Not measured in the app yet.
- **Simulation: the G-code list follows very long programs to the end.** With more than about 1.86 million lines the list stopped at line 1 864 135 while the simulation went on – the list would have been higher than the Mac web view allows (2²⁵ pixels). Very long lists are now limited in height and the scroll position is mapped to the lines (checked with 2.6 million lines).

**Improved**
- **No more freezing while importing, simulating and switching on "GPU".** Importing a drawing with many texts (DXF) let the window stand still: 1.3 s for 386 texts. The texts are now turned into outlines in small portions, so the window keeps drawing and answering (longest pause measured 0.08 s); the same text in the same font and height is traced only once. The result is exactly the same as before. The simulation asked the graphics card for errors after every frame, which makes the window wait until the card is completely done – up to 0.3 s per frame with large stock; it now asks only every 120 frames (drawing time per frame measured 6 ms → 0.4 ms). With "GPU" switched on, a large drawing is handed to Rust in small portions in the background instead of all at once (pause 0.35 s → 0.05 s). Measured in the browser preview; nothing changes in the G-code. After building a job, the window also waits less: the simulation stops (M0/M1), the jump marks for resuming and the program for the live material removal now go to Rust as plain text instead of a JSON list of every line (with 537,000 lines about 0.36 s → 0.25 s of window time, the job loading itself 83 ms → 38 ms) – same answers, checked by tests. The safety check of a freshly built program now always runs in the app's Rust and receives the G-code as plain text: programs over 8 million characters were checked in the window itself, which held it for 0.43 s with 520,000 lines (measured in `tauri dev`).
- **Lathe simulation only in the Rust core.** The former TypeScript copy of the lathe material simulation (`LatheReplay`, `partMeshes` in `latheSim.ts`; grid, cutting edge, `dilate`, `sweep` and `simplify` in `turn.ts`) was only used by tests and is removed; the tests now check the Rust code (`lathe.rs`, `lathesim.rs`) directly and against the pinned results of the former copy. Nothing changes in the window or the G-code. The point-in-polygon helper that only the tests still used moved from `polyOffset.ts` into the tests.
- **SVG files read only by the Rust core.** Path data and transforms of an imported SVG now come only from Rust (also in the browser preview); the window copy (`svgPath.ts`) and the background comparison are gone. A path with broken numbers is skipped with a message (all 7 languages) instead of drawing points that are not numbers. The pinned cases give the same result as before. Not tried with many real-world SVG files yet.
- **Laser test card built only by the Rust core.** The preview in the test card window and the card that is inserted now both come from Rust (`testcard.rs`, also in the browser preview); until now the preview and the browser used the window's own copy. If Rust does not answer, a message says so and nothing is inserted (all 7 languages). The window's copy of the card (about 300 lines) is gone; the tests ask Rust and give the same cards as pinned before. Not tried at a laser.
- **Linked copies kept in step only by the Rust core.** After every change, after undo/redo, when a generator runs again and when a project opens, the copies now always follow their original in Rust – also in big drawings with images, which until now went to the window's own copy. Long texts such as image data go to Rust only as short placeholders made from their content and come back afterwards, so this stays fast (a few milliseconds) and the image data is never touched. Copies of images whose fingerprint was made the old way are brought up to date once. If Rust does not answer, the copies stay as they are and a message says so (all 7 languages). Checked with all pinned cases, also with image data added. The window's copy (`syncLinks`, `refreshLinks`, `relinkRun`, `cleanLinks` and their helpers, about 280 lines) is gone; the tests ask Rust.
- **Re-importing a drawing carried out only by the Rust core.** The plan (changed, new, gone shapes, copies) is now always carried out in Rust (`reimportapply.rs`), also in the browser preview, in drawings with images (image data as placeholders, as for linked copies) and in very large drawings – until then these went to the window's own copy. If Rust does not answer, nothing in the drawing is changed and the window says so (all 7 languages). All 305 pinned cases give the same result; the window's copy (`applyPlan`) is gone, the tests ask Rust too.
- **STL files read and welded only by the Rust core.** Reading an STL file (binary or text) and joining the corners of the triangles – also for 3MF, OBJ and STEP models – now happen in Rust (`stlslice.rs`, also in the browser preview); the cut at a height was already Rust. The window's copy is gone. The pinned models give the same corners, sizes and cuts as before; 172 800 triangles take about 40 ms in the browser.
- **Simulation, material removal in the browser preview from the Rust core too.** In the app the live carve was already computed by Rust; the browser preview now opens the same Rust session inside the WebAssembly (`simcarve.rs`; it gets the browser's clock so that each picture only computes about 10 ms). The background comparison after a run is gone. The window's own carving is now only a stand-in when Rust cannot be loaded. Checked: router, laser and plasma give the very same height grid as the window, also in short steps (router and laser also after jumping back; the plasma heat depends on the steps, as before in the app).
- **Simulation, material removal only in Rust.** The window's own carving (about 300 lines) is gone: every simulation now attaches the Rust session itself (app: own thread, browser: WebAssembly). If Rust cannot be loaded or stops, the material stays uncut and the console says why – the simulation never hangs at "material is being calculated". All pinned cases (every tool shape, laser, plasma, rotary) give the same height grid as before.
- **Laser material test grid inserted only from the Rust core.** The grid with its labels now always comes from Rust (`testcard.rs`, also in the browser preview); the window's copy is gone. If Rust does not answer, a message says so (all 7 languages). The pinned grids give the same result. Unused helpers (old carving kernels, two fallback helpers) were removed too.
- **Material plate: used area and free spot only from the Rust core.** Marking the area a job used and finding a free spot for the selection now always happen in Rust (`stockgrid.rs`, also in the browser preview and for very long programs); the window's copy is gone. If Rust does not answer, the plate stays as it is. The pinned cases give the same result.
- **Small rules without a window copy.** Counting plasma pierces, the M0/M1 stops of the simulation, *Select same size*, reading the workshop sync data and its order, and reading a typed inch value now come only from Rust – also for very long programs, which until now always went to the window. Without a usable answer nothing is counted or selected and the console says so.
- **Typed inch values read only by the Rust core.** In inch mode every number field now reads what was typed ("1 1/2", "0.25in", "6mm") only through Rust (`units.rs`, also in the browser preview) – also when a field is left and when switching back to mm; without an answer the entry counts as empty and the old value stays. The window's copies of the small rules (reading lengths, counting pierces, M0/M1 stops, same size, workshop sync data; about 90 lines) are gone; the tests ask Rust and give the pinned answers.
- **Machine limits before the start checked only by the Rust core.** The check of the job against $130–$132 (and the line on the setup sheet) now always comes from Rust (`softlimits.rs`, also in the browser preview and for jobs over 200 000 lines, which until now went to the window). **If Rust does not answer, the job does not start** and a message says why (all 7 languages) – nothing moves unchecked. The pinned cases give the same extents and over-travel. Not tried at a machine.
- **Tool magazine moves planned only by the Rust core.** Fetching, putting back and visiting a slot now always use Rust's plan (`magazine.rs`, also in the browser preview); the window's planner is gone. The plan is made **before** anything changes: without a valid plan the tool change stops with a message (all 7 languages) and nothing moves. The moves are still driven step by step in the window with every check and Stop between the steps. The check before a job with a magazine (which tools the program needs and where they are) comes only from Rust too; without an answer the job does not start. The pinned plans are the same. Not tried at a machine.
- **Tool magazine rules only from the Rust core.** Whether the magazine is set up correctly (the line in the magazine window) and whether the automatic tool change may run (firmware, homing, inches, sensor) now come only from Rust (`magazine.rs`, also in the browser preview); the window's copy is gone. **If Rust does not answer, the magazine counts as blocked** and the window says why (all 7 languages) – no automatic tool change without a check. The pinned cases give the same result. Not tried at a machine.
- **Fixed clamping places worked out only by the Rust core.** The corner and vise jaws on the drawing and in 3D, the drawing's zero point, *Take from zero point* and the reason why zeroing is blocked now come only from Rust (`places.rs`, also in the browser preview); the G10 text and the list were Rust already. The window's copy is gone. **If Rust does not answer, zeroing stays blocked** and the window says why (all 7 languages); nothing is drawn instead of a guess. The pinned cases give the same result. Not tried at a machine.
- **Onion skin rules only from the Rust core.** Whether a shape can get an onion skin, which cut gets it (only the deepest outside/inside cut), its cleaned settings and the passes with a skin now come only from Rust (`onionskin.rs`, also in the browser preview) – for the job, for two-sided milling and for the fields in the right panel. The passes use the same calculation as the G-code. About 4 400 cases recorded from the window's former code give exactly the same answers in Rust, so the G-code stays the same; Rust only gets the few fields the rules need (no point lists). Without an answer the job is not built, and in the panel the checkbox stays locked. Reading the skin notes back from finished G-code is still done in the window. Not tried at a machine.
- **Onion skin notes in a finished program read only by the Rust core.** The simulation (material thickness) and the setup sheet now read the onion skin notes of a program only through Rust (`onionskin.rs`, also in the browser preview); only the comment lines are sent, so long programs stay fast. 192 programs recorded from the window's former code (all 7 languages, upper case, broken numbers, odd custom language packs) give exactly the same answers. Without an answer nothing is shown as a skin. Not tried at a machine.
- **Last window copies that only the tests still used are gone.** Point in area, distance to a path, inside corners, hinge sizes, birdhouse sizes, the divider's own compartment sizes and the coating from a tool name are worked out by the program only in Rust (they were already); the window copies (about 90 lines) are removed. The tests ask Rust, or keep the formulas as their own independent check (`tests/geomCheck.ts`); all pinned cases are unchanged.
- **Stencil bridges: loose middle pieces found only by the Rust core.** Which middle pieces would fall out and whether the outermost contour is most likely the part now come only from Rust (`stencilbridge.rs`, also in the browser preview); the bridges themselves were Rust already. The window's copy is gone. Without an answer "outermost contour = part" stays preselected and no dots are shown on middle pieces. Not tried at a machine.
- **Decoration dialog previews drawn from the Rust core.** The section of a moulding (what the cutter leaves standing and the wanted profile) and the cut through a raised letter with a ridge now come only from Rust (`deco.rs`, also in the browser preview); the passes and the G-code were Rust already. Compared with the window's former code at 60 723 points: exactly the same. The window's copies (section, passes, leftover surface, line offset, ridge height, nesting; about 120 lines) are gone; the tests ask Rust. Without an answer only the preview curve is missing.
- **Origin records of imported shapes written and checked only by the Rust core.** The record each imported shape keeps (where it lay in the file, for *Re-import drawing*) is now written and, when a project opens, checked only in Rust (`reimport.rs`, also in the browser preview); the re-import plan was Rust already. 400 random shapes give exactly the same records as the window's former code, which is gone. Without an answer a shape gets no record, and re-import finds it by its place, as for older projects.
- **Plasma: "spot or cut" decided only by the Rust core.** Whether a small hole is only spotted (and where its centre is), cut or left out now comes only from Rust (`plasmaspot.rs`, also in the browser preview). 1 470 cases recorded from the window's former code give exactly the same answers, so the G-code stays the same. Without an answer the plasma job is not built and nothing fires (the cut planning needed Rust already). An unused fill calculation (`hatch`) was removed from the window too. Not tried at a machine.
- **Unused window calculations removed.** Curve flattening and a turn matrix of the importers, a cut-start helper and a point-in-image test were no longer called anywhere (Rust does this work); they are gone.
- **Two-sided milling worked out only by the Rust core.** Checking and suggesting the dowel pins, how a pin hole is cut, the depths of both sides together and *Cut through* now always come from Rust (`twosided.rs`, also in the browser preview) – until now the panel and *Cut through* still used the window's copy, which is gone (about 120 lines). The pinned cases give the same result. Not tried at a machine.
- **Rotary axis: shape of the stock worked out only by the Rust core.** Faces, way round, corner, reference and smallest radius, cone radius, cross-section and the distance to the surface (simulation) now come only from Rust (`rotarystock.rs`, also in the browser preview); the window's copy is gone. The smallest radius that goes into the G-code is exactly the same in all recorded cases; display values with sine/cosine may differ in the last digit in the browser preview. Not tried at a machine.
- **Checks after a generator done only by the Rust core.** Removing points that lie almost on top of each other, the thinnest web between two cuts, parts reaching over the bed and the web limit per machine kind now come only from Rust (`genresult.rs`, also in the browser preview); the window's copy is gone. 862 cases recorded from the former code give exactly the same answers.
- **Text tool: outlines of the letters worked out only by the Rust core.** Finding the edges in the drawn letters, simplifying them, leaving out specks, mm, holes (inside of O, A, 8 …), turning direction and moving to 0/0 now come only from Rust (`imagetrace.rs`, also in the browser preview); the window's copy (`traceUtil.ts` and the rest, about 140 lines) is gone. 26 recorded images give exactly the same outlines.
- **Birth letter: symbols, motifs and the divider drawn only by the Rust core.** The clock, ruler, scale and feet symbols, the hearts, stars, leaves, flowers and butterflies and the line–heart–line divider, and fitting them into their boxes, now come only from Rust (`birthletter.rs`, also in the browser preview); the layout was Rust already. The window's copy (about 110 lines) is gone. Same lines as before (in the browser preview a single coordinate may differ in the 17th digit).
- **Lathe window: the 2D side view takes the material from the Rust core.** What is left of the stock after each move (the side view while you scroll through the passes) is now worked out by Rust (`lathe.rs`, also in the browser preview), going on from the last state as before; the 3D view was Rust already. Exactly the same material at 21 positions of three plans. Not tried at a lathe.
- **Circuit boards turned into shapes only by the Rust core.** Which file is top copper, bottom copper, outline or drill file, the board outline from loose lines, the board size, holes beside the board, the tool for each hole, slots and all inserted shapes (isolation, holes, outline with tabs, the back side mirrored) now come only from Rust (`pcbjob.rs`, also in the browser preview); reading Gerber and drill files was Rust already. 3 272 cases recorded from the window's former code, with real Gerber and drill files, give exactly the same answers. If Rust does not answer, nothing is inserted and a message says why (all 7 languages). Not tried at a machine.
- **Mirror and rotate by 90° only by the Rust core.** The selection is now always mirrored and turned in Rust (`shapes.rs`, also in the browser preview, with images and in big selections – image data goes as placeholders); the window's fallback is gone. Without an answer the selection stays as it is and the console says so (all 7 languages).
- **Laser: direction and start point set by hand applied only by the Rust core.** Which way round a closed contour is lasered and where it starts (and open lines set to run backwards) is now worked out in Rust (`cutplan.rs`, also in the browser preview), for the cut lines and the fill. Before the switch the G-code of 70 laser jobs (fill, line, both; lines, cross, rings; with and without lead-in; directions and start points set by hand) was recorded – afterwards all 58 494 lines are exactly the same. The window's copy is gone (only the arrow in the view still turns the contour itself, for drawing); the tests ask Rust. Not tried at a laser.

## 0.5.0 Beta

**New**
- **Plotters (new machine type ✂️):** cutting plotters for vinyl and foil with a drag knife, and pen plotters. Everything is calculated in Rust (`plotter.rs`): inner shapes (holes in letters) before the outline around them, short pen-up moves, open lines whose ends touch joined into one, **drag-knife offset** (the holder leads the blade tip and swivels round sharp corners on a small loop; offset and swivel angle are settings), **overcut** on closed shapes, mirror for heat transfer vinyl, swap X/Y, move to the zero point, several pens (pen per shape, pen change with a pause). Output as **HPGL file (.plt)** for cutting plotters or as **G-code** for a pen or knife on a GRBL machine (pen up/down with the Z axis or own servo commands; the G-code goes through simulation and “To machine” as usual). A preview draws the computed knife path on the drawing. New profiles *Own cutting plotter (HPGL)* and *Own pen plotter (GRBL)* in the machine wizard. Only in the app (no browser preview). **Send to plotter** over USB/serial: choose port, baud rate (must match the plotter's display) and flow control (XON/XOFF, RTS/CTS or none). Many cutters (e.g. VEVOR) are no serial port but a **USB printer**: they show up in the port list as “USB printer” and get the file straight over USB, without baud rate or flow control (no driver needed on macOS; Linux needs a udev rule, Windows the WinUSB driver via Zadig, as for the K40). Sending starts only after a question. The file goes out in small pieces that always end after a whole command; Stop (in the plotter section and the Stop button of the job bar) ends the sending after the current piece and then sends only “knife up”. What the plotter already holds in its memory it still cuts – that needs the pause key on the plotter; this is not an emergency stop. The port is refused while a machine connection uses it, and the 📡 port search, flashing and closing the program leave it alone or stop the sending first. **Cut selection only** sends just the selected shapes (with “Move to zero point” they start right at the zero point), so a new part can be cut without cutting the old ones again. The .plt file can also be saved for the plotter's own program. **Ready-made cutter profiles** in the machine wizard (tab Plotter): VEVOR 14"/28"/34"/53", USCutter MH 14"/721/871/1351 and Graphtec CE7000-40/60/130 – cutting width as stated by the maker (smaller than the foil width in the name); choosing one also sets the plotter section to cutting plotter + HPGL. **Foil as on the screen** (on by default for cutting plotters with HPGL): roll cutters run X along the foil with the zero point at the front right, so the drawing is turned to lie on the foil as it looks on the screen from the front of the plotter; “Move to zero point” then only moves it to the front edge of the foil, so the plotter no longer feeds foil out before cutting. Only one VEVOR has been tried so far. With a cutting plotter (HPGL) the program shows only what it needs: the Machine tab, Simulation, the G-code, stock, fixtures and zero point sections, the G-code input and the To machine / Start / Pause buttons are hidden (Stop stays). **Not tried on a real plotter yet** – please try a small test piece first
- **Circle tool (C):** the first click is the centre, then drag or click the radius or type the diameter – the result is a real circle (milled with arcs), as with `C` in the command line
- **Join, explode, stretch, scale by reference, ortho:** *Join* (`J`) turns open lines whose ends meet into one polyline (closed when start and end meet); *Explode* (`X`) splits polylines into single segments and ungroups groups – both under *Edit → Paths*. *Stretch* (`S`): drag a window, then base and target point; every point inside moves, so shapes get longer or shorter. *Scale* (`SC`) takes a factor or `R` for a reference length that should get a new size. *Ortho* (F8, `ORTHO` or the 90° box in the toolbar) keeps lines and moves horizontal or vertical from the last point; an object snap still wins. Stretch and scale are also buttons under *Transform*
- **Type exact sizes while drawing:** while drawing a line, rectangle, ellipse, slot, polygon, star or ring, just type a number and small fields appear at the mouse: length and angle for lines, width and height for rectangles, ellipses and slots, diameter and angle for polygons, stars and rings. Tab moves to the next field, Enter places the point or shape, Esc closes the fields. Empty fields keep following the mouse (for example only the angle typed, the length from the mouse). Sums work (`100/3`, `2*(40+5)`), and a unit after the number wins (`2cm`, `10mm`, `1/2"`). Rectangles and the other shapes can now also be drawn with two clicks instead of dragging
- **More snap points:** the mouse now also snaps to intersections (lines, circles and arcs, calculated exactly), to quadrant points of circles and arcs, and while drawing a line or measuring from a point also perpendicular onto a line or circle and tangent to a circle or arc. Each snap point shows its name next to the mouse (*Endpoint*, *Intersection*, *Tangent* …)
- **Command line:** press Enter on the drawing (or the new button next to the search) and type commands as in many CAD programs: `L` line, `REC` rectangle, `C` circle, `M` move, `CO` copy, `RO` rotate, `E` erase, `O` offset, `F` fillet and more (`?` lists them all). Points are typed as `100,50` (absolute), `@30,0` (relative), `@100<45` (length and angle) or just `80` (that far towards the mouse), or clicked with snap. A circle takes a radius or `D40` for the diameter; copy keeps placing copies until Enter. Enter on an empty line repeats the last command, Esc cancels and then closes
- **Round or chamfer a single corner, extend lines:** two new tools next to *Trim*. *Corner* rounds (or chamfers) only the corner you click, with the radius from the toolbar; a yellow preview shows the result first, and a radius that does not fit is reported instead of being made smaller. *Extend* lets the end of an open line run straight on to the next shape (lines, circles and arcs), shown as yellow dashes before the click. In the command line: `F` round a corner, `CHA` chamfer, `EX` extend; typing a number while *Corner* is active sets the radius
- **Offset for open lines:** *Offset* now also takes open lines and arcs, not only closed shapes. Choose *Click the side* (a yellow preview follows the mouse, the click makes the line) or *Both sides*. Inner corners are cut back, outer corners stay sharp, very sharp ones get a small arc. Where the line is too tight for the distance (narrow bays, small curves), the parts that would come too close are left out, so no loops are made
- **Constraints like in a parametric sketch:** the new tool *Constraint* (next to the dimension tools) makes lines horizontal, vertical, parallel, perpendicular, equal in length or an exact length, and joins points of two shapes. Pick the kind in the toolbar and click the line(s) or points; the drawing is adjusted right away, moving as little as possible (the line clicked first tends to stay). A constraint that contradicts the existing ones is refused. Small symbols next to the lines show each constraint (blue = met, red = broken, e.g. after rotating); click one and press Del to remove it, double-click a length to change it (everything else follows) or any other symbol to restore it. Constraints are saved with the project, take part in undo and are carried over to copies. Works on lines, rectangles, polygons, circles and arcs (an arc counts like a circle for radius, tangent and concentric, its ends count as points), and on free curves at their nodes (join, fix, on line/circle). Not on ellipses: they are stored as many short lines. A label next to each group of constrained shapes tells how many freedoms are left (for example *4 still free*: position and size) or shows *✓ fully constrained*. In the command line: `HOR`, `VER`, `PAR`, `PERP`, `EQ`, `LEN`, `COIN`, `ANG`, `ON`, `FIX`, `TAN`, `CONC`
  - **More kinds:** *Angle* between two lines (value typed in), *On line/circle* (a point lies on a line, also on its extension, or on a circle), *Fix* (a point stays where it is), *Tangent* (line and circle or two circles touch, from outside or inside as they lie now) and *Concentric*. *Equal length* also works on two circles (same size), *Length* on a circle sets its diameter. Circle centres count as points, so a line end can be joined to a centre
  - **Constraints stay when you edit:** dragging a point with *Edit points* recalculates everything connected while the dragged point stays at the mouse (if a constraint such as *Fix* does not allow it, the point does not move). Moving shapes with the selection makes connected shapes follow. Circles move rather than change size. Rotating and resizing do not recalculate; the symbols turn red instead
- **3D body from the drawing (first stage):** select closed shapes and choose *Extrude* (new button next to *3D*, or `EXT` in the command line). The window *3D body* builds the part step by step like a CAD timeline: each step adds the area of its shapes from a height by a height, or cuts it out (pockets, holes, steps); shapes inside shapes become holes, a negative height goes down, and the order counts. The first step suggests the material thickness, later ones a 5 mm cut from the top. Steps can be switched off, changed and deleted; a live 3D preview shows the body with its size and volume, and *Save STL* writes it for 3D printing or other programs. The body stays linked to the drawing: change a shape (or a dimension through constraints) and the body follows. Calculated along Z the way a router works – sloped faces and rounded 3D edges are not possible yet. Steps are saved with the project and carried over to copies (`BODY` opens the window)
  - **Milling shapes from the body:** *Make milling shapes* in the window turns the body into normal shapes for the router: the outline and through-holes at full height, pockets at their depth from the top. Raised parts (steps that add material above the base plate, also stepped several times) work too: for every height a pocket is milled around them and the raised part stays as its island – an island only counts for its own pocket, so nothing is left standing between the steps. The top of the body is the top of the material (Z 0). The sketch is then drawn as grey dashes and is not milled any more; after changes simply make them again, the old ones are replaced. Places where the body hangs over empty space can't be reached from above; they are reported and milled as solid.
  - **Chamfers and rounds on edges:** every step can get a *top edge* – a 45° chamfer or a round of a set size (add: the top outer edge, cut: the rim of the opening, at the height of the surface around it). Body and STL show them in fine steps. Chamfers on the top side are milled with a V-bit (the first V-bit or chamfer mill in the library is assigned automatically; without one you are told). Rounds and chamfers lower down are only in the body and the STL for now and are reported. A body height that differs from the material thickness is reported too. Checked with the G-code check (all generators unchanged); try it in scrap first
  - **The body in the design 3D view:** with *3D* on, the body is drawn inside the (now see-through) material, its top on the top of the material – exactly where *Make milling shapes* would mill it. Until milling shapes have been made the body is shown instead of the milled result of the sketch; afterwards the milled result shows again
- **Counterbore:** a further operation for round holes that mills the flat recess for a screw head. Choose the screw (M3 to M12, socket head) or enter diameter and depth. Works on circles; other shapes and recesses that are not larger than the hole are left out with a warning.
- **Measure in the simulation:** click two points and read distance, height and angle. With *Material* on the milled part, so depths and pockets can be checked (accuracy: one grid cell, shown), otherwise on the paths with snap to their ends. Not with a rotary axis.
- **Recent projects:** a start page with the last 12 projects and a small picture, also under *File*. It can be switched off. The list is kept by the program itself: only project files that were chosen in a dialog get in, and opening one from the list gives access to that one file only.
- **Calculator, machine rigidity:** for soft machines (for example a 3018 or MPCNC) it suggests less depth per pass and slightly less feed, for stiff ones more depth. *Normal* gives the same values as before.
- **Router with speed dial:** for Makita RT0700, DeWalt DWP611 or an own table, the tool editor shows the dial position for the speed, and G-code and tool change name it. A speed the router can't reach gives a warning. Off by default.
- **Decorative milling, three tools** (*Extras → Decorative milling*, or right-click):
  - *Surface pattern* (router and laser): fills closed shapes with lines, grid, diamonds, waves, zigzag, bricks, honeycomb, scales, basket weave, rays, rings, dots or a hammered look. Keeps a distance from the edge, leaves holes free, and lines can fade in and out. The result is a group of normal shapes.
  - *Raised lettering with a ridge* (router): a V-bit follows the outline and cuts sloped faces that meet in a ridge, the ground around the letters is cleared to the same depth, holes in letters too. Depth comes from the thickest part; what stays flat on top and a cone that is too short are reported.
  - *Moulding* (router): mills a cross-section (slope, cove, round-over, ogee, steps, double round-over, half-round groove, bead) along a line or contour, roughing and finishing with the real shape of the cutter. The preview shows in red where the cutter can't reach. Loads a job or saves a file, never starts anything.
  - Checked with tests, the G-code check and simulated material removal (the ridge within 0.06 mm of the calculated faces, mouldings apart from vertical walls within 0.1 mm). G-code generation itself was not changed. **Not tried on a real machine:** look at the simulation first and try it in scrap.
- **Long board** (router, *Edit → Parts*, where *Split a large part* is): mill a part longer than the machine in sections. The finished program is split; after each section the board is moved along by a fixed distance onto two locating pins in the spoilboard. The program makes a file for the pin holes in the spoilboard and one per section, each drilling the holes for the next position first. A preview shows sections, pins and cuts. Cuts too close to a pin or a pin hole, and sections that don't fit the bed, are refused. Nothing starts by itself. Not together with the rotary axis or two-sided milling, and keep-out zones don't apply (you are told). Arcs at a section boundary become short lines. G-code generation itself was not changed. **Not tried on a real machine:** try it in scrap first, with the hand on the stop.
- **Lathe (first stage):** a fourth machine type beside router, laser and plasma, for GRBL and grblHAL boards with X and Z. Draw half of the contour from the side (or import a DXF/SVG) and open *Turning*:
  - Facing, roughing, finishing, grooves, drilling on centre and parting off, each with its own tool. Nose radius, approach angle and insert angle are part of the calculation, so the contour is never cut too deep, and it says where a tool can't reach
  - Cutting speed per material (aluminium, brass, steel, stainless steel, plastic) with a maximum speed for the chuck, motor power warning, spindle switched by the controller or by hand
  - X as radius or diameter (also G7/G8 for grblHAL), X+ towards or away from the centre, tools in front of or behind the centre. Programs use only straight moves and feed per minute, so plain GRBL is enough
  - Preview with chuck, tailstock, paths and material removal to play through. Programs are refused when a rapid move would touch material, a tool comes too close to the chuck or tailstock, the stock is too small, or a finishing pass would take too much
  - 3D view in the simulation and in *Turning*: the part as it is being machined, chuck with jaws, the tool with its real cutting edge, tailstock and paths, also live while a job runs. *Cut open* shows holes and grooves inside. Loaded programs are shown too, and rapid moves through the material are reported. Holder, chuck and jaw sizes are drawn, not measured
  - Set zero from a measured diameter (nothing moves). Before every start it asks about chuck key, clamping, tool and guard. Moves that make no sense on a lathe (go to 0,0, frame, height map, probing, lifting Z at a tool change, resuming in the middle) are off in this mode
  - Lathe tools in the library: turning tools with insert and holder angles, grooving tools and drills with a picture, calculated speed and feed, more than 30 common tools to take over (CCMT, DCMT, VCMT, WNMG, MGMN, HSS, drills), export, import and full backup. Not part of the folder sync yet
  - Wiring plans *Lathe axes* for all 16 GRBL boards: X and Z motor, limit switches, power supply and emergency stop, with direction, steps per mm and homing
  - Wiring plans *Lathe motor*: the brushless lathe drive YY-600D-V1.2.8 on its own (mains, motor, hall sensors, knob, direction switch, display) and connected to the same 16 boards. Where on/off and speed share one output (MKS DLC32 and DLC32 MAX, both CNC shields) the drive is switched through the coolant output with the new setting *on/off through M8*. The drive is treated as mains potential: always through a coupling relay and an isolating converter. A further view, *Switch hand / CNC*, shows a selector switch so the lathe can still be used by hand with knob and direction switch. Made from a seller's picture, **not tested on a real drive**; other versions of the drive can differ
  - Not yet: boring, threads, constant surface speed, tool turrets, automatic tool offsets. **Not tried on a real lathe:** run it without material first, with the hand on the emergency stop. **Testers wanted**
- **Simulation, machine around the material:** with *Material* on, router, laser and plasma show the bed (spoilboard with slots, honeycomb, slats), a see-through gantry that moves along, keep-out zones as clamps with their real height, and with a rotary axis the turning chuck with tailstock or the rollers. Can be switched off (*Machine*). It is only drawn: the sizes are not those of your machine, so it is no collision check
- **Fonts** (was *Try fonts*): 86 more included fonts, 112 in all, chosen for milling and laser, all free (OFL or Apache, licence file next to each). Your own text in every font with size, columns and filled or outline, filters for kind, source and Polish letters, and favourites that come first in every font list. Everything works without internet
  - **Own fonts stay saved:** add TTF, OTF or WOFF files or a whole ZIP, also several at once; before, an own font was gone after a restart. They can be removed again
  - **Does the cutter fit?** measures the strokes of your text and says from which letter height a cutter diameter fits, and can show only fonts that fit. An estimate from a painted sample: corners always stay round
- **Material with its own dimensions** (*Job → Material (stock)*): width, height, thickness and position in the drawing, per machine type and bed. It is drawn on the canvas, the simulation shows exactly this block, nesting and *Place on free spot* stay on it, and the setup sheet names the thickness. *Around the drawing* takes the size from the shapes, *Selection: depth = thickness* sets the milling depth. A note appears when shapes reach beyond the material or the program mills more than 1 mm deeper than its thickness. Without own dimensions everything stays as before, the G-code is never changed
- **Fixed clamping places** (*Job → Fixed clamping places*, GRBL boards): saves where the vise, stop or plate sits on the machine and which corner of the stock always touches it. After homing, one click sets the X/Y zero there, calculated from the place and the size of the stock, also in a chosen coordinate system G54 to G59. Nothing moves and Z is never touched. It asks first, refuses without homing, during jobs, probing and tool changes, with a rotary axis and on the back side of a two-sided part, and shows whether the machine's zero still matches, for example after the stock size was changed. The place and the vise jaws are drawn on the canvas, and the jaws can be added as keep-out zones. Saved per machine profile. Tested with a simulated machine, **not yet on a real one**
- **Design in 3D** (button *3D* in the toolbar): the drawing area at an angle, with the same editor. Drawing, selecting, moving, scaling, rotating, snapping, dimensions and nodes work as before. Under the drawing lies the material; for the router with the real result from the G-code, calculated again after every change, for laser and plasma with walls through the sheet. Drag the handle at the selection to change the milling depth. Keep-out zones and vise jaws are shown with their height. Right drag or the hand tool rotates, the wheel zooms. Not for lathe and rotary axis
- **Tool magazine** (*Machine → Probing → Tool magazine*, router): which tool is in which place.
  - *By hand*: the tool change window and the setup sheet name the place
  - *Automatic, fixed tool rack* (grblHAL and FluidNC): for spindles with a switched drawbar. The old tool is put away, the new one picked up (from above or fork), measured on the fixed sensor and Z adjusted. Z only goes down above a place and never below its height, sideways moves only at the clear height, the drawbar switches only with M64/M65 (never coolant or spindle outputs) and only after the spindle has stopped. Every place has to be gone through step by step first, any changed value asks for that again. After a stop in the middle the program does not guess what is in the spindle. Before starting it checks that all tools have a place. Tested with a simulated machine, **not yet on a real one**: make the first attempts without a tool and without air, hand on the emergency stop
  - The rack is drawn in the design, in 2D and 3D, where it sits relative to the current zero (last known zero or clamping place when not connected): places with number and tool colour, empty places, fork direction and the length sensor. It can be added as a keep-out zone so that rapid moves of the program pass above it
  - Wiring plans *Tool changer* for a ready-made ATC spindle and for a self-built one (spring pack, cylinder, 5/2 valve), on nine boards with a documented free output: MKS DLC32 MAX and BTT SKR Pro (grblHAL without coolant on that output), PiBot V4.96 Pro and V5.88 Ultra, BTT Rodent, 6 Pack (both) and Jackpot V1 and 3 (FluidNC `user_outputs`). The valve has its own 24 V circuit with pressure switch, the VFD's zero speed relay and a coupling relay in series, and the spindle only starts when clamped. The other boards say why there is no plan. Put together from documents, **not tried on a real tool changer**
  - Not included: changers the controller runs itself on M6 (carousels)

Checked with tests, in the preview and with the G-code check; 70 generator programs and a really milled project (5 sheets) give the same G-code as before. **Not tried on a real machine,** and recent projects only with tests and a mock list, not in the packaged app yet.

**Improved**
- **The Rust core is now required, and the first TypeScript copies are gone.** The program waits at start until the Rust calculation modules (WebAssembly) are loaded; if they cannot be loaded, a clear red message says so (in all 7 languages) instead of quietly calculating with a second copy. The TypeScript copy of the snap points (intersection, perpendicular, tangent, quadrant) is deleted – only Rust calculates them now. The same for wrapping the simulation around the rotary part (`wrapSimProgram`): only Rust wraps now, for programs of any size; if Rust fails, the program is shown flat with a note in the console. The box generator's panels are made only by Rust as well (also in the browser preview now, through WebAssembly); its TypeScript copy is deleted. The same for the birdhouse generator, the compartment divider, the slot-together shelf, the wood joints, the one-piece folding box, the candy holder, the shape box, the ornament, the family decoration, the letter toppers, the birth letter layout, the puzzle, the two-piece slot ornament, the shadow box, the mandala and the vent grille (also as nodes in the node graph), the ruler and dial, the stencil bridges, the surface pattern, the single-line engraving font, the plan for *Re-import drawing* and the placement search of *Nest* (the window still draws the part grids; in the app the search runs over the bridge, for very large jobs and in the browser preview in the WebAssembly), the word tile ornament (layout and plates), the small parts (label, keychain, photo frame), the gear generator (spur gears, racks, pulleys and sprockets, also the gear node), QR codes and barcodes (also for serial numbers; in the window through the WebAssembly), the living hinge (dialog, node, test card) and the size suggestion of the candy holder, the cutter load, the job cost and the largest cutter for a font, *Perforate*, *Place along path*, *Simplify*, *Remove duplicates* (also as nodes), *Join*, *Explode*, *Stretch* and *Close vectors* (also when choosing outside/inside/pocket for open lines), *Trim* (also the preview while hovering), *Offset* of open lines, *Dogbones* and *Material thickness*, *Array* (grid and circle, also the node) and *Text on path*, Bézier curves to points, *Distribute*, line dimensions and *Find parts* (also on import), the *Corner* and *Extend* tools (also while hovering), the sketch constraint solver, *Combine* (union, subtract, intersect), *Split by line*, *Weld and score*, *Tiles*, *Pattern fill* and *Round corners* (also as nodes), reading DXF, PDF/AI, HPGL/PLT and G-code files and Gerber/Excellon circuit boards (also in the browser preview), *Export* as SVG, DXF, PDF and PLT, the steps, tool changes and zero point on the setup sheet, the 3D body (slices, volume, top, milling plan and triangles) and the triangles for *Save STL*, *Trace image* (outlines and centre lines, also in the browser preview), material detection with the camera, the G-code check before *To machine* and for loaded files, *Arc fitting* of the mill G-code, keep-out zones over the finished G-code, the feed adaption in tight curves, the rotary axis wrap of the G-code, the cut order for laser and plasma, the post-processor files for LinuxCNC, Mach3, Mach4 and GRBL in inches with their read-back check, reading G-code for the simulation, run time, cost and setup sheet (also in the browser preview; the background thread there is gone), splitting a program for *Long board*, the lines and G-code of *Photo V-carve*, the command line, typed lengths, angles and sums in input fields, the star, slot, ring and centre-arc tools, the stock fit check and the size for *Convert to image*, reading Fusion 360 tool libraries, the 3D milling result in *3D view* and *Design 3D* (also in the browser preview), the relief from a picture or from outlines (preview and full grid; the background thread in the browser is gone), the slices and feature recognition of STL/3MF/OBJ/STEP models (also live while moving the height; the mesh stays in Rust for the dialog), shrinking a picture for the relief and photo V-carve preview, the area building blocks of the name generator and the decoration generators (uniting, growing, score lines, clipping lines), the season shapes, landscapes and the helpers of ornaments, word tiles and shape boxes (fitting text, motifs, base shapes) and *Split large part* (pieces, seams, joints and messages – the panel now shows what Rust works out, also in the browser preview; *Make pieces* still takes the pieces from the app's Rust) (an empty field in the folding box now reaches Rust as "not a number" and gives the same error message as before). The G-code of the shapes (mill, laser, plasma, lathe) now also comes from Rust in the browser preview: the same modules run as WebAssembly, and a new test shows they give the same programs as in the app. Generator dialogs try the WebAssembly first, then the app's Rust. `npm test` builds the WebAssembly first, so the tests always check Rust.
- **G-code only from Rust, with no second copy as a stand-in:** the G-code of the shapes for the mill, laser, plasma and lathe now comes from Rust alone. Until now the old TypeScript calculation quietly stepped in when Rust could not do a job; now there is no program and a clear message instead (all 7 languages): an image that is still loading (*wait a moment and try again*), a value that is not a number, or the reason with a request to report it. Nothing changes when Rust can do the job, which is every generator and milling mode we tried. The old TypeScript copies of the mill, laser and plasma G-code generators are now deleted (about 2,200 lines, among them the comparisons that ran beside Rust); *Load as job* and *Save G-code* in the lathe window also take the program from Rust. Quick previews without waiting use the same Rust as WebAssembly. **Image engraving** is now calculated only in Rust too (`imgraster.rs`): removing the background, scaling, adjusting and every raster method, for the laser G-code, the drawing and the engraving window alike. Before, the laser G-code took the window's own calculation – for big photos even the graphics card's, which can differ slightly from the CPU; now it is always the same exact result. On the shared test pictures not a single pixel changed (0 of 82,944, also with the angle-based methods). The background thread and the graphics-card path of the engraving are gone. The **lathe window** now draws the plan from Rust as well (moves, contour, stock, run time, messages – the same numbers as before in all 47 test cases, 5,488 moves); the TypeScript lathe planner and its G-code writer are deleted. Eleven more TypeScript files that the program no longer used were removed (detours round cut parts, corner power, ring fill, pockets and adaptive clearing, cut order, heat spreading, re-measuring points – all of these are calculated in Rust); their tests now check the Rust versions. The contour offset (tool radius, plasma kerf, joints, trochoids, the *Offset* command) and simplifying contours, and the **PCB isolation paths** (also in the browser preview; their background thread is gone) are calculated only in Rust now too; the unused TypeScript V-carve copy is gone. Eleven places where the window calculated and Rust only counted when it was exactly the same now ask Rust alone: the zero command after X/Y probing and the centre between two sides, the resume marks, fixed clamping places (also the G10 command), the camera offset, *Print & Cut* and *Plate* alignment, the router dial step, the generator re-edit check and the two-sided milling checks. Without an answer there is an error message and nothing is sent. Stored lists – tools, laser layers, plasma cuts and mill profiles, when loading, importing, adding and editing – are checked only in Rust now (the window only gives a new id where one is missing), so the start log no longer shows `cut_data_check … same as the TypeScript` lines; the four compiler warnings during `npm run tauri dev` are gone. The **height map** is applied only in Rust now as well (very long programs and the browser preview included); if Rust cannot answer, the start is refused with a message (7 languages) and nothing is sent. **Resuming a job** (preamble and jump marks) is planned only in Rust too, also for very long jobs and in the browser preview; old compare-only helpers that nothing called any more are gone. **Rotary axis with a 3D model** (model on the axis, sides, roughing, finishing, chaining, preview) is calculated only in Rust now too – the 3D window no longer falls back to the window copy. The **profile strip** (moulding) paths and the **raised letters with a ridge** plan come only from Rust as well, also in the browser preview. The **per-shape planning of laser and plasma** (start point at the sharpest corner, lead-in and lead-out, overcut, holding tabs) is now calculated only in Rust as well – for the laser it was still entirely the window's; the pinned planning cases and all laser/plasma G-code tests give the same result. The laser values of a single shape (material test grid, test card) and the cutting value calculator (feed, speed, step down suggestions) come only from Rust too, as do the cutting values of a shape that go into the G-code, the tool magazine list, the two-sided setup, joining open lines (offset, repair) and the stock fit check. Camera zero (offset, drive plan, zero command), the command line, star/slot/ring and line dimensions no longer have a window stand-in either; the camera drive is only planned and carried out when Rust's plan only raises Z before moving sideways – on every path, also the WebAssembly one. The 3D lathe view simulates only in Rust as well (no window copy as a stand-in). The climb/conventional milling direction rules (which way round a contour or circle is cut) exist only in Rust now; the tests ask Rust too. So do the trochoidal circles along a contour and the depth curve of flutes (645 cases compared with the old window copy before it was removed – all the same). The same holds for thread milling paths and the laser's Z per pass (156 248 cases compared, all the same). Limiting cut values to the machine and tool, forgetting tested magazine slots after a change and the coordinate system for resuming no longer have a window copy either. Nor do the depth on a wrapped rotary part, the flat of a square or many-sided rotary stock at a place, the rotary Y-to-A conversion and the scan offset shift of the laser test card (298 cases compared first, all the same). The small helper calculations of the generators – drawer sizes and hinge hole of the box, compartment sizes of the divider, shelf heights, inner sizes of the fold box, dogbones of wood joints, the birdhouse entrance and the frame of the letter topper – also exist only in Rust now (3 438 cases compared first; the same, apart from the last digit of sine and cosine). The moulding paths and the depth of raised letters with a ridge no longer have a window copy for the tests either. Nor do clipping a line to a piece when splitting a large drawing, the order of plasma spot points, the fit of a re-imported drawing and the kerf read from the laser test card (272 cases compared first; the same apart from the last digit). Lead-in and lead-out of milled contours are planned only in Rust as well (1 080 cases compared first, all the same within 4e-15 mm). The photo V-carve depth for a groove width, the machine rigidity factors of the cutting value calculator, the ruler ticks of the scale generator and the filling of too-close cut-outs in a shadow box layer have no window copy any more either (147 cases compared first, all the same). The grid inside a birth letter (does a box fit, the widest band for the name, free places) is only in Rust now too (855 cases compared first, all the same). **Camera alignment:** the mapping that is saved and the G-code of the four marks that are burnt now come only from Rust (also in the browser preview); if Rust does not answer, a message says so and nothing is saved or burnt (all 7 languages). The window still works the mapping out itself only to draw the preview. The pinned marks give the same G-code as before. Not tried with a real camera or laser. **Splitting a large drawing for laser and plasma:** which layers cut, what every shape is (cut, fill, line, kerf, room around it) and the fingerprint now come only from Rust (also in the browser preview), the window copy is gone; the pinned cases give the same values as before. Left-over background comparisons that compared Rust with Rust (image size when turning vectors into an image, per-shape laser/plasma planning) were removed. Not yet tried at a machine.
- **The simulation's material removal is now computed by the Rust core (first step of "Rust only").** In the app the window no longer carves the material itself: the Rust core keeps the state, carves a few milliseconds per request on its own thread (the window stays smooth) and sends only the 64 × 64 tiles that changed; the window copies them into its raster and draws. Jumping back makes the Rust core start over. If the Rust core is missing, the program is too large or the grid sizes differ, the window carves itself as before (the browser preview always does). Checked on every test run: in Rust, carving in 1-ms steps with stops and a jump back gives exactly the raster carved in one go for every pinned case; in the window, a stand-in that answers like the Rust core leaves exactly the raster carved in one go, also after a jump back, and the window carves itself when the Rust core is missing or stops in the middle. Ran in the app with a real project (1483 × 2025 cells carved in Rust).
- **DXF, PDF/AI, HPGL/PLT and G-code files and the image trace are now read by the Rust core (second step of "Rust only").** In the app the window no longer reads these files itself: what the Rust core reads is inserted. The image trace dialog sends the picture to the Rust core once and then only the settings each time a slider moves; *Insert* waits for the latest settings. The window reads or traces itself only when the Rust core is missing (the browser preview), reports an error, or a number in its answer is missing (a broken value in the file – the window then keeps its own reading of it). SVG files are still read by the window. Checked on every test run: the pinned DXF, PDF, HPGL, G-code and trace cases are read the same by the Rust core, and a stand-in for the Rust core shows that its answer is used and that the window reads the file when the Rust core fails. Tried in the app: works.
- **Generators calculated by the Rust core: living hinge, vent, ruler/protractor/clock, mandala, fold box, divider, finger and dovetail joints, slot shelf, 3D slot ornament, puzzle, label/keychain/photo frame, birdhouse and box generator with their 3D views, layout of the birth letter (part of step 2 of "Rust only").** In the app these dialogs no longer calculate in the window: every change goes to the Rust core, its result is drawn in the preview and inserted. Only one calculation runs at a time; changes made meanwhile are merged into one, so the preview shows the newest settings and nothing in between. *Insert* waits for the result of the latest settings, and a second click does not insert twice. The window calculates itself when the Rust core is missing (the browser preview), reports an error (from then on for this dialog), or a number in its answer is missing. Text (labels, keychains, the names on the birth letter) is still read from the fonts by the window. Checked on every test run: the pinned cases of all these generators give the same result in the Rust core, and a stand-in for the Rust core shows that only the newest settings are calculated and shown, that *Insert* gets their result, and that the window calculates when the Rust core fails. Tried in the app: works.
- **More calculated by the Rust core: QR codes and barcodes (also for serial numbers), stencil bridges, candy holder, word tiles, ornament, family decoration, letter topper, shadow box and shape box with its 3D view (step 2 of "Rust only").** In the app these dialogs and tools show and insert what the Rust core calculates, in the same way as the generators above; the fonts are still read by the window. For ornament, family decoration, letter topper, shadow box and shape box the window and the Rust core can differ by hundredths up to about a tenth of a millimetre on round frames and walls (sine and cosine can differ in the last digit, and simplifying the outline then keeps other points) – the window itself already differs like this between macOS and Windows; the Rust core gives the same result on every computer. Checked with the pinned cases of the tests (now also that the Rust core gives the same fields as the window) and in the browser preview. Tried in the app: works.
- **Gear generator, dogbones and material thickness calculated by the Rust core (last part of step 2 of "Rust only").** The gear calculation now gives only numbers – parts, smallest tooth gap, sizes, key, warnings – and the window makes the info lines, warnings and part names from them; in the app the numbers come from the Rust core (checked against the old calculation with 14,400 settings: same parts, names, info and warnings). Dogbones and material thickness: the Rust core now returns the whole changed shapes, and the dialogs show and apply them. The tests pin the whole shapes, also shapes as they come from the app (layer, tool, group, generator data, curves, text on a path, a rotated rectangle, arcs and lines), and the Rust core gives the same field for field. The suggestion for the drawn thickness is still worked out by the window. Tried in the app: works.
- **Laser and plasma: the start corner no longer depends on rounding.** A cut starts at the sharpest corner of the shape. When several corners are equally sharp – a regular hexagon, a turned square, a star – the last digit of the calculation used to decide which one, and that could be any of them. Now the first of the equally sharp corners wins, the same every time and on every computer. For such shapes the cut may start at another corner than before; the shape itself is the same. Checked with the G-code check for all generators in laser and plasma mode. **Not tried on a real machine.**
- **G-code for mill, laser and plasma made by the Rust core only (step 3 of "Rust only").** In the app the G-code of the shapes now comes from the Rust core alone – for "To machine", "Save G-code", the simulation and every preview; the window no longer makes it as well (until now the mill used Rust's G-code only when it was the same as the window's, and laser and plasma only compared). The steps after it are as before (arc fitting, keep-out zones, rotary axis, notes), and the G-code check before "To machine" still checks the finished text. If the Rust core cannot make a job (for example an image still loading, or something it does not know yet) or reports an error, the window makes the G-code as before; the development terminal says which one did. That both make the same G-code is shown line for line by the pinned mill, laser and plasma cases, and Andreas' runs always reported "same". **Not tried at the machine yet** – please run a mill, a laser and a plasma job without workpiece or at low power.
- **The steps after the G-code (arc fitting, keep-out zones, rotary axis) made by the Rust core too.** In the app they now also run in the Rust core when the G-code came from it, instead of in the window with a comparison; if the Rust core fails at one step, the window does that one step. The steps are written once and answered either by the window or by the Rust core, so the two ways cannot drift apart. G-code calculations now run one after another, so two at the same time (for example a preview and "To machine") cannot mix up their warnings. The lathe G-code is made the same way: in the app the Rust core plans the passes and writes the G-code, and the window only turns its messages into text. Checked with tests and in the browser preview (arc fitting, a keep-out zone, the rotary axis, two calculations at once). **Not tried at the machine yet.**
- **Path tools calculated by the Rust core: simplify, copies along a path, remove doubles, join, explode, stretch, perforate, heal (close gaps).** In the app these tools now show and apply what the Rust core calculates; the window calculates only without the Rust core. Checked with tests and in the browser preview. **Not tried in the running app yet.**
- **Placing tools calculated by the Rust core: text on path and arrays (grid and circle).** In the app the Rust core sets the letters on the curve and works out where the copies go; the window shows and inserts its result and calculates only without the Rust core. Drawing the font into letters stays in the window. Checked with tests and in the browser preview. **Not tried in the running app yet.**
- **Combine, subtract, intersect, split by line, weld and offset of open lines calculated by the Rust core.** In the app the Rust core works out which shapes go away and the new outlines (with holes as a group, score lines for weld) and the offset lines of open lines; the window builds the shapes from that and calculates only without the Rust core. A test shows that the shapes built this way are exactly the ones the window made before. The yellow preview while choosing the side of an open offset is still drawn by the window. Checked with tests and in the browser preview. **Not tried in the running app yet.**
- **Round corners, pattern fill and tiles calculated by the Rust core.** In the app the Rust core rounds the corners, plans the pattern (which shapes form the motif, where each whole copy goes, the pieces cut at the edge) and splits a drawing into tiles; the window takes over its result and calculates only without the Rust core. Tests show that what is built from the Rust core's answer is exactly what the window made before. Checked with tests and in the browser preview. **Not tried in the running app yet.**
- **Surface textures, raised letters with a ridge, mouldings and photo V-carving calculated by the Rust core.** In the app the Rust core fills the surface texture (preview and insert), works out the depth and the nesting for raised letters, and makes the moulding paths that go into the G-code (preview, *Load* and *Save*), and plans and makes the paths of a photo V-carving (preview, *Load* and *Save*); the window calculates only without the Rust core. That both give the same textures, plans, moulding and photo G-code is shown by the pinned cases. All four checked in the browser preview. **Not tried in the running app or at the machine yet** – please run a moulding and a photo V-carving without workpiece first.
- **Vector export, setup sheet, stock plate and PCB files done by the Rust core.** In the app the Rust core writes the exported vector file, reads the program for the setup sheet (operations, tool changes, zero point), marks the used area of the stock plate after a job and finds the next free spot, and reads Gerber and drill files; the window does it only without the Rust core. That both give the same results is shown by the pinned cases. Setup sheet, marking and free spot checked in the browser preview; export and PCB files by the tests. **Not tried in the running app yet.**
- **Distribute evenly, finding parts (outline with its holes), mirror and rotate by 90° done by the Rust core.** In the app the Rust core works out how far each part moves for equal gaps, and which shapes form one part – for *Split into parts* and when a drawing is imported – and mirrors or turns the selection with the buttons (shapes with unusual data are still turned by the window); the window does it only without the Rust core. A test shows that taking over the Rust core's answer gives the same parts. Checked with tests and in the browser preview. **Not tried in the running app yet.**
- **Reliefs built by the Rust core.** In the app the Rust core now builds the relief from an image or from contours (height field and 3D surface) and hands it to the window as raw data; the window builds it only without the Rust core or when that fails. That both build the same relief bit for bit is shown by the pinned cases. **Not tried in the running app yet.**
- **3D milling on the rotary axis done by the Rust core.** In the app the Rust core now also places the model on the axis, turns it for each side, makes the roughing and finishing paths all the way round from the height fields and the preview on the cylinder; until now the window did these steps and the Rust core only checked them. The G-code is made from the Rust core's paths. That both give the same results is shown by the pinned cases. **Not tried in the running app or at the machine yet** – please run a rotary 3D job without workpiece first.
- **Inserting a 3D model as contours done by the Rust core.** When an STL, 3MF or OBJ model is inserted as a cut at one height or as recognised features (outline, holes, pockets), the contours now come from the Rust core at the same height; the live preview while moving the height is still drawn by the window, and without the Rust core the window does it all. That both give the same contours is shown by the pinned cases. **Not tried in the running app yet.**
- **Trim, corner and extend tools calculated by the Rust core on the click.** In the app the Rust core works out which part is cut away, the rounded or chamfered corner and how far a line is extended when you click; the preview while moving the mouse is still drawn by the window, and without the Rust core the window does it all. Checked with tests and in the browser preview. **Not tried in the running app yet.**
- **STL for 3D printing, milling a 3D body and Fusion 360 tool libraries done by the Rust core.** In the app the triangles of a saved STL (from shapes or from the 3D body), the milling plan when a 3D body is turned into milling shapes, and the tools read from a Fusion 360 library now come from the Rust core; the window does it only without the Rust core. That both give the same triangles and tools is shown by the pinned cases. **Not tried in the running app yet.**
- **Re-importing a drawing done by the Rust core.** In the app the Rust core now makes the plan (what changed, is new, is gone or unclear) and carries it out when you click *Update drawing*; the window does it only without the Rust core, for very large drawings, or when a shape holds data the Rust core cannot pass back unchanged. The window waits for the new plan when the drawing changes while it is open. That both give the same plan and the same result is shown by the pinned cases. Checked with tests and in the browser preview. **Not tried in the running app yet.**
- **Pieces of a large part split with joints made by the Rust core.** When you make the pieces of a split part, in the app the Rust core now splits the drawing and the pieces (whole shapes, cut outlines with the joints, groups) are built from its answer; the window does it only without the Rust core or if the Rust core decides differently whether the part may be split. A test shows that pieces built this way are exactly the ones the window made before, for every pinned case (mill, laser, plasma). **Not tried in the running app or at the machine yet** – please mill or cut one split part as a test.
- **Sketch constraints solved by the Rust core.** When you add a constraint, type a new length, diameter or angle, restore one, or move constrained shapes and let go, in the app the Rust core now solves the constraints and the shapes take over its result; while you drag a single point the window still solves at once, and without the Rust core it does it all. That both solve the same is shown by the pinned cases. Checked with tests and in the browser preview. **Not tried in the running app yet.**
- **Camera material detection done by the Rust core.** *Detect material* in the camera window now takes the plate, its holes and corners from the Rust core in the app; the window detects only without the Rust core. That both detect the same is shown by the pinned cases. **Not tried with a real camera yet.**
- **Cost calculator calculated by the Rust core.** In the app the costs, prices and profit in the cost calculator come from the Rust core; copying and the CSV wait for the newest result. Without the Rust core the window calculates. Checked with tests and in the browser preview.
- **Nesting searched by the Rust core.** In the app the Rust core now searches the places for the parts (also when duplicating with nesting and when spilling onto further beds) on the same grids the window draws, and the window lays the parts down from its answer; without the Rust core, for very large jobs or if it fails, the window searches as before. 35 more pinned cases (ties between two turns, slots only an upright part fits in, obstacles in the corner and off the grid, rows that fill the bed, empty group ids, a slanted remnant) show the same places, and a test shows that laying down the answer gives exactly the same shapes. **Not tried in the running app yet.**
- **Start of a job: height map, resume and the G-code check done by the Rust core (step 4 of "Rust only").** In the app the Rust core now adjusts Z to a measured height map when a job starts, builds the lead-in when a job is resumed from a line (also the preview in the resume window), and checks the G-code before *To machine*; the machine gets what the Rust core made. If it refuses (for example relative coordinates or G92 when resuming, an arc in another plane with a height map), the start is refused with the same message as before. Without the Rust core, for very long programs or if it fails, the window does it as before. Loaded G-code files are still checked by the window at once, so the warning is there before any start. **Not tried at the machine yet** – please start a job with the height map switched on and resume a job from a line, both without workpiece and with the E-stop at hand.
- **Stop also cancels a start that is still being prepared.** Between the click on *Start* and the real start the program converts drill cycles, reads the coordinate system, adjusts to the height map and may ask about the tool magazine and the machine limits. A click on *Stop* in that time now cancels the start – the job no longer starts afterwards. Until now Stop did nothing in that moment. **Not tried at the machine yet.**
- **Camera zero point: the drive is planned by the Rust core, and Stop is checked before every command.** In the app *Set zero with the camera (drive)* now drives by the plan of the Rust core (lift, move, set zero); a plan that would lower Z is never used. If *Stop* was pressed while the program waits between the steps, no further command is sent – until now the drive went on with the next command. Without the Rust core the window plans as before. **Not tried at the machine yet** – please try it once without workpiece and with the E-stop at hand.
- **Long board: sections made by the Rust core.** In the app the Rust core now splits the program into the sections, works out where paths would run over the pins or the holes for the next section, and the sections that are loaded or saved are its result; *Load* waits for the newest result. When a section is saved for another controller (LinuxCNC, Mach3 …) the window still makes it for that controller. Without the Rust core the window does it all. Checked with tests and in the browser preview. **Not tried at the machine yet** – please mill the first two sections of a long part as a test.
- **Height map: a move into a huge coordinate no longer hangs the program.** With the height map switched on, a move is cut into short pieces. A move to a wrong, huge coordinate (for example X99999999999999999999999) made endless pieces and the window hung when the job was started; a move to an endless number was even dropped from the program without a word. Now a move of more than 200 000 pieces, or a program of more than 5 million lines after cutting, is refused with a message and the job does not start. Normal jobs are not affected – a 20 m long line still works. The same in the window and in the Rust core. **Not tried at the machine** (the machine does not move in this case).
- **Machine limits and the tool magazine at the start, and files for other controllers, done by the Rust core.** In the app the Rust core now decides at *Start* whether the job runs past the machine limits (the start is blocked as before, *Start anyway* stays) and which tool numbers the job uses and where the first tool sits in the magazine. Saving a file for LinuxCNC, Mach3, Mach4 or GRBL in inches is translated, read back and checked by the Rust core. Only a complete answer of the Rust core is used; otherwise, and without the Rust core, the window does it as before. **Not tried at the machine yet** – please start one job that is too large for the machine (it must be refused) and one with a tool change from the magazine, without workpiece.
- **Laser test card and material test grid made by the Rust core.** In the app the Rust core now lays out the test card (with all its texts in the chosen language) and the material test grid with its labels; the window does it only without the Rust core. That both give the same is shown by the pinned cases. **Not tried on a laser yet.**
- **PCB isolation paths and camera alignment done by the Rust core.** In the app the isolation paths of a circuit board are now calculated by the Rust core (until now by a background worker of the window, which still does it without the Rust core). When the camera is aligned, the Rust core writes the G-code of the crosses that are burnt and works out the mapping from the camera picture to the bed that is saved. **Not tried with a real board or camera yet** – burn the crosses at low power.
- **Tool magazine moves planned by the Rust core.** When a tool is put back, fetched or a slot is checked, in the app the Rust core now plans the moves (up, across, down into the slot, open/close); the window still drives them one by one with all its checks and stops between the steps as before. A plan with an unknown step or a missing number is never used, and a tool change stopped while the plan is made does not move on. Without the Rust core the window plans. **Not tried on a real magazine** – please try it slowly, without workpiece and with the E-stop at hand.
- **The Rust core also runs inside the window (WebAssembly).** The same Rust calculations are now also built as WebAssembly (`src-wasm`, it uses the very same files as the app) and loaded when the program starts. They answer at once, so they can be used where the window cannot wait – while the mouse moves or while typing – and they also work in the browser preview. The first user is snapping: intersections, perpendicular and tangent points and quarter points now come from Rust. If WebAssembly is missing or a calculation fails, the window calculates as before. `npm run dev` and `npm run build` build it (needs `rustup target add wasm32-unknown-unknown`); the release build installs it. A test compares Rust's snap points with the window's.
- **Drawing tools calculated at once by the Rust core (WebAssembly).** Stars, slots, rings, arcs around a centre, the command line (points like @50<30, commands), lengths typed in inches, curves (Bézier nodes to points, also while a node is dragged), line dimensions, sketch constraints while a point is dragged and their degrees of freedom, and the stock check after the G-code is made now come from Rust inside the window; without WebAssembly the window calculates as before. A test runs about 1 000 pinned twin cases in the WebAssembly build – the same answers as the app's Rust.
- **Polygon maths of the generators done by the Rust core (WebAssembly).** Almost all generators, combining shapes and many tools join, cut and intersect areas with the polygon-clipping library. Every such calculation now goes to the same maths in Rust inside the window – about three times faster in a test – and gives the same result; if WebAssembly is missing or Rust refuses an input, the library calculates as before. All 241 pinned polygon cases give the same answer in the WebAssembly build, and the G-code check over 74 generator runs (mill, laser, plasma) found nothing.
- **Linked copies follow their original by the Rust core (WebAssembly).** After every change and after undo/redo the copies are now brought up to date by the Rust core inside the window; the shapes stay the same objects, only their values change. If a shape holds data Rust cannot take over unchanged, the window does it as before. A test shows the same shapes for all pinned cases.
- **Single-line engraving font laid out by the Rust core (WebAssembly).** Texts in the single-line font (text tool, labels of the material test, text on a path) are now laid out by the Rust core inside the window, which has the font built in; without WebAssembly the window loads the font and does it as before.
- **Cut data, laser layers, clamping places, the tool magazine list and the two-sided setup checked by the Rust core (WebAssembly).** The cutting-data calculator and material profiles, the values of a laser layer with its own settings, the cut data of a shape when the G-code is made, the saved clamping places, the tool magazine (loading and every change in its window) and the two-sided setup of a project are now worked out by the Rust core inside the window; without WebAssembly the window does it as before. All pinned cases of these lists give the same answer in the WebAssembly build.
- **Gamepad, hold-to-jog and the small machine rules decided by the Rust core (WebAssembly).** While the gamepad or a held jog button drives the machine, the Rust core inside the window now plans every step (speed, the limit to $110–$112, the step against the bed and the machine travel). No step from Rust reaches the machine unchecked: it may not be faster than allowed, not go further or the other way than wanted, not cross the bed or the travel limits, and the line must match the step; otherwise the window plans it as before. The travel limits, the spindle direction (M3/M4 swap), the active coordinate system, the *Job here* zero command, the laser preset values and the inlay depths are worked out by both, and Rust's answer is only used when it is exactly the same. Gamepad buttons, jog speeds, the sync list order, M0/M1 stops of the simulation, *Select similar* and the plasma pierce count also come from Rust, each answer checked. The Stop button still decides in the window and sends at once – nothing may hold it up – and Rust checks its decision right afterwards (a difference only shows in the console). Releasing a button, jog cancel and Stop do not depend on any of this. All pinned rule and jog cases give the same answer in the WebAssembly build. **Not tried at a machine yet:** please test jogging, gamepad and Stop without a workpiece and with the emergency stop at hand.
- **X/Y probing, clamping places and the camera offset also calculated by the Rust core in the window (WebAssembly).** The zero command after X/Y probing, the centre from probed sides, the clamping place values (corners, zero, the G10 command, the offset, the jaws) and the camera offset (measuring, the zero command at the crosshair, the drive plan to the camera point, *arrived?*) are now worked out by Rust and the window at once, and Rust's answer is only used when it is exactly the same – these values set the zero or move the machine. Right after each probing run Rust replays it with the machine's answers and reports any difference in the console. The probing run itself stays in the window, because it waits for every answer of the machine and Stop must be able to end it at any time. The WebAssembly test now also replays all pinned probing, camera offset and height map cases. **Not tried at a machine yet.**
- **grblHAL settings, the cutter load and the font fit worked out by the Rust core in the window (WebAssembly).** After reading the grblHAL setting descriptions ($EG, $ES, $ESG), the settings and groups now come from Rust – when its answer is complete and it recognised the very same lines as setting lines as the window did; otherwise the window's reading stays. The cutter load in the tool window and *largest cutter that fits* in the font tester are calculated by Rust too (an incomplete answer is not used). Before, Rust only compared these afterwards.
- **Laser and plasma paths planned by the Rust core in the window (WebAssembly).** The plan of every plasma shape and every laser line layer – cut direction, start point (by hand or at the sharpest corner), lead-in, holding tabs, overcut and lead-out – is now made by Rust at the same moment as by the window, and Rust's plan is used when it is exactly the same; otherwise the window's plan is used and the console says so. So the G-code stays the same character for character: a new test makes the G-code of all 40-odd laser and plasma test drawings with and without Rust and compares it, and the G-code check over all 74 generator runs (router, laser, plasma) found nothing. Open lines of a laser layer keep the window's plan. Before, Rust only compared the plans afterwards. **Not tried at a machine yet.**
- **Joining lines and the resume jump marks by the Rust core in the window (WebAssembly).** Joining open lines into closed outlines (for milling modes that need a closed shape) is now done by Rust; an answer that uses a shape twice or names an unknown one is not used. The jump marks for *Resume job* in a loaded G-code file are read by Rust and the window together, and Rust's marks are used when they are exactly the same.
- **SVG paths read by the Rust core in the window (WebAssembly).** When an SVG file is imported, the path data (lines, curves, arcs) is now turned into points by Rust; an answer with broken numbers is not used and the window reads the path instead. Before, Rust only compared it afterwards.
- **3MF and OBJ models read by the Rust core.** In the app, 3MF and OBJ files are now read by Rust (`meshimport.rs`, new command `import_mesh_data`), which hands the triangles straight to the window; before, Rust only compared the count, size and checksum afterwards. If Rust cannot read the file or its answer is incomplete, the window reads it as before and shows its own (translated) message. **Not yet tried in the app with a real file.**
- **Print & Cut, straightening a skewed plate and the router dial by the Rust core in the window (WebAssembly).** The rotation and shift for *Print & Cut* and for a skewed plate, and the dial setting shown for a router speed (also written into the G-code comments), are now worked out by Rust and the window together; Rust's values are used when they are exactly the same – in all pinned cases they are.
- **Two-sided milling checks by the Rust core in the window (WebAssembly).** The pin problems, the depth problems of both sides and what the other side removes under each cut (used for the onion skin) are now worked out by Rust and the window together, and Rust's answer is used when it is exactly the same – in all 43 pinned cases it is, so the G-code does not change.
- **Linked copies in a project file cleaned by the Rust core in the window (WebAssembly).** When a project is opened, broken or outdated links of linked copies are now cleaned up by Rust, in place (the shapes stay the same objects); lists Rust cannot take over are cleaned by the window as before.
- **Loaded G-code files checked by the Rust core in the window (WebAssembly).** The safety check of a loaded G-code file (up to 2 MB) is now done by Rust and the window together, still at once when the file is loaded; Rust's list is shown when it is exactly the window's – if one of them finds something the other does not, the window's list is shown. All 564 pinned cases are exactly the same.
- **Lathe simulation run by the Rust core in the window (WebAssembly).** The 3D lathe view (simulation and lathe window) now lets Rust keep the state of the part and hands over the finished meshes for every frame; the window only draws them. A test compares more than 300 frames of over 20 programs with the window's own simulation: the meshes and the warnings about rapids into the material are the same bit for bit. Without WebAssembly, or if Rust fails, the window simulates as before.
- **Rotary axis simulation wrapped by the Rust core in the window (WebAssembly).** For a job on the rotary axis the simulation now takes the program wrapped around the part from Rust (the moves, times, depths and, for square or other non-round stock, the material-removal raster); the window only builds the program from Rust's lists. A test compares every pinned program, stock shape and option with the window's own wrapping: all lists are the same bit for bit (only the colour range may differ in the last digit). Without WebAssembly or for very large programs the window wraps as before.
- **Generator runs tagged and checked by the Rust core in the window (WebAssembly).** When a generator inserts its parts, Rust writes the marks that allow editing the run again (into the very same shapes); when a run is opened for editing, Rust and the window check together what was changed by hand, and Rust's answer is used when it is exactly the same. Replacing the parts on OK stays in the window (the whole drawing with image data would have to go there and back). All pinned cases are exactly the same.
- **Laser and plasma: the planning of every shape is checked by the Rust core.** When the G-code is made, the Rust core plans each shape again in the background – direction (by hand or the plasma rule), start point (by hand or the sharpest corner), lead-in, holding tabs, overcut and lead-out for plasma; direction, start, lead-in and holding tabs for the laser – and compares it with what the window planned. The G-code is the same as before; a difference is only written to the console. Checked on every test run with 60 plasma shapes and 13 laser layers taken from the real G-code generators (holes, stars, regular polygons, tabs set by hand and automatically, start and direction by hand, small holes, kerf too big, a lead-in that must not cross a thin arm, spikes) – all the same. **Not tried in the running app or on a real machine.**
- **PCB files and isolation paths are checked by the Rust core.** The Rust core reads every Gerber and drill (Excellon) file a second time after the window – apertures, macros with their arithmetic, arcs, regions, step-and-repeat, clear polarity, mirroring and scaling, drill formats, slots, routed arcs and repeats – and compares. When you insert a board, it also calculates the isolation paths again in the background – the distance field of all copper, the copper outlines, every pass, the nets and the places where two nets are too close for the cutter – and compares them with what the window calculated. What is inserted is the same as before; a difference is only written to the console. Checked on every test run with 47 Gerber and drill files read the same and 16 boards with the same isolation paths (round, square, oblong and polygon pads, pads with holes, a thermal, traces with arcs, copper pours with cleared areas, several passes, narrow places, a trace thinner than the grid) – all the same. **Not tried in the running app.**
- **Post-processor (LinuxCNC, Mach3, Mach4, GRBL in inches) is checked by the Rust core.** When a file for another controller is saved, the Rust core translates the program a second time in the background – inches, arcs centred again after rounding, short arcs written as lines, tool table or pause, spin-up waits, dwell formats, comments, line numbers and every reason to stop – and compares it with the file the window wrote, character for character. The read-back check before saving (the file read again with the simulation's reader and compared with the original program: path, feeds, speeds, unit) is done a second time in Rust as well. The saved file is the same as before; a difference is only written to the console. Checked on every test run with 2186 combinations of 67 programs (the test drawing, 400 arcs, tiny arcs, ramps, odd spellings, 38 programs that must stop), 10 post definitions and 7 option sets, 1324 files read back and 3276 files spoilt on purpose (wrong unit, feed, speed, a lost or added move, an arc the wrong way) – all the same. **Not tried in the running app or on one of these controllers.**
- **Machine limits before the start are checked by the Rust core.** When a job starts on a GRBL machine, the Rust core goes through the job a second time in the background – every target including rapids, arcs in all three planes (also with R), inches, relative moves, G53, and everything that cannot be worked out (G92/G10, another work offset, G28/G30, probing, tool length, cycles) – and checks the machine limits again with the same position and settings. Whether the start is allowed is still decided by the window, as before; a difference is only written to the console. Very long jobs (over 200,000 lines) are not compared. Checked on every test run with 61 jobs (the test drawing, 300 random moves and arcs, odd spellings, jobs just over the limits) against 14 machine states (normal and reversed homing, not homed, missing settings, a rotary axis left out, unclear position) – all the same. **Not tried in the running app or on a real machine.**
- **QR codes are checked by the Rust core.** When a QR code is inserted, the Rust core encodes the text a second time in the background – version, error correction blocks, all eight masks and the outlines of the dark areas – and compares it with the code the window made. What is inserted is the same as before; a difference is only written to the console. Checked on every test run with 200 codes (50 texts – empty, short, umlauts, emoji, Wi-Fi and web addresses, right at the size limits, too long – each with the four error correction levels) and the penalty points of 104 test patterns that choose the mask – all the same. **Not tried in the running app.**
- **Saving a drawing as SVG, DXF, PDF or PLT is checked by the Rust core.** When the drawing is exported, the Rust core fits circles and arcs into the polylines a second time and writes the same file in the background – Inkscape layers and groups, escaped names, embedded pictures (only safe ones), DXF R12 with cleaned layer names (umlauts become plain letters, as before), colours, bulged polylines and arcs, the one-page PDF and the HPGL pens – and compares it with the file the window wrote, character for character. The saved file is the same as before; a difference is only written to the console. Checked on every test run with 9 drawings (every kind of element, odd layer names and colours, polylines that become circles and arcs, rounding right at ...5, tiny circles, unsafe pictures, 60 random elements on 9 layers) in all four formats – all the same. **Not tried in the running app.**
- **Long boards in sections are checked by the Rust core.** When the long-board dialog opens, the Rust core splits the whole program a second time in the background – the sections and their overlap, the checks of shift, window and pins, every section program line by line (cuts inside the window moved by the shift, lifting at the border and plunging again in the next section, tool and spindle lines only where something is cut), the pin hits and the pin hole programs – and compares it with what the window calculated. The section files are the same as before; a difference is only written to the console. Checked on every test run with 118 jobs (the test drawing with and without tool table, rectangles and arcs across the borders, tool changes with M0 and M6, drilling with dwells, odd spellings, 14 random programs with every kind of line) – all the same. **Not tried in the running app or on a real machine.**
- **Tool magazine: the steps of every tool change are checked by the Rust core.** When the rack fetches, puts back or looks at a slot, the Rust core works out the same steps a second time in the background – up to the clear height, across, down to the slot (the last mm slowly), the clamp output, the fork entry – together with the check whether the rack may move at all, and compares them with the steps the window runs. Cleaning a stored magazine, saving the magazine settings (which tests must be done again) and the tool numbers of a program at the start are compared too. What the machine does is the same as before; a difference is only written to the console. Checked on every test run with 14 magazines (valid, broken and made-up ones, top and fork entry, every direction) and 6 machine states – all the same. **Not tried in the running app or on a real machine.**
- **Two-sided milling: the checks of both sides are checked by the Rust core.** When the G-code of a side is made, the Rust core repeats in the background what the window checks – where the pins are suggested and what is wrong with them (no mirrored partner, off the stock or bed, in a part, too close together), how the pin hole is made with the chosen tool, what front and back do together with their depths (part loose, tabs too thin, a hole, a web too thin, onion skin kept) and how deep "cut through" has to go – and compares. Loading a two-sided setup from a project is compared too. Warnings and depths are the same as before; a difference is only written to the console. Checked on every test run with 11 stored setups (also broken ones and every kind of number JavaScript accepts) and 24 jobs – all the same. **Not tried in the running app or on a real machine.**
- **Sketch constraints are checked by the Rust core.** When constraints are solved (horizontal, vertical, parallel, perpendicular, equal, length, angle, coincident, fixed, on a line, radius, concentric, equal radius, tangent, on a circle – also for arcs), the Rust core solves the same set a second time in the background with the same Newton steps and weights and compares the points; the count of remaining freedoms is compared too. The drawing gets the same result as before; a difference is only written to the console. Checked on every test run with 26 constraint sets (rectangles, circles and arcs, contradictions, invalid references, 12 random polygons) – all the same, down to the number of steps. **Not tried in the running app.**
- **Offsetting open lines is checked by the Rust core.** When open lines are offset, the Rust core works out the parallel line a second time in the background – inner corners meeting, outer corners pointed or rounded, loops cut away, tiny stubs removed and pieces on one line joined again – and compares. What is created is the same as before; a difference is only written to the console. Checked on every test run with 160 offsets (sharp turns, U turns, narrow bays, spirals, random lines, both sides) – all the same. **Not tried in the running app.**
- **Trimming is checked by the Rust core.** When a piece of a line is trimmed away, the Rust core finds the crossings a second time in the background (also where a contour crosses itself, not where open lines only touch at their ends), the piece around the click and what is left, and compares. The drawing changes the same as before; a difference is only written to the console. Checked on every test run with 45 clicks (lines and rectangles, circles, figure eights, contours that close on themselves, nearly parallel lines, long contours, random lines) – all the same. **Not tried in the running app.**
- **Living hinge, vent grid, ruler/protractor/clock face and mandala are checked by the Rust core.** When one of these is inserted, the Rust core makes the same pattern a second time in the background – cuts and slots of the hinge with its bend radii and warnings, the hole field with mounting holes and open area, ticks and labels of the scales, rings and motifs of the mandala from the same seed – and compares it with what the window made. What is inserted is the same as before; a difference is only written to the console. Checked on every test run with 106 patterns (every hinge pattern, every vent shape and pattern, all three scales, every mandala edge, centre and motif, odd seeds) – all the same. **Not tried in the running app.**
- **Photo with the V-bit: the G-code is checked by the Rust core.** When a photo V-carve job is loaded or saved, the Rust core samples the prepared picture the same way and makes the lines, depths and passes a second time in the background, and compares the G-code lines with the ones the window wrote, character for character. The job is the same as before; a difference is only written to the console. Checked on every test run with 24 jobs (gradients, discs, stripes with noise, all white, all black, lines at 0°, 30°, 45° and 90°, three V-bits) – all the same. **Not tried in the running app or on a real machine.**
- **Relief from a picture or from contours is checked by the Rust core.** When a relief goes to the 3D dialog, the Rust core builds the same height field a second time in the background – picture resampled, smoothed, black and white points, gamma, contrast and border; or contours inside/outside, distance field and edge profile – and the same triangle surface, and compares them bit for bit. The relief used is the same as before; a difference is only written to the console. Checked on every test run with 50 reliefs (gradients, discs, noise, flat pictures, rings with holes, stars, thin lines, every edge profile) plus the "ball cutter leaves detail" check – all the same. **Not tried in the running app.**
- **Box generator: every panel is checked by the Rust core.** When a box is inserted, the Rust core makes all panels a second time in the background – finger joints, slots and dividers, lids of every kind, drawers and shelves, the round box with its bend cuts and puzzle seam, polygon boxes, dice tower ramps, money holder and book, dogbones for the router and the kerf – and compares them with the panels the window made. What is inserted is the same as before; a difference is only written to the console. Checked on every test run with 121 boxes (all 26 types with inner sizes, kerf and dogbones, plus odd settings) – all the same. **Not tried in the running app.**
- **Laser test card: the whole card is checked by the Rust core.** When a test card is inserted, the Rust core lays out the card a second time in the background – power × speed grids for engraving and cutting, line interval, power wedge, threshold, scan offset, kerf slots with the test piece, text sizes, living hinge, air on/off, repeat, ruler and the focus ladder with its safety limits, which panels fit, how far they are scaled down, the header text – with every laser value on every field, and compares it with the card the window made. What is inserted is the same as before; a difference is only written to the console. Checked on every test run with 118 cards (every panel alone and left out, small and huge cards, odd values, German and English texts, 60 random cards) plus the helpers (steps, line wrapping, kerf slots, focus limits, packing) – all the same. **Not tried in the running app or on a laser.**
- **Snap points, Corner and Extend are checked by the Rust core.** When a corner is rounded or chamfered or a line is extended, the Rust core finds the corner, works out the new arc or chamfer (or the reason it does not fit) and the point the line runs to a second time in the background. While drawing, the snap points near the mouse (intersections, perpendicular, tangent and quadrant points on lines, circles and arcs) are worked out a second time as well, at most every two seconds. Everything is compared with what the window found; what is snapped or changed is the same as before, and a difference is only written to the console. Checked on every test run with 517 jobs (hand-made and random corners, too big or straight corners, open ends, rays onto lines, circles and arcs in both directions, touching and nested circles, tangents, neighbours of the same shape, the 400-piece limit) – all the same. **Not tried in the running app.**
- **Rotary axis with a 3D model: the paths are checked by the Rust core.** When a 3D model is milled all around on the rotary axis, the Rust core makes the roughing layers and the finishing lines or spiral from the same height fields a second time in the background and hangs them together in the same way; when it is milled from several sides, the Rust core turns the model for each side as well. Putting the model on the axis and the preview on the cylinder are compared too. Everything is compared bit for bit with what the window made; the paths and the G-code are the same as before, a difference is only written to the console. Checked on every test run with 96 model placements, 80 turns, 35 path jobs (bumps, grooves, noise, air only, deep slots, coarse and shifted fields with different step-downs, cores, step-overs and levels), 21 previews and 41 line thinnings – all the same. **Not tried in the running app or on a machine.**
- **X/Y probing is checked by the Rust core.** While an edge, a corner or a hole is probed, the window now notes every move it sends and every answer of the machine (it passes everything on unchanged). Afterwards the Rust core plays the same probing through with these answers and checks that it would have sent exactly the same short moves, status requests and cancels in the same order and found the same edge, corner or centre – or stopped with the same error. The Rust core moves nothing; what is measured and the zero that is set are the same as before, and a difference is only written to the console. Checked on every test run with 48 runs on a simulated machine (all edges and corners, holes, nothing found, contact on the way, Stop at many moments, connection lost, alarm, noise pulses, a slow link, a stuck probe, refused or failing moves and reports, a machine that never stops) plus the small helpers – all the same. **Not tried in the running app or on a machine.**
- **Simulation with the rotary axis is checked by the Rust core.** When the simulation shows work on the rotary axis, the Rust core wraps the moves around the part a second time in the background – split into pieces of at most 2°, with the depth of every move, the faces of square and polygon stock, the cone, the axis along Y, the reversed direction and the roller scale, and the raster for the material removal – and compares it bit for bit with what the window shows (up to a million pieces). What you see is the same as before; a difference is only written to the console. The shapes of the stock (faces, perimeter, radii, cone, cross-section) are worked out in Rust as well. Checked on every test run with 379 wrapped programs (drawings, A-axis programs, indexing, many small turns, angles just beside a face, moves with the spindle off, empty and rapid-only programs on round, square, rectangular, polygon and cone stock) – all the same. **Not tried in the running app.**
- **Mirroring and turning shapes is checked by the Rust core.** When the selection is mirrored or turned by 90°, the Rust core makes the same change to the same shapes in the background – lines, polylines with curve nodes, text on a path, rectangles, circles, arcs and pictures, including the cut direction – and works out the bounds, outlines, areas and click distances of the selection, and compares everything with what the window did. The shapes are changed as before; a difference is only written to the console. This is the base for moving more shape work into Rust. Checked on every test run with 16 changes (move, mirror, scale, turn, shear, convert) on 66 shapes of every kind plus bounds, outlines, distances, areas and the rectangle, ellipse and polygon makers – all the same. **Not tried in the running app.**
- **Linked copies are checked by the Rust core.** After every change to a drawing with linked copies (series parts), when a bed or side comes on screen, when a project is opened and when a generator is run again, the Rust core keeps the copies and originals in step a second time in the background – which change is a free move of a copy and which is not allowed, the original's own frame, rebuilding the copies from their original, copies whose original is gone – and compares the shapes field by field (in the same order) and the counts with what the window did. The copies are built as before; a difference is only written to the console. Checked on every test run with 90 recorded edits (move, turn, mirror, corner and setting changes on originals and copies, scaling, deleting the original, copies on another bed), 30 refreshes, 3 generator runs, cleaning a project file and the stamps – all the same. **Not tried in the running app.**
- **Re-importing a drawing is checked by the Rust core.** When a changed drawing is read again, the Rust core makes the whole plan a second time in the background – where each placed part lies (from the origin records or by laying the drawing over it), whether the drawing was moved in the file or the unit changed, and for every shape whether it is the same, changed, new, gone, edited in CNC Craft or unclear – and compares it with the plan the window shows. What you choose and what is applied is the same as before; a difference is only written to the console. Checked on every test run with 79 plans (projects with and without records, parts laid out several times, turned and mirrored, edited in CNC Craft, against files with moved, larger, removed and new holes, a moved or turned drawing, another unit, another layer, renumbered handles, symmetric hole patterns) and all 51 plans of the re-import tests, plus the origin records – all the same. **Not tried in the running app.**
- **Lathe simulation is checked by the Rust core.** When the lathe view shows a program, the Rust core plays it through a second time in the background – the material after every move (outside shape and bore, also when jumping back and forth), the warnings for rapids into the part, the turned part as 3D meshes (whole and cut open) and the path lines – and compares it bit for bit with what the window shows. What you see is the same as before; a difference is only written to the console. Checked on every test run with 26 programs (from the lathe planner in every X mode, foreign programs with rapids through the part and drilling, more than 100 warnings, grazing rapids, an empty one, thin stock) – all the same. **Not tried in the running app.**
- **Live material removal in the simulation is checked by the Rust core.** When the simulation has carved the program from the start to the end, the Rust core carves it a second time in the background – the height of every cell (mill with every tool shape), the laser dose and plasma cut, the rotary axis on round, square, polygon and cone stock, and the warnings for rapids or a stopped spindle in the material and for the shank or holder touching – and compares it bit for bit with what the window shows. What you see is the same as before; a difference is only written to the console. Checked on every test run with 40 carves (pockets with eight tool shapes, partial carves, plates, rapids in the material, deep cuts and cuts through the bottom, tool changes, laser with power, speed and acceleration, plasma, rotary) – all the same. **Not tried in the running app.**
- **Combining shapes is checked by the Rust core.** Almost every generator (gears, joints, shelves, dividers, birdhouses, landscapes, stencil bridges, ornaments …) joins, cuts and overlaps shapes with the polygon-clipping library. The Rust core now has a twin of this library that works step by step the same way. In the app, at most one of these calculations every 3 seconds is done a second time in the background and compared point for point; the generators still use the result of the library, so what you get is the same as before, and a difference is only written to the console. Checked on every test run with 1007 calculations (random shapes, overlapping edges and corners on a grid, nearly the same points, straight edges crossing slanted ones, edges ending on other edges, holes, empty and broken input, and the real calculations of seven generators) and 500 tests of the exact side-of-line check – all the same, errors included. **Not tried in the running app.**
- **Gear generator is checked by the Rust core.** When gears, racks, belt pulleys or chain sprockets are placed, the Rust core makes the same parts a second time in the background – tooth outline, bore (round, key, D shaft), lightening holes, mating gear or pinion, flanges, and the smallest tooth gap for the cutter warning – and compares them with what the window placed. What is placed is the same as before; a difference is only written to the console. Checked on every test run with 51 settings (every bore, profile shift, pointed teeth, racks with pinion, four belt profiles, ten chains, wrong input) – all the same. **Not tried in the running app.**
- **Wood joints are checked by the Rust core.** When box joints or dovetails are placed, the Rust core makes both parts a second time in the background – fingers and slots, dogbones or T-bones in the inside corners, dovetails with rounded corners, the clearance, and the warnings – and compares them with what the window placed. What is placed is the same as before; a difference is only written to the console. Checked on every test run with 33 settings (three corner reliefs, mill and laser, with and without clearance, even counts, tools too big, dovetails at four angles, narrow and wide) and 37 checks of the parts they are made of (areas with holes made larger and smaller, dogbones and T-bones, flat, sharp and V-shaped inside corners of outlines and holes) – all the same. **Not tried in the running app.**
- **Shelf and divider generators are checked by the Rust core.** When a slot-together shelf or a box divider is placed, the Rust core makes the whole result a second time in the background – sides and boards with cross slots and feet, long and cross strips with frame and base, own compartment sizes, kerf, dogbones, errors and warnings – and compares it with what the window placed. What is placed is the same as before; a difference is only written to the console. Checked on every test run with 18 shelves and 35 dividers – all the same. **Not tried in the running app.**
- **Stencil bridges are checked by the Rust core.** When bridges are added to a stencil, the Rust core works out a second time in the background which contours are cut-outs and which pieces would fall out, the shortest direction for each bridge, the strips and the new cut contours, and compares them with what the window made. What is made is the same as before; a difference is only written to the console. Checked on every test run with 36 stencils (letters like O, B and 8, frames with several pieces, pieces in a row and in each other's way, C-shaped pieces, one to four bridges, fixed angles, bridges too thin or too wide, a bridge exactly through a corner, a piece touching its cut-out, V-shaped pieces a bridge misses) – all the same. **Not tried in the running app.**
- **Ornament generator is checked by the Rust core.** When an ornament is placed, the Rust core makes it a second time in the background from the same settings and the same traced name – every shape (also season shapes and an own shape), hole or ring, toppers, border line, cut-out motifs, the name engraved, cut out, in a band, as lines or as its own part, upright, and two layers with a landscape or only the frame – and compares it with what the window placed. With one layer every point must be the same. With two layers the round outline is shrunk and simplified, and a sine that differs in its very last digit can keep other points there (by up to about 0.1 mm); these are compared by parts, rings, size and area. What is placed is the same as before; a difference is only written to the console. Checked on every test run with 74 ornaments, plus the shared building blocks (joining and growing areas, score lines, season shapes and landscapes with 125 calls) – all the same. **Not tried in the running app.**
- **3D slot ornaments are checked by the Rust core.** When the two pieces of a slot-together ornament are placed, the Rust core makes them a second time in the background – outline, slot from the top and from the bottom, hanger, cut-out motifs away from the slot and the hole, border line – and compares them point for point with what the window placed. Checked on every test run with 28 ornaments (every shape, four motif kinds, border, ring, no hanger, thick and tiny) – all the same. **Not tried in the running app.**
- **Letter toppers are checked by the Rust core.** When letter toppers are placed, the Rust core makes them a second time in the background from the same settings and traced letters – frame shape and edge, stick, hole or garland, the letter sized to reach into the ring, thickening, single-line fonts, loose parts – and compares them with what the window placed: square and hexagon frames point for point, round frames by parts, size and area (see the ornament entry for why). Checked on every test run with 42 settings – all the same. **Not tried in the running app.**
- **Small parts are checked by the Rust core.** When a label, key chain or photo frame is placed, the Rust core makes the parts, text boxes and warnings a second time in the background and compares them point for point with what the window placed. Checked on every test run with 28 settings – all the same. **Not tried in the running app.**
- **Puzzle generator is checked by the Rust core.** When a puzzle is placed, the Rust core makes the outline and all cut lines a second time in the background (same random knobs from the same seed) and compares them point for point with what the window placed. Checked on every test run with 16 puzzles (every outline, 1 to 108 pieces, small and big knobs, no and full irregularity) – all the same. **Not tried in the running app.**
- **Word tile ornaments are checked by the Rust core.** When a word tile ornament is placed, the Rust core reads the words, lays them out like a crossword (best of 40 tries, or the chosen random layout) and makes the base plate, frame with footer, text box and tiles a second time in the background, and compares everything point for point with what the window placed. Checked on every test run with 20 cases (round and square, names that do not cross, hearts, digits, small and big plates) – all the same. **Not tried in the running app.**
- **Fold boxes are checked by the Rust core.** When a fold box is placed, the Rust core makes the outline, slots, window and hole, fold lines and perforation, panels, flaps, locks, sizes, errors and warnings a second time in the background and compares them point for point with what the window placed. Checked on every test run with 41 boxes (both styles, inner and outer sizes, locks, windows and holes too big, long and short flaps, too thick or too small, loose fit, one or two seam locks) – all the same. **Not tried in the running app.**
- **Shadow boxes are checked by the Rust core.** When a shadow box is placed, the Rust core makes all layers with their landscapes, the base plate with its sky, bow and cable hole, the text in front or at the back and the stand a second time in the background from the same settings and traced text, and compares them with what the window placed (parts, rings and areas; tabs, slots and sizes exactly). Checked on every test run with 24 boxes (every outline, six themes, cut and engraved sky, text in front on one or two lines and at the back, one to five layers) – all the same, even point for point. **Not tried in the running app.**
- **The material plate is checked by the Rust core.** When a job marks the used area of the plate, the Rust core reads the same G-code a second time in the background, stamps the cuts with the cut width, adds the parts that fell out and compares the plate with the window; when shapes are moved to a free spot, it searches the same spot and compares it. Very large G-code (more than 500,000 lines) is not sent along, so the window does not stall. What is saved or moved is the same as before; a difference is only written to the console. The calculation moved unchanged into its own file (stockCore.ts) so the tests can run it. Checked on every test run with 13 plate markings (mill below and above the surface, laser, plasma arcs, stopped jobs, parts that fell out, islands, cuts outside the plate, a plate not at 0/0) and 10 free-spot searches (used area, other shapes, an L-shaped part, no room) – all the same. **Not tried in the running app.**
- **Dogbones and the material thickness change are checked by the Rust core.** When dogbones or T-bones are added, or slots, tabs and holes are changed to another material thickness, the Rust core does the same a second time in the background and compares every changed contour, the marks and the counts with the window; for the thickness also the suggested drawn thickness. What is applied is the same as before; a difference is only written to the console. The calculations moved unchanged into their own files (dogboneCore.ts, thicknessCore.ts) so the tests can run them. Checked on every test run with 23 dogbone cases (holes, pockets, islands, outlines, T-bones on the longer or shorter edge, angle and edge limits, tiny and too big cutters, spikes, nearly double points) and 26 thickness cases (wider, narrower, only slots, tabs or holes, slanted, leaning and shallow slots, a slot next to a corner with just too little or just enough room, scaled, kerf) – all the same. **Not tried in the running app.**
- **Path tools are checked by the Rust core.** Remove duplicates, Simplify, Perforate, Copies along a path, Join, Explode, Stretch, Close vectors and the automatic joining of open lines for outside/inside/pocket are done a second time by the Rust core in the background, and the window compares the result (pieces, points, which shapes go away or are joined). What goes into the drawing is the same as before; a difference is only written to the console. Checked on every test run with 100 cases (shapes drawn the other way or from another start, within and beyond the tolerance, lines on and over edges, just past an edge or across small gaps, zigzag and cut corners, noisy circles, corners, thin slivers, open and closed perforation, spots on double points, small gaps kept or closed, the nearest end, three lines in one point, boxes drawn the other way) – all the same. Tried in the browser preview (without Rust): the tools work as before; Stretch only by the tests. **Not tried in the running app.**
- **Text on a path and arrays are checked by the Rust core.** When text is put on a path or shapes are copied in a grid or around a centre, the Rust core places the letters or copies a second time in the background and the window compares every point, the text and path length and the overflow warning. What goes into the drawing is the same as before; a difference is only written to the console. Checked on every test run with 45 cases (lines drawn either way, flipped, centred, at the end, above and below the baseline, over the end of straight and bent lines, double points at the start and end, round letters, circles both ways and too small, a flat top edge from every corner, a letter as long as the path, spaces, negative spacing, grids by gap and pitch, full and part circles both ways) – all the same. Tried in the browser preview (without Rust): grid, circle and text on a path work as before. **Not tried in the running app.**
- **Font fit, cutter load and job cost are checked by the Rust core.** The Rust core does a second time in the background: how big a cutter fits the letters of a font (font tester, the first three fonts measured – a long list would keep it busy), the load on the cutter when a tool is saved, and the cost and price when the cost window closes. The window compares; what is shown is the same as before. The cost calculation moved unchanged into its own file (costCore.ts) so the tests can run it. Checked on every test run with 44 cases (bars, rings, strokes, one pixel, empty and full masks, all metals, wood, just over and under each warning, faster than the spindle's top speed, missing values, quantity tiers in any order, rounding of the quantity) – all the same. Tried in the browser preview (without Rust): the three windows work as before. **Not tried in the running app.**
- **Camera alignment is checked by the Rust core.** When the camera alignment is saved, the Rust core works out the perspective from the four points a second time and checks the four corners the same way; when the alignment crosses are burnt, it writes their positions and G-code again. The window compares; what is saved and burnt is the same as before. Checked on every test run with 24 cases (camera straight above and at an angle, clicks in another order or crossed, three on a line, all in one point or almost on a line, tiny, big and overflowing numbers, power under 1 % and over 100 %, lens with barrel and pincushion) – all the same. **Not tried in the running app, and not with a camera.**
- **Material detection is checked by the Rust core.** After *Detect material* (camera), the Rust core looks at the same picture (and the picture of the empty bed) a second time in the background and the window compares the plate, the holes, the four corners, the share of the picture and the threshold. What is shown and taken over is the same as before. The pictures go to the Rust core as raw bytes. Checked on every test run with 22 pictures (plate straight and turned, with big and small holes, brighter light, fine scale, low and high sensitivity and beyond the limits, without the empty bed for bright and dark plates, noisy pictures, a transparent border on either picture, a plate at the edge and over it, two plates of the same size, half bright and half dark, nothing on the bed, pictures of different size) – all the same. **Not tried in the running app, and not with a camera.**
- **STL feature recognition is checked by the Rust core.** When an STL/3MF/OBJ/STEP model is inserted as outline, holes and pockets, the Rust core (which already reads and cuts the model) finds them a second time in the background and the window compares kind, depth and every point. What is inserted is the same as before. Checked on every test run with 8 models (plain plate, through hole, pockets of two depths, a hole only from below, a stepped outline, another view, a single flat triangle) – all the same. **Not tried in the running app.**
- **The 3D body is checked by the Rust core.** When milling shapes are made from a 3D body (Extrude), the Rust core works out the slabs of the body (with chamfers and rounds), its volume, its top and the milling plan a second time in the background, and the window compares them. What is shown and milled is the same as before. Checked on every test run with 25 bodies (plate, pocket, through hole, steps in another order, a raised boss, an island in a pocket, two pocket depths, a hollow under material, chamfers and rounds on top, a chamfered or rounded hole, near the edge or reaching over the surface, a chamfer lower than the top or almost as tall as the plate, a region with a hole, equal plates stacked, a first step above the bottom, a triangle, nothing) – all the same. Tried in the browser preview (without Rust): making milling shapes from a body works as before. **Not tried in the running app.**
- **Typed values, the command line and small shapes are checked by the Rust core.** After Enter in the command line (commands, points, lengths with units, sums, angles), when a star, slot, ring or arc with centre is made, when the drawing is compared with the stock before G-code (outlines over the edge, deepest Z), for *Convert to image* and for the router dial when a tool is saved, the Rust core works the same out a second time in the background and the window compares. Nothing changes in what is drawn or milled. Checked on every test run with 297 cases (sums, commas, units mm/cm/in/inch/", mixed fractions, ° and deg, command words with _ and capitals, absolute, relative and polar points, locked lengths and angles, odd star values, slots drawn backwards, rings with too thick walls, arcs both ways and snapped, comments and G53/G38/G91 in the G-code, limited picture sizes, own dial tables, and limit cases from a fault check: inputs just over 200 characters, sums too big, three values with two separators, two decimal-comma values with a space between, outlines 0.03 mm over the stock edge, G91.1, G10, `Z-.5`, a comment inside a G word, a picture exactly at the size limit, dial values out of range, twice the same or just under the lowest step) – all the same. Tried in the browser preview (without Rust): drawing a rectangle from the command line works as before. **Not tried in the running app.**
- **Splitting into pieces is checked by the Rust core.** When pieces are made from a large part (*Split into pieces*), the Rust core – which already laid out the seams – now also cuts the whole drawing into the pieces a second time in the background: the outlines of the pieces, which shapes stay whole and which are cut at a seam (pockets, contours, engraving lines, facing, fluted lines), the islands of pockets, images for the laser, the room each piece needs and all messages. The window compares; the pieces made are the same as before. Checked on every test run with 29 drawings (one seam and grids up to 3 × 3, puzzle, finger and butt joints, a seam through a hole, a pocket with an island, lines and rings over the seam, facing, drills and chamfers on a seam, a fluted line, tools from the shape, a disc, pieces that do not fit, seams outside or too close, no outline, laser with engraving, fill, straight, turned and skewed images, plasma, and limit cases from a fault check: a contour a little less deep than the part, a counterbore or drill just next to a seam, a pocket 0.01 mm over a seam, a line between the knobs or along the seam, a pocket only near a piece, a piece inside an island) – all the same. Tried in the browser preview (without Rust): splitting works as before. **Not tried in the running app.**
- **3D-print bodies (STL) are checked by the Rust core.** When an STL is saved (*Export → STL for 3D printing* or from the 3D body), the Rust core builds the same triangles a second time in the background and the window compares them. The polygon triangulation the window uses (earcut, ISC licence) was carried over to Rust line by line for this. What is saved is the same as before. Checked on every test run with 14 bodies (plates with one or many holes, a star with many corners, a disc with a star-shaped hole, recesses and raises, overlapping recesses, a recess deeper than the body, points on a line and a spike, holes touching each other, a 3D body with a pocket and chamfer) – all the same. **Not tried in the running app.**
- **The setup sheet is checked by the Rust core.** When the setup sheet is opened, the Rust core reads the same G-code a second time – the operations from the `(--- Name ---)` comments with their deepest Z and fastest feed, tool changes and pauses (M6, M0, M1) with their notes, inch and mm – and finds where X0 Y0 lies on the part; the window compares. The sheet itself is still made by the window. Checked on every test run with 19 jobs (marks, tool changes, inch programs, no marks, comments and semicolons, odd words such as `Z-.5`, `F.5` or `Z - 2`, rapids only, unclosed comments, umlauts, every corner and the centre, just outside the tolerance) – all the same. **Not tried in the running app.**
- **Editing a generator run again is checked by the Rust core.** When a generator inserts its parts, the Rust core tags them a second time (settings cleaned, role, point count and length, reference points); when *Edit with the generator* is opened, it checks again how much the run was changed by hand (parts missing, doubled, edited, moved one by one, regrouped, or the whole run turned); and on *OK* it carries the settings over to the new parts, puts them in the place of the old ones (turned like the run) and tags them. The run id is random in the window and is handed to Rust. The window compares; what is used is still the window's result. Checked on every test run with 33 jobs (odd, too big and broken settings, images, untouched, moved, turned and edited runs, broken tags, same and different structure, roles that disagree, image engraving settings, no settings, and limit cases from a fault check: settings just over and just under the size limit, a small run turned, one part moved by half a millimetre, a point nudged by 0.15 mm, a reference point edited, roles that disagree with a first value different from the new parts) – all the same. **Not tried in the running app.**
- **The height map is checked by the Rust core – after the job.** With a height map switched on, the window moves every Z of the job by the measured height, splits long moves and arcs into short pieces and refuses what it cannot do safely (G20, G92/G10, probing, drilling cycles, rotary axes, G91, other planes, broken arcs). The Rust core now works out the same a second time – but never while the job runs or is paused: the comparison waits until the machine is done, and only for programs up to 20 000 lines. What is sent is always what the window worked out; Rust sends nothing to the machine. Checked on every test run with 108 cases on six height maps (a typical job, comments and semicolons, `$` lines, unknown start position, arcs with I/J and R, full circles, large arcs, helices, G53/G28/G30, G80, several G words, extra words like F, S, M, T, odd numbers, moves outside the map, a long line, huge numbers, every refusal, random programs, and limit cases from a fault check: a comment between digits, a line end after a semicolon, an arc 0.015 mm off its circle) – all the same. **Not tried in the running app or on a machine.**
- **Resuming a job is checked by the Rust core.** In the *Resume job* window the Rust core reads the G-code before the chosen line a second time (units, G90/G91, plane, coordinate system, feed mode, spindle or laser, coolant, position, tool notes) and builds the same preamble – Z to the safe height first, spindle with spin-up time, coolant, XY, slowly down to depth, feed; laser off until the first cutting line; plasma only where the torch is off – and the window compares, 0.8 s after the line was chosen and only for jobs up to 50 000 lines. The jump marks `(--- Name ---)` are read again when a job is loaded. The job is always started with the window's preamble; Rust sends nothing. Checked on every test run with 514 cases (every start line of a mill, laser and plasma job and of a job with odd words, in all four machine types and with and without an active coordinate system, every refusal, marks with Windows line ends, unclosed comments, long and non-ASCII labels, and limit cases from a fault check: G10 before the start line, G2.5, G19, G21 after G20, G94 after G93, a start line with only the A axis, the safe height after a Z without a number) – all the same. **Not tried in the running app or on a machine.**
- **Zeroing at the camera crosshair is checked by the Rust core.** When the camera zero window opens, when the head drives to the crosshair and when the offset is measured, the Rust core works out the same a second time in the background: the drive plan (Z only up and at most to the top, the jog commands, the target to check the arrival, axes that would leave the bed), the `G10 L20 P0` command without a move, the highest Z from `$22`/`$23`/`$27` and the measured offset. The window compares after it has planned and does not wait for the answer; what is driven and sent is always the window's plan. The other calculations of the camera (offset fields, arrival, crosshair in the turned and mirrored picture, shortening a jog step at the bed edge) have the same twin, checked by the tests. Checked on every test run with 669 calls (with limit cases from a fault check: a target 0.5 mm over the bed edge, exactly 0.02 mm off the target, `$22=2`) – all the same. **Not tried in the running app or on a machine.**
- **Gamepad and hold-to-jog are checked by the Rust core – after the drive.** The Rust core knows the same rules as the window: cleaning the gamepad and jog settings, button mapping without double use, dead zone, speed and machine limits, the short `$J=` steps inside the bed and the travel, when to drive, stop or repeat the jog cancel, and what a button press does. While the machine is driven, nothing goes to Rust: the window only notes at most one calculation of each kind every 2 seconds (at most 40) and compares them when nothing drives any more. Releasing, jog cancel (0x85) and stop never touch this. The steps sent are always the window's. Checked on every test run with 796 calls (broken settings, every button case, sticks around the dead zone, diagonal speed, every speed level, caps of the machine, steps at and beyond the bed edge and the travel, every blocking reason, every button in every machine state, cancel repeats at their time limits, arrow commands, and limit cases from a fault check: two axes over their cap, alarm during a job, a start exactly 150 ms after a cancel, step ends with many decimals) – all the same. **Not tried in the running app, with a gamepad or on a machine.**
- **Splitting a part for laser and plasma is checked by the Rust core.** When pieces are worked out on a laser or plasma machine, the Rust core picks the cutting layers a second time (chosen by hand, otherwise the strongest layer with a line on a closed shape), gives every shape the same values for splitting (cut, fill, line, kerf, and the margin for the lead-in, the detour around cut parts and the engraving overrun) and builds the same fingerprint that tells when the pieces no longer match the original. The window compares at most every 2 seconds; splitting uses the window's values. Checked on every test run with 25 jobs (layers for cutting, engraving and both, an active layer as fallback, an unknown layer, keep-out zones, open lines, images with and without overrun, kerf and scan offsets, chosen and unknown cutting layers, equal strength, plasma cuts inside, outside and on the line, an unknown cut, negative values) – all the same. **Not tried in the running app.**
- **Nesting is checked by the Rust core.** The window still draws every part as a grid on its canvas (that cannot be redrawn pixel for pixel elsewhere), but the rest is now worked out a second time by the Rust core: which shapes form one part (groups stay together, a loose shape inside a closed outline belongs to the part around it, copies lying on top of each other do not), shapes that stay and the used area of the plate or the outside of an own outline entered (and made thicker by the clearance), every part – biggest first – put on the lowest, then leftmost free spot (copies share their last spot, like in the window), the best turn chosen, and the finished block pushed to the middle if it touches nothing. The window sends the grids along and compares the order, places, turns and moves; what is used is the window's result. Large jobs are not sent again. Checked on every test run with 40 nestings (every start corner and direction, turns of 90°, 45° and auto, copies, no gap, big gap and margin, more parts than fit, a part in a hole, a loose shape in a hole, copies on top of each other, an open outline, shapes that stay, inside a remnant outline, lines and an image, a used plate) – all the same. Tried in the browser preview (without Rust): nesting works as before. **Not tried in the running app.**
- **Small rules are checked by the Rust core.** The Rust core knows the same small decisions as the window and checks them afterwards: what *Stop* does when no job runs (feed hold then reset, reset, jog cancel or nothing) – noted only after the stop was sent –, M3/M4 swapped for a spindle wired the wrong way round, the `G10 L20` command of *Start job here*, M0/M1 lines of the simulation, *Select same size*, the torch firings of a plasma job, the start values of a laser material preset for the own laser, the pocket and the mirrored plug of an *Inlay*, the active coordinate system read from `$G`, a G54–G59 or M2/M30 in a line typed by hand, and the cleaned workshop sync data and library order. The window decides and acts itself; it notes at most one call of each kind every 2 seconds and lets Rust work it out later, never while a job runs. The simulation stops (next halt, line forward and back, time with the feed dial) have the same twin, checked by the tests. Checked on every test run with 2048 calls (with limit cases from a fault check: an S without a number before S0, a start before the first line) – all the same. **Not tried in the running app or on a machine.**
- **Typed lengths in inch mode are checked by the Rust core.** When a field is read in inch mode, the Rust core turns the typed text into millimetres a second time (point or comma, fractions like `1 1/2`, units after the number: mm, cm, in, inch, zoll, `"`, `″`, `''`) and the window compares, at most once a second. The rest of the number writing (lengths, diameters, feeds, inch steps of the arrow keys, `$13`, jog buttons after switching the unit, mm numbers in messages) has the same Rust twin, checked by the tests. What the fields use is still the window's value. Checked on every test run with 618 calls – all the same. **Not tried in the running app.**
- **Re-importing a drawing is checked by the Rust core when it is carried out.** The Rust core already made the re-import plan a second time; now it also carries the plan out the same way when *Apply* is clicked – geometry from the file into the shapes (tabs and start point move along), removed shapes and their linked copies, new shapes at their place in the order of the file with group, frame and origin record of their part (also into every linked copy), and the linked copies following their originals. New ids are random in the window, so the window hands Rust the ids it used, in order. The window compares lists, changed lists, selected shapes and counts; what is applied is still the window's result. Checked on every test run with 305 runs (the projects of the plan test with default choices, everything, parts and single entries left out, unclear shapes taken, removed or given a choice that is not offered, tabs, start points and dimension bindings on changed shapes, projects with two sets of linked copies and copy frames, files with a whole new part, and limit cases from a fault check: depth from the file, depth only on a changed shape, a file shape chosen that was not offered, an open line with a start point, a new shape next to a part in two groups, linked copies with a stale stamp) – all the same. **Not tried in the running app.**
- **The laser material test grid is checked by the Rust core.** When a material test grid is inserted, the Rust core – which already knew the grid of the laser test card and now also the single-line font – builds the cells with their power, speed and line interval and all label lines a second time, and the window compares. What is inserted is the same as before. Checked on every test run with 12 grids (fill and line, speed or line-interval rows, small cells with turned labels, big and tiny text, no labels, one cell, the biggest 30 × 30 grid, falling values, odd steps) – all the same. **Not tried in the running app.**
- **Laser layers and plasma cuts are checked by the Rust core.** When the lists are loaded, the Rust core cleans the stored layers and cuts a second time (colours, modes, power, speed, passes, fill, Z per pass, plasma heights and times, sync fields), and while laser G-code is made it works out the layer values of shapes with their own settings (material test grid, laser test card: power, speed, line interval, air, order, offset, focus height and the block name in the G-code) – at most once a second. The window compares; the values used are still the window's. Checked on every test run with 29 jobs (good and broken lists, values over their limits and as text, odd colours and ids, own values of every kind for a line and a fill layer, also as text, out of range or not an object, an unknown layer) – all the same. **Not tried in the running app.**
- **Cutting values are checked by the Rust core.** The Rust core now works out the cutting values a second time and the window compares: the tool list and the material list (with own and changed materials) when they are loaded, the saved mill profiles when they are loaded or imported, the calculator in the tool editor and when a material is applied to shapes (speed, feed, plunge, step-down and chip load from tool, material and machine stiffness), applying a profile (machine and tool limits) and the values of each shape when the G-code is made (at most one comparison per second). The values used are still the window's. Checked on every test run with 108 jobs (every tool kind in four materials, a V-bit with a wide tip, tools under 0.2 mm, a reamer with a high minimum speed, feed under 10 mm/min, a missing number of flutes, HSS, tiny and huge tools, speed and feed limits, every machine stiffness, own materials, broken and odd stored entries, too many profiles, values over the limits, cut values for another tool or another diameter) – all the same. **Not tried in the running app.**
- **grblHAL setting descriptions are checked by the Rust core.** When the *$$* page asks a grblHAL board for its groups, settings and descriptions (`$EG`, `$ES`, `$ESG`), the window keeps every line that came in, and afterwards the Rust core reads the same lines a second time – groups, kinds, choice texts, limits, restart flags and descriptions over several lines – and the window compares. What the page shows is still what the window read. Checked on every test run with 18 replies (a full board, choice texts only for the kinds that have them, line breaks inside a line, status lines between, Windows line ends, a description cut by a new entry, over 40 continuation lines, quotes inside, odd and broken setting lines, the same setting twice, a description before its setting, long and non-ASCII texts, over 2000 settings) – all the same. **Not tried with a real board.**
- **Fusion 360 tool libraries are checked by the Rust core.** When a Fusion 360 library (`.tools` / `.json`) is read, the Rust core reads the same list a second time – kind, sizes in mm (also from inch libraries), flutes, pitch, neck of single-tooth thread mills, the cutting values that fit the chosen material, the note and the coating from the name – and the window compares. The tools taken over are still the window's. Checked on every test run with 29 libraries (every tool kind, a library without sizes, kinds that only start like a known one, a single-tooth thread mill with a neck wider than the tool, an *FR-4* preset, all 13 materials, inch libraries, holders and probes, odd values such as numbers, lists and objects where text is expected, missing or broken presets, long notes, coatings in names) – all the same. **Not tried in the running app.**
- **Fixed clamping places are checked by the Rust core.** When the list of places is loaded or saved, the Rust core cleans the entries a second time (names, coordinates, corner, coordinate system, vise jaws, doubles, at most 40); while the place panel is shown it works out the stock corners, the zero point, the text of the `G10 L20` command, how far the current zero is off, the vise jaws and why zeroing is blocked. The window compares; what is sent to the machine is still only what the window writes, and the comparison waits for nothing. Checked on every test run with 45 jobs (13 lists with broken, doubled and too many entries, names with control characters and spaces, coordinates and jaw values at and over their limits; 32 calculations for every corner, stop and vise in both clamp directions, a zero just inside, exactly at and just outside 0.02 mm, command values rounding at half a thousandth and every blocking reason) – all the same. **Not tried in the running app.**
- **The single-line font is checked by the Rust core.** Text in *Relief SingleLine* (one stroke per line, for engraving – text tool, material test grid, node editor) is turned into lines a second time in the background by the Rust core, which reads the same font file itself (characters, widths, kerning pairs, `&#x…;` characters); the window compares, at most once every 2 seconds. What is drawn is the same as before. Checked on every test run with 23 texts (kerning pairs, several lines left, centred and right, Windows line ends, italic, letter spacing up and down, also with spaces, a tab and centred, tiny and huge, accents and signs, all printable ASCII, unknown characters, tabs and other spaces, empty text) – all the same; the window's own font reading was checked once against the browser for the same 20 texts. **Not tried in the running app.**
- **The node editor is checked by the Rust core.** When *To the bed* is clicked in the node editor, the Rust core works out the whole graph a second time in the background: the order of the nodes, what arrives at each input, number inputs that replace a setting, and 39 node types itself (from the bed, text in the single-line font, shape library, gear with its hints, dogbones, rectangle, circle, polygon, star, number, maths, move/turn/scale, place, offset, fillet, array, merge, layer, copies in a circle, copies on a path, perforate, simplify, frame, filter, measure, mandala, puzzle, vent, living hinge, boolean, tiles, pattern fill, the six image nodes – remove background, curve, adjust, engrave, image size, mask – and the output). Nodes Rust does not do (text in outline fonts – the window paints it on a canvas –, nesting, and *From the bed* with *live*) are sent along as the finished result of the window; for the shape library the window sends the outline text of the chosen shape. The window compares every node it shares with Rust – outlines, kind, depth, laser layer, tool, bed number and shift, groups and hints, and for images the corners and every image setting (not the picture itself); what goes on the bed is the same as before. Checked on every test run with 254 graphs (every node type with its limits, single-line text with two lines, letter spacing, only spaces and a number as text, every shape of the library, gears with undercut, holes, holes without room and a bore too big, dogbones and T-bones on holes, pockets with islands and edges too short: radius too big, text values, division by zero, too many copies, holes or hinge lines, open lines into an offset, a path of two points, a layer that does not exist, every mandala edge, centre and motif, every puzzle, vent and hinge shape, boolean with one input, holes and no overlap, tiles with groups, open lines and an empty tile between, pattern with brick, clip, a hole in the area and a motif bigger than the area, images turned, flat, with three corners, without settings and without an image, a mask from open lines, a node that fails, a loop in the links, links to missing nodes, a number on a shapes input, a node list in the wrong order, and mixed graphs with text, gear and Rust nodes) – all the same. **Not tried in the running app.**
- **Curves, distributing, print & cut, line lengths and parts are checked by the Rust core.** After a curve is drawn (Draw curve) or a node is dragged (Edit points), the Rust core turns the nodes into points a second time in the background; Distribute evenly, Print & Cut, the slanted plate alignment (plasma) Dimension line (which straight piece, its new length, the side of the dimension) and finding the parts (outline, holes and engraving on it become one group – after an import and with Split into parts) are worked out again too. The window compares; the drawing is the same as before. The curve calculation moved unchanged into its own file (bezierCore.ts) so the tests can run it. Checked on every test run with 62 cases (plates with holes, islands in holes, engraving and loose lines, text, straight and round nodes, a circle from four nodes, tiny and huge curves, a handle on its node, one and two nodes, unsorted, overlapping and equal parts, marks picked in any order, turned past 180°, length off, marks too close, plates turned a little and too much, rectangles both ways and across the seam, open lines from either end, points on a straight piece, nearly straight bends) – all the same. Tried in the browser preview (without Rust): curves, distributing, Print & Cut, line lengths and Split into parts work as before; the plate alignment only by the tests. **Not tried in the running app.**
- **The G-code check is done by the Rust core too.** The safety net that reads the finished G-code before *To machine* (and a loaded G-code file) is run a second time by the Rust core in the background, and the window compares every warning (rule, line, text). The warnings shown are the same as before; a difference is only written to the console. Programs over 8 million characters are not sent again. Checked on every test run with 564 cases: every program of the G-code check test and of the simulation test with mill, laser, plasma and lathe, plus programs by hand for every rule (inch, relative, several G words, exponents, lower case, comments, a return before the line end, broken values, umlauts, long lines, after the end, off the bed, drilling in steps, laser raster with S0 overscan, more than 200 warnings, and limit cases found with a fault check: a line exactly at the limit, a second X, G28 with coordinates, a hair below the surface or off the bed, a shallow pass after a deep one, a byte order mark, ſ and ß, exponents without digits) – all the same. **Not tried in the running app.**
- **Barcodes are checked by the Rust core.** Code 128 and EAN-13 bars are worked out a second time by the Rust core in the background (QR codes already were), and the window compares them. What is inserted is the same as before. Checked on every test run with 33 texts (letters, digit runs of every length, all signs, 60 and 61 characters, umlauts, EAN with and without check digit, spaces and dashes, wrong check digit, Arabic digits) – all the same. Tried in the browser preview (without Rust). **Not tried in the running app.**
- **The seams of a split part are checked by the Rust core.** When the pieces of a split part are made, the Rust core lays out the same seams a second time in the background – the joint sizes (knob head, neck and pitch, fingers), the errors for cutter and clearance, where knobs and finger runs fit (gaps at crossing seams, holes and thin places, both sides in turn), the dividing line, seams outside the part, too close together or through a cut-out – and compares them with the window, for mill, laser and plasma. The pieces themselves are still cut only in the window, and what is made is the same as before; a difference is only written to the console. Checked on every test run with 31 split setups and 18 curve radii – all the same. **Not tried in the running app.**
- **Surface textures, raised letters with a ridge and mouldings are checked by the Rust core.** When a texture is inserted, the Rust core fills the same area a second time in the background (lines, cross, diamond, waves, zigzag, brick, hex, scales, basket, rays, rings, dots, hammer) and compares every line and dot; for raised letters it works out the nesting of the contours, the widest inner distance and the depth plan again and compares them. What is inserted is the same as before; a difference is only written to the console. When a moulding along a path is loaded or saved, the Rust core writes the same G-code lines a second time and the window compares them line for line, with cut and air lengths and the lanes lost in tight corners. Checked on every test run with 42 textures (every pattern on a plate and in a ring at 30°, insets, lines exactly on the edges, letters, seeds, too fine, too many), 11 ridge plans (cone too short, flat top, wide tip, very wide angle, several letters) and 21 mouldings (every section, ball, end mill, bull nose, taper and V-bit, inside and outside, open paths left and right, a circle, a tight corner, two paths) – all the same, the G-code character for character. What is loaded or saved is still the window's G-code. **Not tried in the running app.**
- **Birdhouses are checked by the Rust core.** When a birdhouse is placed, the Rust core builds it a second time in the background – nest boxes with finger joints, roof tabs, decorated eaves, cleaning door on pins, perch, drain, vents and hanging holes, and ornaments with base plate, ridge hanger, entrance shape and frame, all with kerf – and the window compares the panels, the finished size, the problem message and the entrance height with its own. What is placed is the same as before; a difference is only written to the console. Checked on every test run with 69 birdhouses (every eave, hanger, entrance and base, door, steep and flat roofs, kerf, thin material, small overhangs, low vents, every problem and its limits) – all the same. **Not tried in the running app.**
- **Candy holders are checked by the Rust core.** When a candy holder is placed, the Rust core builds it a second time in the background from the same settings and traced text – layers (front with windows and holding bar, middle layers with pockets placed where the wall is thickest or the text has room, back) or the fold strip (front, bends with their cuts, floor, back, side bars and the folded profile) – and compares every part and message with what the window placed. What is placed is the same as before; a difference is only written to the console. The size suggestion has a Rust twin too, checked by the tests. Checked on every test run with 73 holders (both builds, six shapes, round and rectangular fillings, one to six openings, bars, hangers, text on several shapes, motifs, toppers, router corners, loose clearance, nine middle layers, deep floors, too small, too deep, too tight a bend) and 4 size suggestions – all the same. **Not tried in the running app.**
- **Birth letters are checked by the Rust core.** When a birth letter is placed, the Rust core lays it out a second time in the background – the name in the widest band, the date below it (centred, moved aside or a bit smaller), the divider, own pictures, the birth facts and the small motifs, and the warnings – and compares the places with what the window made. What is placed is the same as before; a difference is only written to the console. The symbols and motifs (clock, ruler, weight, feet, heart, star, leaf, flower, butterfly) and the divider have a Rust twin too, checked by the tests. Checked on every test run with 37 layouts (letters A, O, L, H, round and in two parts, long and big names, dates of many widths and one that only fits at 70 %, many pictures and motifs, big birth facts, tiny and large letters, wide margins, an empty letter) – all the same. **Not tried in the running app.**
- **Family decorations are checked by the Rust core.** When a family decoration is placed, the Rust core makes it a second time in the background from the same settings and traced names – the bar or branch with the family name and holes, a tag per person on its thread, bar and motifs as one part, or the big tree with all names – and compares it with what the window placed. What is placed is the same as before; a difference is only written to the console. Checked on every test run with 49 decorations (all 12 motifs, all three layouts, plain bar and branch, engraved and scored letters, single-line fonts, one to thirteen names, empty names, sizes at the limits, every error) – all point for point. **Not tried in the running app.**
- **Shape boxes are checked by the Rust core.** When a shape box (heart, star, mitten, letter, own shape …) is placed, the Rust core builds it a second time in the background from the same settings and outline – bottom, ring and lid plates with their slots, the flex strip with its living hinge, puzzle lock and tabs or the straight wall pieces, the wall lengths, sizes and every error – and compares it with what the window placed. What is placed is the same as before; a difference is only written to the console. Checked on every test run with all 34 outlines of the shape list and 58 boxes (both wall kinds, kerf, router dogbones, a shape with a hole, two parts, a small extra part, thin material, tall boxes, few tabs, tight bends, sharp spikes, too narrow, too low, too small, tool too thick) – 57 point for point; in one flex box a few points of the wall line differ in the last digits of sine and cosine, so a tab comes out 0.1 mm shorter, and such boxes are compared by plates, holes, wall tabs, sizes to 0.3 mm and areas to 1 %. **Not tried in the running app.**
- **Combining, splitting, welding, tiling, rounding and pattern-filling shapes in the editor is checked by the Rust core.** Union, subtract and intersect of the selection, splitting with lines, *weld and score*, splitting into tiles for the bed, rounding or chamfering corners and the pattern fill are calculated a second time in the background, and the removed shapes and new contours (points, outside/inside, open or closed, groups, score lines, the properties taken over; for tiles also which parts were copied whole into which tile; for rounded corners the new points, sizes and reset tabs) are compared with what the editor made. Pictures are sent to the Rust core only with their size, not their pixels. What you get is the same as before; a difference is only written to the console. Checked on every test run with 78 cases (rectangles, circles, polylines, groups with holes, three parts, nothing overlapping; splitting with lines, arcs and polylines, lines that do not cut through; welding stacked, nested and rotated parts; tiles with whole parts, groups, open lines, lines along a border or through a corner, pictures, too many tiles; rounded and chamfered corners, short edges, round outlines left alone; pattern fills in a grid, in brick rows, clipped at the edge, with a group as motif, and every error) – all the same. **Not tried in the running app.**
- **Simulation: cutters look like real cutters.** In the material view the tool is no longer a plain yellow cylinder: end mills, ball and tapered cutters show their spiral flutes (up-cut, down-cut, compression or straight, with the number of flutes from the tool library), drills look like twist drills, V-bits have straight cutting edges, and everything shines like ground steel – coated tools (TiN, AlTiN, DLC …) show the colour of their coating on the cutting part, the shank stays bare. While the simulation or a job runs, the cutter turns (slowly, so you can see it; it stands still when the spindle is off). Collet nut and spindle nose got a proper shape. Diameter, flute length and tip are still exactly the ones used for the cut; it is only a picture, G-code and collision warnings are unchanged.
- **Tool library: pictures like a photo.** The tool drawings in the library (type buttons, tool list, large preview with dimensions, view from below) now show the same cutter as the simulation: real flutes, bare metal, the colour of the coating on the cutting part. Still true to scale, so the dimension arrows fit as before. In the tool list, the colour of each tool is a ring on its shank.
- **Lathe tools and tool rack look real too.** Lathe library: the insert is gold-coated with chip-breaker land and clamping screw, sits in a dark holder, the part is shaded like turned steel, the parting blade has its insert and the drill is a real twist drill. Lathe simulation: insert with raised centre and screw, twist drill with flutes. Tool rack on the drawing: occupied places are drawn as metal collet nuts with the cutter seen from above (true diameter, real flutes) and a ring in the colour of the tool.
- **Tool pictures are calculated in Rust.** In the app, the shape of the cutters (flutes) and the pictures in the tool library are calculated by the Rust part of the program; the window only draws them.
- **Ellipses are drawn from the centre** like in CAD programs; Ctrl/Alt now draws from a corner (before it was the other way round)
- **Simulation: large programs open faster.** In the app, G-code with 100,000 lines or more is now read by the Rust core instead of in the window (moves, arcs, drilling cycles, run time with acceleration, notes about codes the simulation does not show) – the reading itself took about a quarter of the time in our measurement. The result is the same as before: both readers are checked against each other with 61 shared cases on every test run. Smaller programs and the browser preview are read as before
- **3D view: the milled result is calculated faster.** In the app, the material removal for the 3D view (*Milling result (from G-code)*, the preview of 3D milling, the 3D body) is now calculated by the Rust core – the calculation itself took less than a third of the time in our measurement. The picture is the same as before: both calculations are checked against each other cell by cell with 45 shared cases (every cutter shape) on every test run. The browser preview calculates as before
- **Cut order: the same on every computer.** *Optimize cut order* (laser and plasma; the router uses the same calculation for the order of its shapes) used to stop improving after 150 ms, so a very large job could come out in a different order on a slow computer than on a fast one. The limit now counts calculation steps instead of time: the same drawing always gives the same order. Nothing changes for jobs that finished within the limit before (on our computer up to about 1000 open lines per layer); for larger ones the order can differ slightly from before, and a slow computer now takes longer instead of stopping earlier. Holes and inner parts are still always cut before the part around them
- **Photo engraving is calculated faster.** In the app, the image for laser engraving (scaling to the line interval, brightness/contrast/curve/sharpening, and the raster method such as Jarvis or halftone) is now calculated by the Rust core on all processor cores. A 300 × 378 mm photo at 0.1 mm (11 million points) took 0.8 s before and 0.2 s now in our measurement. The pixels are the same as the calculation in the window gave without the graphics card: both are checked against each other with 66 shared cases (every raster method) on every test run. Before, the graphics card did the image adjustment when it could, which gave a few slightly different pixels than the G-code calculation; now preview and G-code come from the same calculation. The browser preview calculates as before
- **Router: G-code for the machine comes from the Rust core, checked twice.** In the app, *To machine*, *Save G-code* and the previews (simulation, 3D view, cost, setup sheet, frame, mark used area) now take the milling G-code from the Rust core. The proven calculation in the window still runs beside it, and the Rust result is only used when it is the same character for character – including the warnings, the thread list and the tool of each section. If anything differs, the proven G-code is used and a note asks you to report it. Nothing else changes: the G-code is the same as before, and laser, plasma, lathe and the browser preview work as before. This covers everything the router can do, also files for controllers with a tool table, two-sided milling with onion skin, rest material on a shape with onion skin and drawings with images beside the shapes. Checked with 156 shared test drawings (209,000 G-code lines, 132 warnings, 41 threads) on every test run and with the G-code check. **Not tried on a real machine.**
- **Arc fitting, keep-out zones and rotary axis are checked by the Rust core too.** These three steps run over the finished G-code (router; the rotary axis also for the laser). In the app the Rust core now calculates each of them beside the proven calculation in the window and the two results are compared. The program you get is the same as before; if the Rust result ever differs, the proven one is used and a note asks you to report it (a number that differs only in its last digit, which can happen where an arc is split into short lines, is not reported). Checked on every test run with shared programs: keep-out zones 90 programs, rotary axis 127 programs for round, cone, square and polygon stock (63,700 lines), arc fitting 108 programs – all the same in both calculations – and with the G-code check. **Not tried in the running app or on a real machine.**
- **Laser: the G-code is checked by the Rust core.** In the app the Rust core now calculates the laser G-code beside the proven calculation in the window: image engraving row by row (black and white, rasters, grey scale), fill lines, cross and ring fill, the cut order, detours round parts that are already cut, corner power without M4, overcut, Z per pass and the program text. The two results are compared; the program you get is the same as before, and if the Rust result ever differs the proven one is used and a note asks you to report it. Previews (simulation, 3D view, cost, setup sheet, mark used area, long board) do not wait for this check: they open with the proven G-code at once and the comparison runs afterwards; *To machine*, *Save G-code* and the frame still wait for it. Checked on every test run with 75 shared test drawings (20 engraved pictures, 101,000 G-code lines, all the same) and with the G-code check. **Not tried in the running app or on a real machine.**
- **Plasma: the G-code is checked by the Rust core.** In the app the Rust core now calculates the plasma G-code beside the proven calculation in the window: the cut order (short ways or heat spread), spotting small holes, detours round parts that are already cut, probing the plate height, piercing, height control with anti-dive, small holes slower, and the program text. The two results are compared; the program you get is the same as before, and if the Rust result ever differs the proven one is used and a note asks you to report it. Previews do not wait for the check. Checked on every test run with 43 shared test drawings (11,000 G-code lines, all the same) and with the G-code check. **Not tried in the running app or on a real machine.**
- **Lathe: the toolpaths and the G-code are checked by the Rust core.** In the app the Rust core now calculates the lathe program (facing, roughing, finishing, drilling, grooves, parting off, all checks against the chuck, the tailstock and rapid moves into material) beside the proven calculation in the window. The two results are compared; the program you get is the same as before, and if the Rust result ever differs the proven one is used and a note asks you to report it. Checked on every test run with 47 shared jobs (4,050 G-code lines, 33 messages, all the same). **Not tried in the running app or on a real machine.**
- **DXF, SVG, PDF/AI, HPGL/PLT and G-code import is checked by the Rust core.** In the app the Rust core now reads DXF drawings, PDF and AI files (including packed page contents), plotter files (.plt/.hpgl) and existing G-code files a second time after the window has read them, and for SVG it calculates the path data and transforms again (the SVG file itself is still read by the window); the two results are compared. What you get in the drawing is the same as before (the window's result); a difference is only written to the console. Checked on every test run with shared files – DXF 60 drawings (lines, arcs, ellipses, polylines with bulges, splines, blocks inserted scaled, turned, mirrored, nested and in rows, texts, all units), plotter and G-code 68 files (arcs with I/J and R, relative moves, inches, comments, odd numbers), SVG 69 paths (every path command, arc flags written together, odd numbers) and 30 transforms, PDF 47 files (lines, curves, rectangles, transforms, clip paths, text and images skipped, packed with Flate, ASCII85 and ASCIIHex, broken packing) – all the same to 0.000000001 mm. **Not tried in the running app.**
- **Image tracing is checked by the Rust core.** When you insert the result of *Trace image* (outlines or centre lines), the Rust core traces the same picture again in the background with the same settings – automatic threshold, blur, outline finding, smoothing, small spots left out, thinning to centre lines – and the two results are compared. What is inserted is the same as before; a difference is only written to the console. Checked on every test run with 70 test pictures and settings (3,915 points, all the same). **Not tried in the running app.**
- **3D import (STL, 3MF, OBJ, STEP) is checked by the Rust core.** When you insert a cut through a 3D model, the Rust core reads the model again in the background (STL files themselves; for 3MF, OBJ and STEP the triangle list), joins equal corners, looks for the automatic height and makes the same cut – outlines, holes, open lines of leaky models – and the two results are compared. What is inserted is the same as before; a difference is only written to the console. Checked on every test run with 68 models and cuts (text and binary STL, all six views, holes in holes, leaky models, cuts exactly on a face, a sphere with 25,000 triangles, text files that look binary, broken files) – all the same. **Not tried in the running app.**
- **Reading 3MF and OBJ files is checked by the Rust core.** After the window has read a 3MF or OBJ file, the Rust core reads the same file in the background – for 3MF the ZIP, the packed parts, the vertex and triangle lists, objects, components, transforms, units and parts in their own files (Bambu Studio, PrusaSlicer) – and compares the number of triangles, the size and a checksum over every corner. What you get is the same as before; a difference is only written to the console. Checked on every test run with 64 files (46 read the same, 18 broken ones refused by both). **Not tried in the running app.**
- **Holding tabs: the cut always starts in the same gap.** The router starts a contour with tabs in the middle of the largest gap between two tabs. With evenly spaced tabs all gaps are equally long, and which one counted as "largest" was decided by the last digit of the calculation – the same drawing could start in another gap on another computer. Now the first of the equal gaps is taken. For such shapes the start point can move to another, equally long gap compared with before; it is still in the middle of a gap, never in a tab, and nothing else in the G-code changes

- **Node graph: "Place on bed" uses the shapes from the Rust core.** Until now the Rust core only checked the node graph in the background. Now it returns the finished shapes for every output node (copied, with the ids the window hands out, tiles moved back and sorted onto their beds), and these are placed when they are exactly the window's shapes – otherwise the window's shapes are placed and the console says where they differ. Nodes the Rust core does not work out yet (text in outline fonts, nesting, "From bed" with "live") still come finished from the window, and image data is always taken from the window. In the app this runs in the Rust core over the Tauri bridge; in the browser preview in the WebAssembly build, where sine and cosine sometimes differ in the last digit and the window's shapes are placed. Single-line text from the Rust core now also carries its text settings. Pinned twin cases: `tests/fixtures/nodegraph-place.json.gz` (244 graphs)

**Fixed**
- **Birth letter: Rust's layout was never used.** Its answer has intentionally empty fields (no name, no date), and those made the app quietly use the window's copy instead. The layout now comes from Rust.
- **Photo frame: Rust's parts were never used either.** The back and the stand have no text field on purpose (an empty field in Rust's answer), so the app quietly used the window's copy. The photo frame, label and keychain now come from Rust.
- **Offset of open lines: Rust's lines were never used.** Rust's answer has an empty side field when no side was clicked, so the app quietly used the window's copy. The lines now come from Rust.
- **Living hinge without a plate: Rust's cuts were never used.** Without the plate outline Rust's answer has an empty field on purpose, so the app quietly used the window's copy. The cuts now come from Rust.
- **The app could hang while a job ran with the simulation open (seen with a plasma job, 30.11.).** Two causes worked together. The workshop sync of the libraries (shared folder) runs every minute and on every window focus, and it took over the libraries every time even when nothing had changed – each time it reported a change, and the simulation (and more) rebuilt everything; now nothing is reported when nothing changed. And since the material removal is computed by the Rust core, each rebuild and each small step back of the live view started again from the very beginning of the job and sent the whole raster (millions of cells) to the window. Now, while a job runs on the machine, the simulation keeps its material and only rebuilds when the program itself changes; it never computes backwards during a job; and going back in the simulation starts at the last snapshot instead of at the beginning – with exactly the same result. When developing, the terminal shows when the window could not draw for more than 0.3 s, what tried to rebuild the simulation during a job, and the machine events (job done or stopped, errors, alarms, connection lost). The machine itself finished the dry run without errors. **Not tried at the machine with this fix yet.**
- **Simulation: "Material is being calculated … 0 %" no longer stays forever at the end.** At the end of the simulation the material removal was told to carve "the last move up to 100 %", but after carving it stands at "the next move at 0 %" – the same place, yet it counted as "too far", started again from its last in-between state and never came to rest (the note stayed, and the computer kept calculating). A target at the end of a move now counts as the start of the next one. Found in Andreas' screen recording; checked on every test run (the end of every move comes to rest and gives the same material as the start of the next, also after playing) and in the browser preview with his job (the note disappears at the end).
- **The live material removal check no longer reports a false difference after playing the simulation.** While the simulation plays, the material is carved up to the tool position and stamped once more where it stops – the result then depends on how it was played, while the Rust core carves the program in one go. The window now compares with the Rust core only when it has carved the program in one go too (for example after jumping to the end). What the simulation shows is unchanged. Checked on every test run (carved in one go: compared; played: not compared; back to the start and in one go: compared and the same as before).
- **The Rust core carved long moves of the live material removal slightly differently.** Long moves are carved in pieces, and the piece length comes from the length of the move. The Rust core subtracted the stored 32-bit coordinates before widening them, so the length differed in the last digit from the window's, the pieces started a hair elsewhere and the cutter imprints landed slightly differently – Andreas' log showed `live_carve_check: DIFFERENT – .h: 1592967180 vs 1225651966` for a job with a V-carve and a pocket. Only the comparison was affected (the simulation shows the window's result, the G-code was never involved). Rebuilt in the preview from that project, the same two checksums came out; with the fix all seven variants (both tools, each alone, no tool, three thicknesses, with the plate) are the same, and a new pinned case with long V-bit and end mill cuts fails without the fix.
- **Fusion 360 import:** a tool whose kind was written as `constructor`, `toString` or a similar built-in word was taken over without a kind; such entries are now skipped like holders and probes
- **Command line:** typing `constructor`, `toString` or a similar word found a built-in JavaScript function instead of saying "unknown command"; such words are unknown commands now
- **PDF/AI import no longer freezes on some files.** A page content with a lone bracket or brace outside a text (`)`, `>`, `{`, `}`) or a rare space character made the PDF reader stop moving, and the program hung. Such a character is now skipped. Checked with test PDFs that froze before

## 0.4.10 Beta

**New**
- **Re-import a drawing:** a drawing was changed in the CAD program – read it again and keep everything that was set on its shapes: milling mode, depth, tool, tabs, further operations, laser layer, plasma cut, own cut data, cutting start and direction, bed, and the place, turn, mirror and scale of every part. *File → Re-import drawing…*, or right-click on an imported shape; importing or dropping a file whose name is already in the project now asks whether to re-import it or to insert it again. It works for DXF, SVG, PDF, AI and PLT, and for contours from STL, 3MF, OBJ and STEP (the 3D window comes up again with the view, height and scale of the last time). Before anything is changed, a window shows what would happen and the canvas shows it in colour: **changed** (orange, the old contour dashed), **new** (green), **no longer there** (red), **unclear** (violet), unchanged. Every entry can be clicked, kinds, single entries and single placed parts can be switched off, and *Update drawing* is one undo step on all beds. Matching: each imported shape now remembers where it lay in the file, its layer and its handle or id, so the part's own move, turn, mirror and scale are known exactly. Handles are only used when they have proven stable in this file (many programs number them anew on every export), otherwise layer, size and place decide. **What fits equally well in two ways is never guessed:** such a shape stays as it is until you choose one of the numbered candidates. Shapes changed by hand in CNC Craft stay; if the file changed them too, you are asked. New shapes come in like a normal import, without settings of their neighbours – check their depth, tool and tabs. A shape you deleted in CNC Craft but that is still in the file is listed as new; take its tick away. Copies, parts spread over several beds, both sides of a two-sided job and a file imported twice are all found, each as a place of its own. Linked copies follow their originals (new holes are added to them, removed ones go). Pieces of a split part count as out of date. If the whole drawing was moved in the file, the parts stay where they lie on the bed. If all sizes changed by the factor of a unit (inch, cm …), you choose between the old size and the size in the file. If next to nothing of the old drawing is found, the window says so and offers a normal import. **Projects from earlier versions** have no such record: there the new drawing is laid over the parts by its geometry, which works for moved, turned and mirrored parts as long as enough of them is unchanged; missing shapes are only removed there when you tick it, because a shape removed in the file cannot be told from one edited here. Depths that came from a 3D model (automatic detection of pockets) follow the model unless you set another one. Traced images and G-code files cannot be re-imported. No path is remembered, the changed file is always chosen in the dialog. Old projects open unchanged, and the new record does not go into the G-code. Checked with 47 tests, in the program preview, and with a real project of 198 shapes (DXF, STL and STEP, set up before this function existed): three of its original files read again were recognised completely, with two holes changed in the DXF only these two changed, and no setting was lost. **Not tried on a real machine**, and not in the packaged app yet: the preview has no file dialog, the files were handed over directly there.
- **Simulation says what it does not show:** G-code from other programs can contain commands the simulation does not follow. Until now it skipped them silently and the picture looked normal. A box *Not everything simulated* in the simulation now lists them with their line (click to go there), and the console names the first one: cutter compensation (`G41`/`G42`), rotation (`G68`), a change to another zero point (`G55` …), subprograms and macros (`M98`, `G65`), variables and loops, moves to stored or machine positions (`G28`, `G53`), axes that are not drawn, and every other G command that is not known. CNC Craft's own programs give no such note (checked with 74 programs from the generators in router, laser and plasma mode).
- **Loaded G-code files are checked:** the G-code check so far only looked at programs made by CNC Craft. Files opened with *Load G-code for machine* are now checked too, with the rules that hold for any program: broken values, brackets in comments that do not match, a cut without a feed rate, laser power out of range, rapid moves with the torch on, and a tool that is never switched off. It only warns.
- **Simulation, understand G-code:** the G-code list is coloured (rapid moves, cuts, arcs, switching, feed, comments), and pointing at a command explains it. The new *G-code reference* (book button above the list) explains 71 commands and letters, with a search, and says for each whether GRBL 1.1 knows it, CNC Craft converts it, or GRBL does not know it.
- **Simulation, stop where you want:** *Single block* stops after every line, *Stop at M0/M1* at those lines, and a click on a line number sets a breakpoint before that line. Two new buttons step a line back or forward. All of it only concerns the simulation, never the machine.
- **Simulation, feed slider:** shows how long the program would take at 10 to 200 % feed. Rapid moves stay the same, G-code and machine are not changed.
- **Example programs and building blocks:** six small programs to look at (contour, arcs, drilling cycles, bolt circle, round pocket, upright arcs). They are only shown; the loaded job stays as it is and can't be started from there. The G-code editor can insert building blocks: program start and end, safe height, tool change, drilling cycle, full circle.
- **Load at the cutter (tool editor):** feed per tooth, chip volume and, for metal, a rough range of the power at the cutter, calculated for a full slot. It warns when the cutter rubs, the feed per tooth is very high, the step-down is much deeper than suggested or deeper than the cutting edge, or the spindle may be too weak (new setting *Spindle power*). The power is a range on purpose, because alloy and cutting edge matter a lot; for wood, plastics, foam and circuit boards there is no power figure because there are no reliable values.
- **Spot drill and reamer as tool types:** the reamer goes in in one go and comes out at feed rate; the spot drill may be smaller or larger than the hole it centres. Fusion libraries import both (spot drills were imported as drills before). An older CNC Craft version opens projects with these tools as end mills.
- **Plasma, five additions (all off by default, programs stay the same until you switch them on):**
  - *Lead-out length* per cut: at the end of the contour the torch moves into the scrap before it goes off. Not for small holes and not with holding tabs.
  - *No new probing within*: the sheet height of the last probed point stays valid for pierces close to it, which saves time on flat sheets. After a cut with height control (THC) the sheet is always probed again, because the THC changes the height without the controller knowing.
  - *Spread the heat*: the next cut is always as far as possible from the last ones, so thin sheets warp less. Holes stay before their part; rapid moves get longer.
  - *Pierces since nozzle change*: counts how often plasma jobs on the machine fired the torch, with a reset and a reminder from a number you choose.
  - *Align a tilted sheet* (the command of *Print & Cut*, in plasma mode): read the lower left corner and a point on the lower edge, and the drawing is turned and moved to fit. The window only reads the position, it does not move or fire anything.
  - Checked with tests, with the G-code check and by comparing 71 generator programs with the state before (unchanged). **Not tried on a real plasma table:** start with scrap, and with the torch off first.
- **Laser, four additions (programs stay the same until you use them):**
  - *Fill style* per layer: *Lines* as before, *Crosshatch* (once more turned by 90°) or *Rings* along the contour from the inside out. The rings follow wall and holes together, so no spot is burnt twice; contours that are too narrow or too complex for rings are filled with lines, with a note.
  - *Overcut* per layer: after closing a contour the laser goes on along it for this distance.
  - *Z per pass* per layer: before every further cutting pass Z goes down a little so that the focus follows the cut, at most 2 mm per pass, 5 mm in all and never more than the material thickness, only with the laser off, and up again at the end of the layer. Every job with it gets a note to check the room for the nozzle. After a stop Z is still lower. Off by default; test fields (material test, test card) never move down by themselves. No effect on Ruida and K40.
  - *Barcodes* in the QR code window: Code 128 (text) and EAN-13 (with check digit), also with *Serial numbers*. Checked by reading 16 codes with the barcode reader of macOS.
  - Checked with tests on the real G-code, with the G-code check and by comparing 71 generator programs with the state before (unchanged). **Not tried on a real laser:** try *Z per pass* without material and at low power first.
- **Router, four additions (programs stay the same until you use them):**
  - *Tapered ball nose* as a tool type: drawing, calculator, simulation and 3D milling know its ball tip and cone. 3D milling works with the exact shape, so the cone does not cut into steep walls. The angle is the full angle of the cone; packages often state the angle per side. An older CNC Craft reads the tool as an end mill.
  - *Flute* for open lines (on line): the depth fades in at the start and out at the end, with lengths, start and end depth, smooth or straight. Each pass only runs where it is deeper than the one before.
  - *Trochoidal milling* for closed contours and circles (outside and inside): the slot beside the part is cleared in small circles, with slot width, step per circle and depth per pass; the normal contour then cuts to size. Tabs, onion skin, lead-in and finishing allowance stay. Without room (narrow holes, other shapes close by) the contour is milled normally and a warning says so.
  - *Photo with a V-bit* (import an image in router mode): parallel V-grooves that get deeper and wider where the photo is dark, with preview, depth limit and time estimate. It loads a job or saves a file and never starts anything.
  - Checked with tests (the taper also against dense sampling of random triangles), with the G-code check and by comparing 71 generator programs and a really milled project (5 sheets) with the state before (unchanged). **Not tried on a real machine:** run trochoidal contours and the photo in air or scrap first.
- **Probe X/Y (router, GRBL boards):** find an outer corner, inner corner, single edge, the centre of a hole or pocket, or the centre of a part, and set the zero there. In *Machine → Probing*: choose the place in the drawing and place the tip by hand. Tip diameter and the thickness of a touch plate are counted, and the place can get any X/Y value.
  - Z never moves: the tip stays at the height where you placed it. The machine asks first and moves slowly, every move stops on contact, and no more than 0.8 seconds of travel are ever queued in the machine, so it stops by itself if the connection breaks. The zero is only set when both measurements match.
  - Checked with a simulated machine (all corners and sides, noise pulses, slow link, lost connection, stop at many moments). **Not tried on a real machine:** try it first with the tip in free air and touch it by hand.
- **Circuit boards (router):** import Gerber files and Excellon drill files, one by one or as a ZIP, and get isolation paths around the traces, holes and the board outline as normal shapes. The window recognises copper, outline and holes by itself, shows the result with the real cutting width, mirrors the bottom side, picks a tool for every hole size (or creates the drill), and cuts the board out with tabs.
  - Isolation with V-bit or end mill: depth, rounds around each trace and overlap. Copper areas that are closer together than the cutting width are marked in red with the narrowest gap, instead of being connected silently. Things in a file that were not understood are reported.
  - Supported: RS-274X with apertures, macros, regions, polarity and step-and-repeat; Excellon with and without decimal point, slots (G85 and routed). Not supported and reported: aperture blocks (AB), negative images.
  - Checked with tests (files worked out by hand, a random board checked against the exact shapes), the G-code check and the preview. **Not tried with files from every CAD program and not on a real machine:** compare the preview with your board, and probe the surface (height map) before milling.

**Fixed**
- **Stop during probing:** the *Stop* button and the ■ between the arrows only cancelled the current move of a running probing sequence (touch plate, tool sensor, height map). The sequence then went on with its next step. They now end the whole sequence. Starting a job, homing, setting the zero or the jog arrows are refused while probing runs, and choosing another machine stops the probing.
- **Loaded files, lines that begin with a comment were left out:** a line like `(up) G0 Z5` was taken for a pure comment when a G-code file was loaded, so the machine never got the command. A missing retract means the cutter moves on at depth. Only lines without any command are left out now. CNC Craft's own programs do not contain such lines and are unchanged. **If you run G-code from other programs, please update.**
- **Simulation, arcs in the other planes:** arcs after `G18` and `G19` (upright arcs in X/Z and Y/Z) were drawn lying flat. They are drawn in their plane now, also as helix and with `R`, and absolute arc centres (`G90.1`) are read.
- **Simulation, `G92`:** moving the zero point inside a program (`G92`, `G92.1` to `G92.3`) was ignored; the path after it is now drawn in the right place.

The simulation of CNC Craft's own programs is unchanged (74 programs with 591,839 moves compared number by number). Checked with tests and in the program preview, the arcs also against the machine limit check. **Not tried on a real machine.**

## 0.4.9 Beta

**New**
- **Split a large part into pieces with joints (router):** a part that is larger than the machine can now be cut as several pieces that are put together afterwards. *Split a large part* (in the toolbar next to *Split into tiles*) shows the drawing of the bed with seams across it: drag them on the canvas, type their position, spread them evenly (columns × rows), or let *Split to fit* place as few as possible so that every piece fits the work area with its joints and the cutter path. Pieces that do not fit are shown in red at once. Each seam gets its own joint: puzzle knobs (hold against pulling apart), fingers with round corners, or a plain butt joint, with size, number or spacing, and a clearance per side (the gap between two pieces is twice that). The dividing line is built only from straight lines and arcs that are never tighter than the cutter, and each piece ends the clearance before it, so the cutter can really cut every inside curve and the gap is the same all along the joint, without dogbone holes in the visible face. Joints are only placed where there is material on both sides: not in cut-outs, not at thin places, not where two seams cross; what was left out is listed (seam runs through a cut-out, thin place only cut straight, narrow leftover). Every piece becomes its own bed named A1, B1, A2 … (column letter from the left, row number from the top) with its own program and file name; the original stays on its bed and can be changed, *Make pieces again* rebuilds the piece beds. Pockets, V-carving and shallow contours that cross a seam are cut in both pieces and run a cutter radius past the joint so nothing is left standing there; engraved lines end a cutter radius behind it; shapes that no seam touches stay as they are (circles stay circles, further operations stay). Drilled holes and threads that a seam cuts through are left out of the pieces and reported with their position, chamfers on split contours too. Before a program is made from the original bed, or from a piece whose original (or a cutter) was changed since, CNC Craft asks. The setup sheet gets a page *Assembly* with the whole part, the joints and the piece names. Drawings without seams give the same G-code as before. Checked with tests (mating edges moved out by the clearance neither overlap nor leave a gap, a cutter reaches every point of every piece outline, pocket cleared up to the joint) and in the program with the G-code check for every piece. **Not cut on a real machine yet:** cut a test joint first, whether it fits tight or loose depends on cutter, material and machine. Not together with two-sided milling or the rotary axis; in router mode images are not split.
- **Split a large part: for laser and plasma too:** *Split a large part* now also works in laser and plasma mode, with the kerf in place of the cutter radius. **Laser:** a layer does not say whether it cuts through, so the panel lists the layers that draw a line and hold a closed shape, and you tick the ones that cut through; their closed shapes are the outline of the part. Without a choice the strongest of them is taken (power × passes ÷ speed), and the panel says so. The laser runs exactly on the drawn line, so at every joint each piece is drawn half the measured kerf larger (laser library → *Measured kerf*, from the test card); after cutting, the gap between two pieces is twice the clearance, as set. With a kerf of 0 (not measured) a warning says that the gap gets one kerf wider. Everything else is engraving: filled areas are clipped at the edge of each piece (blank windows stay blank), lines end at the edge, and an image that lies straight is cut to the frame of each piece (around knobs a little waste is engraved too; a rotated image stays whole in one piece and is reported). **Plasma** always cuts through, so every closed shape set to *Outside* or *Inside* is the outline; shapes set to *On line* and open lines end at the piece edge. The program already moves the torch half the kerf outwards, so the pieces are drawn the way they should come out; no curve of a joint is tighter than 2 mm or 1.5 × kerf. A new seam starts with 0.3 mm clearance per side for plasma, 0.05 mm for the laser and 0.1 mm for the router, and the last values are remembered per machine type. The space a piece needs on the bed includes lead-ins, half the kerf, the detour round cut-out parts and the overscan of image rows. Pieces that were made for another machine type, or before a layer, a cut or the kerf was changed, count as out of date, and CNC Craft asks before making a program from them. The router works as before, and drawings without seams give the same G-code as before. Checked with tests (after the kerf the mating edges are exactly the clearance apart: for the laser by taking half a kerf off the drawn pieces, for plasma by following the torch path the program really makes; each piece's program passes the G-code check and stays on the bed) and in the program in both modes. **Not cut on a real laser or plasma cutter:** cut a test joint first, how tight it gets depends on the measured kerf, the focus, and with plasma on bevel and dross.
- **Linked copies (series production):** a copy can now stay linked to its original. Change the original – a hole, its size, nodes, text, generator settings, tool, depth, layer or cut settings – and every linked copy changes with it, while each copy keeps its own place, turn and mirror. Typical use: 20 identical parts on a sheet, move one hole in the original and all 20 follow. Make them with *Linked copies (follow the original)* in *Duplicate* (also with *As many as fit on the bed* and nesting) and in *Array*, or with right-click → *Linked copies* → *Duplicate linked* (Ctrl+Alt+D, on the Mac ⌥⌘D). A chain badge marks every linked copy (hollow) and every original that has copies (filled); selecting one draws the original and its other copies with a dashed outline. Right-click → *Linked copies* also has *Select original*, *Select original and all copies* and *Unlink (make independent)*. Rules: a linked copy can be moved, turned, mirrored and nested freely; any other change on a copy (nodes, size, depth …) is undone with a note in the console – change the original, or unlink the copy first. Moving the original does not move the copies. Deleting the original turns its copies into normal shapes. The original may lie on another bed: its copies are brought up to date when their bed is shown. A part is a group: loose shapes are grouped into one part when linked copies are made, so a hole stays with its outline. After *Edit generator* the linked copies show the new parts. Copies are complete normal shapes in the project file, so older versions open such projects and see ordinary shapes. G-code of drawings without linked copies is unchanged (compared byte by byte for 24 generators and a hand-made drawing in router, laser and plasma mode); each copy is cut like any other shape at its own place. *Split a large part* and moving parts to the other side (two-sided milling) turn copies into normal shapes. Tried in the program preview and with tests only, not yet on a real machine.
- **Node graph: 16 new building blocks:** the node graph (*Prepare → Node graph*) now knows much of what was added to the program since it was built. New sources: *Text* (included fonts), *Star* and *Library shape* (the shapes of the shape library). New group *Generators*: *Gear*, *Mandala*, *Puzzle lines*, *Vent grille* and *Living hinge*, each with the most important settings of its generator window. New shape steps: *Copies in a circle*, *Copies along a path*, *Perforate*, *Dogbones*, *Simplify*, *Frame* (rectangle or oval around the shapes, grows with them) and *Filter* (only closed or open shapes, or by size). New number node *Measure size* gives width and height of shapes, so one part can set the size of another; *Calculate* also knows "smaller of" and "larger of". Five new templates: name tag with frame, flower from circles, stitching line, mandala coasters, stars on a circle. Not in the node graph: the generators with many parts (box, birdhouse, ornaments, name …), *Split a large part* with joints (it depends on the tool and warns when pieces are out of date – the *Tiles* node splits without joints), holding tabs and onion skin, and nothing that talks to the machine.
- **Plasma: spot hole centres instead of cutting them, or leave shapes out:** holes that are too small to come out round with plasma can now be marked for drilling: the torch fires for a moment over the centre of the hole and does not move. In the *Plasma* tab, *Spot holes up to Ø* sets the size up to which this happens by itself (0 = off, the default – then the G-code is exactly as before), *Spot time* how long the torch burns (100 ms to start with). With shapes selected, the plasma cut list has a new *Operation* field: automatic, cut, spot the centre or leave out. Spotted centres are done first, with a cross on the drawing; shapes that are left out are named in a note before the job. Idea from Plasma CAM by Made by Dad. Checked with the G-code check and tests, **not yet tried on a real plasma table** – try the spot time on a scrap piece first.
- **Stencil bridges:** *Paths → Stencil bridges* finds pieces that would fall out together with a cut-out – the inside of O, A, B, a frame inside a window – and holds them with narrow bridges of material. Bridge width, one to four bridges per piece, the shortest way by itself or a direction of your own; the preview shows the new cut contour and a dot on every loose piece. Works on the selection or the whole bed, in all three machine modes. Bridges are straight strips (no rounded ends yet); text should be converted to plain contours first.
- **Material sheet: put remnants aside and load them again:** the material sheet (used area of the sheet on the machine) can now be saved under a name – "steel 3 mm, half sheet" – and loaded again later, per machine type. Nesting, *Move to free spot* and the used-area check then work on that remnant. Click *Mark drawing as cut* first to save the sheet as it will be after the planned job. The work zero must be at the same corner of the sheet as when it was saved.

**Improved**
- **Node graph: much easier to use:** clicking a node in the list now adds it **after the selected node and connects it** – *From bed → Offset → Output* is three clicks, no wires to drag (dragging a node onto the area still places it freely). The list has a **search field**; double-click or right-click on the empty area opens the same search right there. While a wire is dragged, the **connections that fit light up** and the others fade; letting the wire go on a node connects it to the first input that fits, letting it go on the empty area offers only the nodes that fit this wire. **Undo and redo** (buttons, Ctrl+Z / Ctrl+Y) for everything in the node graph, Ctrl+D doubles a node. A node whose input is not connected now says **which input is missing**. Shapes that are selected on the bed when the node graph opens are taken into *From bed* right away. A small legend explains the three colours (shapes, image, number). Templates and projects saved with earlier versions load as before.

**Fixed**
- **G-code check, false alarm with every engraved image (laser):** *To machine* warned about "moves with power 0" for every job with an engraved image, up to 200 times, although the program was right. Image engraving moves with the laser at `S0` on purpose: a little past the edge before and after every row (overscan), and across the white places inside a row. The check now tells the two apart by the shape of the path: the feed moves between two rapid moves are an engraving row if they are one straight line in one direction and part of it is run with power; then the `S0` pieces in it are meant. Everywhere else every move with power 0 is still reported: a contour or a filled area on a layer set to 0 % (no power anywhere), a contour with one side at `S0` (not a straight line), an arc, or `S0` moves that are cut off from the powered part by a rapid move, an M command or a Z move. Nothing was added to the G-code to switch the check off, and the image G-code itself is unchanged, so the same holds for G-code from other programs. Checked with tests on rows worked out by hand (both directions, overscan, white gaps, grayscale, a rotated image, inches) and in the program with real image jobs (dithered, grayscale, rotated, without overscan, with scan offset, `M3` and `M4`: no note), with a gear and the material test at 0 % (reported as before), and with the G-code check over all generators in router, laser and plasma mode (nothing to report).
- **Laser and plasma: the detour round a cut-out part no longer leaves the work area:** with *Avoid cut-out parts* on (the default for plasma), a rapid move that would cross a finished part goes round it at a distance of 5 mm (plasma) or 3 mm (laser). That way round did not look at the bed, so a part closer to the bed edge than this distance got a move outside the work area, for example `G0 X235.75 Y-1.75` for a plate 4 mm from the lower edge when the torch drove to the parking position X0 Y0 afterwards. On a machine that is a soft-limit alarm or a run against the end stop. The detour now stays on the bed: its corner points are pulled back onto the bed edge (the example becomes `G0 X235.75 Y0`). A point pulled back like this is closer to the part than usual, so it is only used while at least half the distance is left (2.5 mm for plasma, 1.5 mm for the laser); with less room the move goes round another side of the part, and if there is no way round on the bed at all it stays straight, as it always did when no way round was found. A bed edge that the drawing itself already reaches past does not limit the detours. Programs whose detours were on the bed already are unchanged, character for character (compared in the program for all 25 generators in laser and plasma mode: 2964 rapid moves, 371 of them with a detour, none changed). Checked with tests against values worked out by hand (parts 2 mm from the bed edge) and with the G-code check. **Not tried on a real machine.**

**Security**
- **Updated library:** the Rust library `cookie` (comes with Tauri) went from 0.18.2 to 0.18.3, which fixes repeating nonces for encrypted cookies in programs that fork (RUSTSEC-2026-0594). The affected part (encrypted cookies) is not built into CNC Craft.

## 0.4.8 Beta

**New**
- **G-code files for LinuxCNC, Mach3 and Mach4, in millimetres or inches (router):** under *Job → G-code*, below *Save G-code*, *File for controller* now chooses who the saved file is for: GRBL (as before), LinuxCNC, Mach3 or Mach4, and *Unit in the file* chooses millimetres (`G21`) or inches (`G20`, four decimals). Only the saved file changes: *To machine*, the simulation and files for GRBL in millimetres are exactly as before, character for character. Each controller gets its own program start and end (LinuxCNC: `%`, `G17 G21 G40 G49 G54 G80 G90 G94`, `G91.1`, `G64 P0.01`, `M2`; Mach3: `M30`, file ending `.tap`; Mach4: the safe start line from its guide, `M30` and `%`), a wait after every spindle start (`G4 P2`; Mach4 `G4 P2.0`, because it reads a number without a decimal point as milliseconds) and its file ending (`.ngc`, `.tap`). *Tool change* chooses between *Tool table* (every tool is loaded with its number and its length is switched on, `T1 M6` and `G43 H1`, the first tool before anything moves; the number is the tool's place in the tool library) and *Pause* (`M0`, nothing about tool lengths in the file, you set Z again yourself). Arcs are centred again after rounding, so they still close in inches. Before a file is handed to the save dialog it is read back and compared with the program (path, feeds, spindle speeds, unit); if anything differs, nothing is saved. Jobs with a rotary axis can only be saved for GRBL in millimetres for now, and re-measuring the tool during long jobs is left out of files for other controllers. **Not tested on a real machine:** the LinuxCNC, Mach3 and Mach4 files are written from the controllers' manuals and have never run on a real LinuxCNC or Mach machine, and inch files (also for GRBL) have not run on a real machine either. The app says so next to the choice, in the console and at the top of every such file. Run the first job without a workpiece, with your hand on the stop. **Testers wanted:** if you have a LinuxCNC, Mach3 or Mach4 machine, please tell us how it went. Mach3 note: the file gives waiting times in seconds, so *G04 Dwell in ms* in Mach3's General Config must be off. The controllers are described as small tables in `src/post/posts.ts`, so another controller can be added by copying one.

**Improved**
- **G-code check reads inch files:** the check behind *To machine* used to skip every move of a program in inches (`G20`). It now converts them and checks them like millimetres.

**Fixed**
- **FluidNC: connection kept starting over (issue #12):** FluidNC names itself in its answer to the board info question (`$I` gives `[VER:4.1 FluidNC v4.1.1 …]`) and in some log lines. CNC Craft took each of these for a restart of the board, so it asked for the board info again, which counted as a restart again, without end: the connection flickered and the console filled with "connected" messages. Each of these false restarts also cleared the count of lines the board had confirmed and ended a running job in CNC Craft as "board restarted", while the board still carried out the moves it already had. Now only the real start message counts as a restart. This affected every FluidNC board, over USB and Wi-Fi. Tested with a simulated FluidNC 4.1 board that answers with the lines from FluidNC's sources (one start message, a log line in the middle of a job: the job runs to the end); not tested on a real FluidNC board.
- **FluidNC without Wi-Fi: no more "error 3" when connecting:** CNC Craft asks ESP32 boards for firmware details with `[ESP800]`. FluidNC only knows it in its Wi-Fi build, so the Bluetooth and no-radio builds answered with error 3 ("Invalid $ statement"). It is now only asked when the start message or the board info says Wi-Fi.
- **G-code check, false alarm at a tool change in German and Dutch:** the comment of a tool change ("Z neu nullen", "Z opnieuw nullen") contains the letters "null", which the check took for a broken value and warned about on *To machine*. Words inside comments no longer count; a broken value in the command itself is still reported.

## 0.4.7 Beta

**New**
- **Two-sided milling (router):** mill one side of the workpiece, turn it over, mill the other side, with dowel pins so both sides line up. Under *Job → Two-sided milling → Set up…* you enter the stock (position, size, thickness), how it is turned over (left ↔ right like a book page, or front ↔ back) and the pins (diameter, depth into the spoilboard, positions). *Front | Back* buttons next to the bed tabs switch the drawing between the sides. Every shape belongs to one side; the back is drawn the way it lies on the machine after turning, and the other side shines through mirrored and dashed. *Copy / Move selection to the other side* puts shapes mirrored at the same place of the part, for example the outline to finish cutting it from the back, and *Depth: cut through* sets the depth to what is left after the other side's cut. There are two programs, one per side, and each is built, checked and started on its own. The front program also drills the pin holes through the stock into the spoilboard. The back program is only loaded after you confirm that the stock is turned over and on the pins, and Start stays a separate click. X/Y zero is the same for both sides because the pins sit in the spoilboard; for Z the recommended way is to touch the spoilboard and set Z to minus the thickness, so the depths of both sides fit together even if the top face was milled away. CNC Craft warns when pins are not mirrored about the turning line, sit in a part or a cut, or lie outside the stock or the work area, when the pin tool doesn't fit or doesn't reach, when the front would cut a part free without holding tabs, and when front and back together cut through, leave only a thin skin or eat up the tabs. The setup sheet shows both sides with pictures, the turning direction, the pin positions, the zero points and the steps at the machine. Two files are saved when exporting G-code (`…-front`, `…-back`). Without two-sided milling nothing changes: G-code compared against 0.4.6 for all generators and a test drawing in router, laser and plasma mode is identical. **Not cut on a real machine yet:** coordinates, mirroring and warnings are checked by tests with values worked out by hand and in the running app, but no workpiece was turned over on real pins. Please try it first without a tool or in scrap material. Limits of this first version: 2.5D operations only (3D milling of a model from both sides is not included); the simulation shows each side on a fresh piece of stock, without what the other side already removed; a mirrored copy is not linked to its original, so later changes have to be made on both sides.
- **Onion skin (router):** when a part is cut out, the cut can now stop a little above the underside, so a thin skin of material holds the part instead of (or together with) holding tabs. Tick *Onion skin* under *Object → Holding tabs* and set its thickness (0.3 mm by default, shown in inches when inches are chosen). It works for closed shapes cut outside or inside, so the waste piece inside a hole is held as well and can't come loose and be hit by the cutter. The router has no material thickness setting: the cut depth of the shape counts as the underside. The deepest pass ends at cut depth minus skin (6 mm deep, 2 mm per pass, 0.3 mm skin gives passes at 2, 4 and 5.7 mm), the passes above keep their normal depth, and the cutter never goes below the shape's cut depth. So if you normally set the depth a little deeper than the material to cut cleanly into the spoilboard, set it to the real thickness here, or the skin gets thinner by that amount. Afterwards you break, cut or sand the skin away, or you tick *Cut the skin at the end*: then one last light pass cuts through it at the very end of the program, after all other shapes and tools, first the holes and then the outlines, at a slower feed you can set (half the tool's feed if the field is empty, never faster than the normal feed). After that pass the part is loose, so small parts may still need tabs; the hint says so. Holding tabs still count from the bottom and stay standing in the last pass, the finishing pass runs on the skin and the last pass on the final size, and ramps and lead-in/lead-out apply to the last pass too. With several operations on one shape only the contour that goes through gets the skin, and rest machining of such a shape stops on the skin too. Two-sided milling knows the real thickness, so there the skin is measured from the real underside (also where the other side has already cut), a part held by its skin no longer counts as cut loose before turning, and a skin on a cut that doesn't go through is refused with a warning. Other warnings: a skin as thick as the cut is deep (that shape is then left out rather than cut through), a skin thicker than one depth step, and a skin set on a shape that can't use it (pocket, drilling, open line). The simulation and the 3D view show the skin as material that is left, the setup sheet names it and lists the last passes, and the G-code check has nothing to report. Without the tick nothing changes: old projects open as before and give the same G-code character for character (compared against the previous version for all 25 generators and 100 test drawings in router mode). The depths were checked against values worked out by hand in tests and in the running program, in millimetres and inches. **Not cut on a real machine yet:** how thick the skin must be depends on the material and on how flat the spoilboard and the stock are, so try it on scrap first.

**Security**
- **Updated library:** the Rust library `url` (used by the update function) went from 2.5.8 to 2.5.9, which fixes a crash on specially nested `blob:` addresses (RUSTSEC-2026-0592). CNC Craft only opens its own update addresses with it, so there was no known way to reach the bug.

## 0.4.6 Beta

**New**
- **Millimetres or inches:** the *mm / in* button at the top right (or *Units* under *Work area*) switches the whole program between millimetres and inches. Inches apply to what you see and type: number fields in the panels, generators, libraries and dialogs, their labels, the rulers and grid, sizes while drawing, dimensions, the position display, the jog steps (0.001 / 0.01 / 0.1 / 1 in), the jog speed, the simulation info and messages such as "23.62 × 15.75 in". Inside, everything stays in millimetres: project files, libraries, the generated G-code (`G21`) and every command sent to the machine, including jog moves (`$J=G21 …`). Inch fields show four decimals and keep the exact millimetre value, so switching back and forth changes nothing. They also take `1/4`, `1 1/2`, `0.25in` and `6mm`; the arrow keys step in round inch steps. A number and its unit are always switched together or not at all: fixed example values in help texts ("e.g. 0.2 mm"), names you gave tools and materials, the board settings page (`$$`), the camera offset fields and text engraved by the test card generators stay in millimetres and say so. Switching the unit never selects a bigger jog step than before (1 in becomes 10 mm, not 100 mm). DXF and SVG files that declare inches were already converted on import; that is unchanged. Checked in the browser preview in both units: 83 generator runs (router, laser, plasma) gave G-code that is identical character by character in millimetres and inches (81 could be compared, about 15 MB; the two test card runs contain time stamps), and 77 saved projects were identical. Typed inch values, fractions, the jog commands in demo mode and switching language while in inches were tried there too. Not tried on a real machine: please make the first jog moves in inches with the smallest step and compare the distance with a ruler.
- **Warning when the controller reports in inches:** if a GRBL or grblHAL board has `$13=1`, CNC Craft now says so in the console as soon as it reads the setting and asks for `$13=0`. With `$13=1` the board reports positions and feed in inches, which CNC Craft reads as millimetres, so the position display, bed limits and crash protection were wrong without any hint. The reports are not converted on purpose: positions are read in many places (probing, tool change, work offsets), and one missed place would be dangerous. Not tried on a real board.

**Fixed**
- **Jog step after choosing a speed level:** clicking *Slow*, *Medium* or *Fast* silently set the jog step back to 1 mm and removed the highlight from the step buttons, because the level buttons were treated as step buttons too. The chosen step now stays. Checked in demo mode without a machine.
- **Notices:** the README and the website no longer say that every change is tested on real machines; they point to the changelog, which states for each change what was and wasn't tested. The third-party notices now credit MeerK40t (MIT), whose sources the K40 and Ruida drivers were written after, and the trademark notes name the newer board makers.
- **Release build:** the final check of the draft may now read it. With read-only rights GitHub hides drafts, so the check failed with 0.4.5 although the draft was complete (checked by hand: 17 files, all update entries and signatures match).

**Security**
- **Release build:** the build now runs its GitHub Actions (checkout, Node, Rust toolchain, Rust cache, tauri-action) at fixed commits instead of names like `v4` or `stable`, which their owners, or someone who took over an owner's account, can point at other code at any time. The build holds the key that signs updates, so only code that was looked at should run there. The fixed commits are exactly those the 0.4.5 build used. Not yet run: the first build with them is the next release.

## 0.4.5 Beta

**New**
- **Move while held:** tick *✋ Move while held* under the jog arrows and the machine moves for as long as an arrow is held down. Letting go stops it at once with jog cancel (no reset, the position stays valid). It also stops when the pointer leaves the button, the window loses focus or is hidden, the connection drops, an alarm comes, a job starts, a window opens or Stop is pressed. It never moves past the bed or, once homed, past the machine travel ($130–$132), and Z is limited at the top too. GRBL controllers only (GRBL, grblHAL, FluidNC …): Marlin, Ruida and K40 can't cancel a move instantly, so there the option shows a note and the arrows don't move. Tested on a real machine.
- **Jog speed levels:** Slow, Medium and Fast buttons above the speed slider. The slider sets the value of the chosen level, and the level and its values are remembered.
- **BIGTREETECH Rodent (FluidNC):** the ESP32 router board with four TMC2160 drivers is now in *Wiring*, *Flash board* and the machine wizard. The wiring plan shows power (24–56 V), the motors X/Y/Z/E, the optocoupler inputs with their V-Lim, V-Probe and NPN jumpers (switches and NPN/PNP sensors), probe, door, spindle (0–10 V on SP-PWM plus Sp-Enable, or RS485 Modbus as in BTT's rodent.yaml), air and plasma relay on the V-MOS outputs, e-stop and the OLED, each with its FluidNC YAML lines. *Flash board* has a Rodent guide: update FluidNC by writing `firmware.bin` to 0x10000 (FluidNC 4.1.1 has the same partition table as BTT's files, so config.yaml stays), the offsets of BTT's own files, the VUSB jumper and Wi-Fi setup. Pins come from BTT's GitHub repository (manual with V1.0/V1.1 pin pictures, schematic V1.0.2, rodent.yaml). Not tested on a real Rodent. Not confirmed and marked in the app: the SP-PWM pin on V1.1 (gpio.13 is from the V1.0 schematic), the probe polarity, and the sense resistor value on V1.1. There is no laser output, since BTT names none.
- **Warning for the Arduino UNO R4:** *Flash board* lists the UNO R4 (Minima / WiFi) with a short explanation instead of a firmware: it has a Renesas RA4M1 chip, GRBL doesn't run on it and grblHAL has no driver for it, so a CNC Shield on an R4 can't drive a machine. It points to the UNO R3 (GRBL 1.1h is flashed directly) or an ESP32 board.
- **Arduino Nano + CNC Shield V4 in *Wiring*:** the shield of many small laser engravers, laid out after Keyestudio's documentation (KS0152). Power, motors, limit switches (with GRBL 1.1 the Z switch goes to D12, not to Z+/Z−, which are the laser/spindle PWM on D11), probe on SCL (A5), laser, rotary, spindle, plasma, air, e-stop and the Abort/Hold/Resume buttons. Keyestudio doesn't document which motor header pins form a coil, so the plan explains how to check it with a meter. *Flash board* and the wiring tab now know they belong together, and the machine wizard has a "Nano + CNC Shield V4" laser that flashes GRBL 1.1h.
- **OpenBuilds BlackBox X32 (grblHAL) in *Wiring*, *Flash board* and the machine wizard:** drawn as the two ends of the case (USB side and motor side) with all connectors as printed. Pins from OpenBuilds' documentation and grblHAL's board map. Includes the optocoupler inputs with the "Limit V+" jumper (NPN only), dual-Y, VFD on 0-10V + relay, laser on TOOLHEAD PWM, coolant, door (needs the door firmware) and the $4=1 / $1=255 OpenBuilds asks for. The flash guide explains OpenBuilds CONTROL and warns that OpenBuilds names $73/$74 for Wi-Fi, which differs from other grblHAL boards. Not tested on a real BlackBox.
- ***Flash board* guides for five more boards:** 6 Pack, Jackpot, PiBot V4.96 Pro, PiBot V5.88 Ultra (FluidNC: first install with the FluidNC Web Installer, updates with `firmware.bin` at 0x10000 so config.yaml stays, Wi-Fi access point details) and MKS DLC32 V2.x (back to the MKS firmware: complete image at 0x0). Facts from the makers' and FluidNC's documentation and FluidNC 4.1.1's partition tables.
- **OpenBuilds BlackBox 4X (GRBL) in *Wiring*, *Flash board* and the machine wizard:** the older BlackBox with an ATmega328P. Same case and plugs as the X32, so the drawing is shared; the signals are GRBL 1.1's pins. The plan covers the "Limit V+" jumper, the Y2 slave jumpers, the relay function jumper (M3/M5 for VFD start or plasma, off for lasers), $5=0 for OpenBuilds' switches and $4=1 / $1=255. *Flash board* takes OpenBuilds' own GRBL .hex files (3 axes, 2 axes, servo), which the newest OpenBuilds CONTROL no longer offers. Not tested on a real BlackBox.
- **Sienci SuperLongBoard (grblHAL) in *Wiring*, *Flash board* and the machine wizard:** the controller of the LongMill. Laid out after Sienci's photo and pinout picture, pins from Sienci's technical manual and grblHAL's board map: four onboard drivers, the 5 V spindle plug (VFD on PWM/VI), RS485 with Sienci's Huanyang settings, the separate laser output (PWM2) with its settings, TLS and probe, the A axis header for an external driver, FLOOD for an IoT relay, the included e-stop and its three action buttons. *Flash board* explains Sienci's gSender flashing, since CNC Craft can't flash STM32 boards. Sienci doesn't document the coil order of the motor plugs, the plan says so. Not tested on a real board.
- **Three more boards in *Wiring*:** **Jackpot3** (V1 Engineering, FluidNC: six soldered TMC2226 drivers, outputs 2/0/27/26 with 24 V and 5 V terminals, inputs 36–25; pins from V1E's JP3 configs, with its own *Flash board* guide), **Ruida RDC6442G/S** (Ruida's manual shows the same board and pins as the RDC6445G, so the plan is shared) and **6 Pack Integrated ESP32** (same pins as the original 6-Pack, ESP32 and USB-C on the board, 12–40 V). Not confirmed for the Jackpot3 and marked in the app: which input row is S and which is G, and the motor coil order. Not tested on real boards.

**Improved**
- **Jog cancel is final:** a jog step that was still waiting for room in the controller's buffer is dropped when the jog is cancelled, instead of being sent afterwards. This helps the gamepad too.
- **Release build:** the draft is created once before the four builds start, so they can no longer make two drafts with half the files each (this happened with 0.4.4 and was fixed by hand). A final check fails the build if any download, signature or update entry is missing.
- **Update keeps the old AppImage (Linux):** *Update now* first puts a copy of the running version next to the AppImage (`CNC.Craft_<old version>_previous.AppImage`), so you can go back if the new version gives trouble. Only the latest copy is kept; older copies made by CNC Craft are removed after the update. If the copy can't be made (for example the disk is full), nothing is installed. Suggested by the AppImage catalog maintainer. Not yet tried on a real Linux update.
- **Wiring pin table:** connectors without a printed name (e.g. the SCL pin on the CNC Shield V3) no longer show a lone " · " before the pin name.
- **Big jobs freeze the window for less time:** the simulation now reads programs with 100,000 lines or more in the background, so the window stays usable (5,000 shapes, 2.4 million lines: about 1.3 s of standstill became 0.15 s). The G-code check before the machine is about 1.6 times faster and gives exactly the same warnings (compared on every generator in all three modes). Smaller programs are read as before. Generating the G-code itself still runs in the foreground (about 1.7 s for 5,000 shapes on a recent Mac).

## 0.4.4 Beta

**New**
- **Try fonts:** your own text in every font as a preview with 2 to 10 columns, filled or as outlines. One click uses that font for the next new text.
- **Generator presets:** save the values of any generator window under a name and load them again later (fonts aren't part of a preset).
- **Copies on path:** spread selected parts evenly along a line or contour, turning with it if you like.
- **Perforate:** turn any contour into short cuts with bridges between them, for folding or tearing.
- **New generators:** label, keychain and a three-layer photo frame.

These haven't been cut on a real machine yet: make a test piece first.

**Improved**
- **Generator checks:** after placing parts, a generator warns if they go past the bed or if a bridge between two cuts is thinner than a guide value (laser 0.8 mm, router 1.5 mm, plasma 3 mm). Points lying almost on top of each other are removed, which saves pointless tiny moves.
- **G-code check:** *To machine* reads the finished G-code once more and warns about anything suspicious, such as a rapid move through material or a laser or torch left on. It only warns and changes nothing.
- **Runs better on older computers:** the program no longer keeps redrawing checks while idle, the hidden Simulation tab rests, and the order of cuts is found much faster for very large jobs (5,000 laser shapes: from about 2 s to 0.2 s). Start checks instantly whether the job still matches the drawing.
- **Better motifs:** ghost, bat, shell, mushroom, mitten, stocking, cat ears and the small tree and bat cut-outs are redrawn with smooth, symmetric curves. Existing projects change when you edit them with the generator.
- **Shadow box:** small cut-outs in the scenery closer than 1 mm to another cut-out are filled, so no thin strip can break and no crumbs fall out. An existing shadow box changes slightly when you edit it.
- **Feel of the interface:** buttons react more clearly when pressed, and windows open with a short fade. Jog, Start, Pause and Stop deliberately react without any movement, and the jog and tool buttons no longer shift on hover. The system setting for reduced motion is now respected.

**Fixed**
- **Stop button when no job runs:** Stop did nothing during other moves. It now halts a move to zero, homing or a macro, and cancels jogging. Not yet tried on a real machine.
- **Wording:** the Stop button's hint called it an emergency stop. It now says plainly that software can't replace a real emergency stop switch.
- **Photo frame on smaller beds:** when the parts don't fit side by side, they now wrap into further rows instead of running off the right edge of the bed.

**Security**
- **Crafted SVG files:** an SVG whose `use` elements point at each other again and again could freeze the program. It's now refused with a message; normal drawings aren't affected.
- **Packed data with a limit:** PDF pages and Fusion `.tools` files are unpacked up to 64 MB, so a tiny crafted file can no longer fill the memory.
- **Camera and workshop addresses** with spaces or line breaks are refused, because they could slip extra lines into the request.
- **Network search:** a device page with certain letters in its title (such as the Turkish "İ") no longer makes the search fail.
- **Update address:** it's checked after decoding, so an encoded `..` can't point outside this project's releases. The signature check stays as before.
- **Ruida export** writes only `.rd` files or new files without an ending, never over another existing file.

## 0.4.3 Beta

**New**
- **Laser test card generator:** one piece of material, one run, several test fields, so you can read off the right values for your own machine. Choose laser type and power, card size, material and thickness, and speed and power ranges; machine data can be engraved on top. Fields: cut grid and engrave grid (power × speed), line interval, gray wedge for photos, kerf (slots with a T piece), power threshold, text size, flex hinge, air on/off, repeat pair, scan offset and ruler. Each field can be switched off and prints a short note on how to read it. The layout rearranges and shrinks grids so the fields fit, and warns about anything left out. Engraving always runs before cutting and the card outline runs last, whatever the layer order. No table of values is included: the card measures your machine. *Edit with generator* works.
- **Read test card:** right-click the card (or use the button in the generator) and click the best field. The values are saved as your own preset; only values that were really on the card can be saved. Kerf and scan offset can be taken over into your settings after a confirmation. The dialogs include short troubleshooting help.
- **Scan offset (laser):** a new setting that corrects jagged edges when engraving back and forth, per speed, for fills and image engraving. Empty or 0 leaves the G-code unchanged.
- **Focus ladder (optional, off by default):** lines at rising Z heights, only with a confirmed motorised Z axis. Z moves only upwards from the starting height, in small steps up to 1 mm and 5 mm in total, and returns after each line.
- **Shape box generator:** a box in any shape: heart, star, circle, triangle, polygons, Christmas and seasonal outlines of our own, a letter or digit from any font (holes such as in A or 8 get their own inner wall) or your own shape from the selection. The wall follows the outline, either as one flex strip with a puzzle joint (laser only) or as straight pieces (laser and router, with dogbones). Live preview in 2D and 3D, slots and tabs matched, floor, top ring and optional lid. Clear messages for shapes that are too small, too narrow or too low. *Edit with generator* works, including your own shape after saving and reopening.
- **New box types in the box generator:** swinging lid on its own pegs in round holes (no hardware), two swinging lids with a centre wall, jewellery box with compartments, pull-off lid with finger notch, money or gift card holder, book with sliding tray. Triangle and square now work in the polygon box. The type list is grouped by kind.
- **Dogbones in the box generator:** enter the router bit diameter and all inner corners and slots of the panels get dogbones (not for flex walls, which are laser only).
- **Family decoration generator:** several names on one decoration, in three ways: a bar or branch with the family name and one hanging tag per person, the same as one joined piece, or one big name tree. Choose from our own motifs such as bauble, star, heart, mitten, stocking or winter hat. Works with any font; names can be engraved or scored. *Edit with generator* works.
- **Your own shape in the ornament generator:** take a closed shape from the selection and put a name in it.

- **Dimension a line:** new tool in the measure group. Click a line or a straight edge and its length dimension appears, also on slanted lines, with the value ready to type. The new number changes the length: the end nearer your click moves (highlighted before you click), the other stays. On open polylines everything behind it moves along so angles stay; on closed shapes a rectangle stays a rectangle. Clicking a circle gives its diameter. Double-click the number to change it later, click it and press Del to remove it. Curves with handles, arcs and text are refused with a note, and you get a warning if the change makes a shape cross itself.
- **Remove duplicate lines:** finds lines that lie on top of each other, common in DXF files, so they aren't cut twice. Works on the selection or the whole bed, with an adjustable tolerance and a preview of what goes. Closed shapes are only removed when another one is identical (also drawn the other way round or from another start), and they're never broken open, so two rectangles sharing an edge stay whole. Open lines lose only the doubled pieces.
- **Start job here (GRBL):** pick a reference point on the job (corners, edges or centre) and it's placed under the current head position, for example to use up an offcut. Only the work zero is set; the G-code stays the same, so frame, simulation, saved files and the limit check keep working. Not for rotary, Ruida or K40. Check the position before cutting (on a laser, run the frame first).
- **More shapes to draw:** star (number of points and inner radius in the toolbar), slot with round ends, ring (two real circles grouped, wall thickness in the toolbar) and an arc by centre, start and end, alongside the 3-point arc. All are in the shapes group on the left and drawn freely with the mouse, with a live preview.
- **Array:** copies in a grid (rows, columns, free gap or centre-to-centre spacing) or around a centre (number, total angle, centre typed in or clicked, rotate the copies or not). Live preview on the canvas, a note when it runs past the bed, one undo step. Find it under *Edit* and in the right-click menu.
- **Text on path:** select a curve (line, arc, circle, polyline), optionally with a text, and the letters follow it: offset along the path, reference point in the text, on or below the path, distance from it, letter spacing, and direction (on a circle: outside or inside). Works with all fonts including the single-line font. It stays text: double-click opens it again, and the curve is stored with it and moves along. Letters are placed and turned as a whole, not bent.
- **Trim:** new tool in the curves group. Click a piece of a line and it goes up to the next intersection with the selected shapes (with nothing selected, with everything on the bed); the piece that would go is highlighted first. Handles lines, polylines, arcs and circles and imported DXF geometry. Arcs and circles stay real arcs; curves lose their handles when split. Lines that only touch at their ends don't count as intersections.
- **Distribute evenly:** equal gaps horizontally or vertically between 3 or more parts (a group counts as one part), under *Align*.
- **Simplify shape:** reduce points with an adjustable tolerance, with before and after point counts and a live preview. Real corners stay sharp, closed shapes stay closed, and the path never moves further than the tolerance. Real arcs in the G-code still come from the existing arc fitting.
- **Start point and direction:** click a contour to set where it starts, choose its direction, or use *Reverse direction*. An arrow on the canvas shows both, and they're honoured in the G-code for laser, plasma and router. Set by hand wins: over climb/conventional (with a warning if they disagree), over the plasma rule "outside clockwise" (with a warning, because the clean edge changes side), and over the corner and lead-in search. Sorting still orders the contours but doesn't change start or direction. Holding tabs come first: a start inside a tab moves next to it, with a warning. Pockets, drilling, V-carve, facing and threads plan their own path, so the setting has no effect there (with a warning). On a router, circles and arcs with this setting run as line segments unless arc fitting is on. Projects without the setting produce the same G-code as before.
- **Select similar:** all open shapes, everything on the same layer (router: same tool, kind and depth), or all parts of the same size (also turned 90°, ±0.1 mm).
- **Shear:** slant the selection by an angle, horizontally and vertically, with a live preview, under *Rotate and mirror*. Circles and arcs become line segments; images can't be sheared.
- **Convert to image:** selected vectors become a grayscale image for engraving, with resolution, line width and fill options and a preview. The originals are removed (Undo brings them back) or kept if you choose.
- **Print & Cut (laser only):** align the design to a printed sheet with two registration marks. Select the two marks, jog to each printed mark, read the position (or type it in), and the whole bed is moved and rotated to match. Wrong or swapped marks and marks that are too close are refused. The window never turns the laser on: for aiming it points you to a red-dot pointer or the existing hold-to-fire test at low power, clearly marked.

These tools have only had a first test on one machine. For Start point and Print & Cut in particular, test on scrap first.

The fits of the new boxes have only had a first test: cut a small test piece first.

The test card has only had a first test on one machine: test on scrap first.

**Improved**
- **Legal notices:** the About window now shows the copyright and that there is no warranty, as the GPL asks for. The privacy policy now covers the bug report, and the licence list is up to date.
- **Simpler layout:** one clear way from the drawing to the machine.
  - **To machine** replaces *Generate G-code*: it turns the drawing into the job and shows it in the simulation. The machine only starts when you click Start.
  - **Job bar:** state, progress, *To machine*, Start, Pause and Stop are always visible on the right in Design, whichever tab is open. While a job runs, a Stop button also shows at the top in every main tab.
  - **Warning before Start:** if the drawing or the settings changed after the job was made, you can rebuild the job, start the old version or cancel.
  - **First start:** the machine wizard opens by itself once if no machine has been chosen.
  - **Right side:** the tabs are now called *Object*, *Job* and *Machine* in every mode. Pocket strategy, feed in curves and arc fitting apply to all shapes and moved to *Job*. Finish allowance, milling direction and lead-in/out are under *Advanced*. Loading G-code moved to *Job*. Macros, spindle drive (VFD) and holding tabs start closed like probing, workshop and gamepad.
  - **Console:** starts closed and shows the latest message in one line. It still opens by itself on errors, and stays the way you leave it.
  - **Main tabs:** *Design*, *Simulation*, *Library* and *Set up*; settings ($$), board flashing and wiring are sub-tabs of *Set up*.
  - **Find a command:** Ctrl+K (Cmd+K on Mac) or the magnifier: type a name and press Enter.
  - **Toolbar:** import, open, save and export are in a *File* menu, and *Delete everything* moved there, away from everyday buttons.
- **Generator windows:** all generators, the QR code and the test cards now share one layout: the same size, fields on the left with their own scrolling, a larger preview on the right that stays in view, and Cancel and *Place on bed* always visible at the bottom right (*Apply changes* when editing). Enter in a field confirms and Esc cancels everywhere. Clicking beside a generator window no longer closes it, so your input isn't lost by accident.
- **Generator menu:** the long list is now a board with three columns (boxes and storage, names and decoration, workshop and technology), so it always fits on the screen. All generator icons were redrawn in one style, and the generator windows use the same icons instead of system emoji.
- **Icons everywhere:** system emoji across the whole program (tabs, buttons, windows, messages) are now replaced by our own icons that look the same on Windows, Mac and Linux. In dropdown lists, which cannot show graphics, the emoji is left out. The *Edit* and *Extras* menus are boards with columns like the generators, and all pop-out menus use the same icon tiles.

**Fixed**
- **Wiring page:** 20 pin descriptions (such as optocoupler or door guard) stayed in German in every language. They are now translated.
- **Giant warning sign in generators:** icons inside a preview were stretched to the preview size, for example in the candy holder.
- **Shortcuts behind open windows:** keys such as Del could reach the drawing behind an open window when no field had the focus.
- **Rotary and "Take over as job":** the simulation button could load the flattened preview as the job for round rotary parts. It now always builds the real G-code from the drawing.

**Security**
- **Libraries updated:** a security check of the Rust libraries reported problems in the ZIP library used by the updater and in the certificate check for internet connections. Both are updated; the check now reports no known vulnerabilities.

## 0.4.2 Beta

**New**
- **Candy holder generator (laser, router):** small refillable layered wooden tags for chocolates or sweets. It reuses the theme,
  shapes, toppers and decorations of the decoration ornament. Set height, material thickness, a round praline (diameter) or a
  small bar (width and height), filling depth, clearance, up to 6 openings, a ribbon hole or ring, and a name or greeting as
  engraving. The number of middle layers follows from filling depth and material thickness and is shown in the dialog, with a
  live preview of all layers. Parts are placed side by side and labelled, with cut and engrave on the right layers; on a router the
  text is a pocket or on the line. Optional retaining bar: the pocket is taller than the window, so the filling goes in through the
  window, drops behind the bar and stays in. Checks use the real outline, not the bounding box: opening too large, too close to
  the edge, thin walls (recommended 2 × material), ribbon hole hitting the opening, with a suggested height when a larger
  shape would fit. The dialog notes that unpackaged food shouldn't touch cut wood directly; it makes no food-safety claim.
  A second construction, and the default, is a one-piece folding strip for the laser: front, bend zone, floor, bend zone and back. It
  folds into a tent and is tied at the top through both holes, so it's refilled by untying the ribbon. Optional side bars glue
  onto marked lines on the floor. The side view of the folded tent is shown, and the checks cover whether the filling fits inside and
  whether the bend is too tight. *Edit with generator* works too. Not yet cut or bent on a real machine: cut a test piece to check
  the fit and the bend zones.
- **Folding box generator (laser):** a one-piece box for thin cardboard that closes without glue: a tuck-end box with flaps at
  the top and bottom, or a tray with a fold-over lid. It sets inside or outside sizes, cardboard thickness, flap length and
  clearance, with a barbed locking tab, a window and a hang hole as options. Panels are offset by the material thickness at the
  folds, and flaps are narrower than their opening with chamfered corners. Flaps too long to fit are shortened with a message,
  and impossible values are refused. Fold lines get their own low-power layer, created or reused automatically and always
  burned before the cuts, even if that layer is moved down the list. They can also be output as perforation on a separate
  layer. On a router they are only scored shallowly; plasma mode refuses the generator and leaves fold lines out of the
  G-code. *Edit with generator* works here too. Not yet cut and folded on real cardboard: test the fit first.
- **Relief from an image (router):** importing a PNG, JPG, BMP, GIF or WEBP now also offers *Relief for the router*: brightness
  becomes height. A dialog with a live 3D view sets width and height (aspect ratio kept), max. relief depth, the base left
  under the relief, invert, smoothing, contrast, gamma, a flat border and a soft fade to the top surface or the deepest level.
  Grid size is limited and the full grid is calculated in the background, so large photos don't freeze the app. The dialog says
  plainly that a normal photo gives a height image, not a true 3D shape; depth maps and grayscale reliefs work best.
- **Relief from shapes (router):** selected closed shapes (text, logos) become a raised relief: flat with a rounded or sloped
  edge, or a dome/pillow whose height grows with the distance to the contour, up to a max. height. Holes in letters stay holes.
  Available in the edit toolbar and the right-click menu.
- Both reliefs continue in the normal 3D milling dialog with the same roughing, finishing, material-removal view, setup sheet and
  warnings as an STL model. Z 0 stays on the top surface and the paths never go below the chosen depth. New warnings: finishing
  tool isn't a ball nose, no finishing selected, or the ball nose is too coarse for the detail (with the share of the area
  it can't reach). The existing warning for flutes shorter than the depth applies too.
- **OBJ import:** 3D models as OBJ open next to STL, 3MF and STEP. Polygons are split into triangles, negative indices work,
  and materials and textures are ignored. Damaged or oversized files (limit 5 million triangles) give a clear message.
- **Machine limits checked before job start (GRBL family):** on Start, the app works out the X/Y/Z extents of exactly the lines
  it is about to send (rapids and arcs included) and compares them with `$130`–`$132`, using the work offset from the status
  report. If the job leaves the limits, Start is blocked with a red message naming the axes and how far over they are; the
  only way past it is a deliberate *Start anyway* in that window, for controllers whose settings are wrong. Machine space
  isn't assumed to be negative: the range is derived from the current position and `$23`. If limits or position are unknown
  (not homed, `$22` off, settings not read), or the job contains something that can't be calculated (G92, G10, another
  G54–G59, G28/G30, probing), the app warns instead of blocking. A job wider than the travel is always reported.
- **Close vectors:** a new command (edit toolbar and right-click menu) joins open paths with small gaps into closed contours,
  for the selection or the whole project. The largest gap is adjustable (default 0.1 mm). Points aren't moved: only the
  gap is bridged with a straight piece. It reports how many contours were made, selects what stayed open and shows how far
  apart those ends are. One undo step.
- **USB search for GRBL controllers:** a new compass button next to the port list looks for a GRBL controller on all free USB
  ports and baud rates, only when you start it (opening a port can restart a board, so the window warns first). It sends only
  `?` and accepts only a valid status or welcome line. Connected ports are skipped, it doesn't run during a job, and it can be
  cancelled. Choosing a result fills in port and baud and connects the normal way; a machine already connected stays connected.
- **Keep-out zones for clamps (milling):** turn a drawn rectangle or circle into a keep-out zone with its clamp height and a
  margin. Zones are saved in the project, shown in red in the drawing and simulation, and are never cut or exported. In the
  generated G-code, rapid moves that cross a zone first raise Z to clamp height plus margin (cutter radius included) and go
  back down afterwards. Cutting moves into a zone can't be avoided automatically, so they stay as they are and produce a
  warning naming the shape. Loaded G-code files aren't changed, and zones are ignored with a rotary axis (with a message).
- **Setup sheet:** a new button shows an overview for the operator at the machine: tools (number, diameter, type, length), stock
  size, estimated run time, zero point (corner or centre, Z reference, active G54–G59), operations in order with depth and feed,
  tool changes, keep-out zones, warnings and a small picture of the job. Print it or save it as a standalone HTML file.

**Improved**
- **Sharper and smoother 3D view and Simulation:** the milling result no longer looks pixelated, and both views need far less
  from the graphics card. The 3D view uses every cell of a finer grid, and the material view in the Simulation tab has three
  times as many cells and draws at full Retina resolution. The cutter's real position is used instead of being rounded to
  the grid, so round holes stay round, and walls follow their direction instead of forming a sawtooth. Flat areas are drawn with
  few triangles, each grid point is only calculated once, the Simulation no longer copies its picture every frame, and the
  3D view only redraws when something changes.
- **3D finishing near steep edges:** the finishing paths add points where the surface rises sharply, so that the straight line
  between two points can't cut into a steep wall. Applies to every 3D model, not just reliefs.
- **Run time estimate includes acceleration:** the simulation and cost calculator now plan the job like GRBL does, with
  `$110`–`$112`, `$120`–`$122`, corner speed from `$11`, arcs from `$12` and the controller's small look-ahead buffer. It's
  still an estimate, but much closer on jobs with many short segments and arcs. Offline it uses the last values read
  from the machine, otherwise defaults; the simulation shows which. The laser preview's darkness still uses the programmed
  feed, and G-code output is unchanged.

## 0.4.1 Beta

**New**
- **Camera on the machine head: crosshair, offset and camera zero point:** the camera window has a new *Crosshair* button.
  It draws a crosshair over the live image; if the lens isn't centred, you can move its centre by clicking in the image,
  and it stays on the same image spot when you rotate or mirror. Enter the camera offset (X/Y in mm from cutter or laser
  to the crosshair) or use the *Measure offset* assistant: make a mark, drive the crosshair onto it, and the app
  calculates the offset. *Set camera zero point* makes the spot under the crosshair X0 Y0 in the active coordinate
  system with `G10 L20 P0` (G54–G59 stay correct, no G92, Z is never touched). By default the machine doesn't move at
  all; driving the tool there is an option that shows the exact distance first, raises Z first and sets zero only if the
  head really arrived. Locked during a job, on alarm and when not connected; GRBL family only. Warns if the offset is 0
  or not set.
- **Material profiles for milling:** the milling parameters now have a dropdown that applies a saved profile or a
  material from the database to the selected shapes with one click. Manage your own profiles (name, feed, spindle speed,
  depth per pass, optional plunge feed, tool and cutter diameter) in the material database window. The values are stored
  per shape; the tool stays untouched, so other shapes using it don't change. Shapes without a profile produce the same
  G-code as before. Feed and speed are limited to the machine limits in the tool settings, depth per pass to the flute
  length, and a profile made for another cutter diameter asks first. If the shape's tool is swapped or its diameter
  changed later, the tool's own values are used again with a warning. Profiles are part of the tool library backup, and
  imported values are checked. Extra operations with another tool, facing and 3D toolpaths keep the tool's values.
- **Edit generated parts again:** right-click a part made by a generator and choose *Edit with generator*. The same
  dialog opens with the values used last time; on OK the new parts replace the old ones at the same position, and one
  undo brings the old state back. Cancel changes nothing. Works for boxes, birdhouses, ornaments (both kinds), names,
  gears, hinges, scales, joints, shelves, dividers, vents, birth letters, letter toppers, puzzles, word tiles, shadow
  boxes, mandalas and material tests, also after saving and reopening a project (projects from older versions keep
  working, their parts just don't have the entry). If the whole set was rotated, the new parts are rotated too. Milling
  mode, depth, tool, laser layer, plasma cut and tabs set by hand are kept. Before parts changed by hand (points moved,
  scaled, deleted, moved on their own, ungrouped) are overwritten, a message lists what will be lost. Copies count as
  their own set. QR codes get the same menu entry for their existing edit dialog.

**Security**
- QR code and material test dialogs now check stored values before showing them, so a manipulated project file or
  settings file can't place markup in these dialogs.

## 0.4.0 Beta

**New**
- **Box dividers** (generators): slotted egg-crate inserts that split a box or drawer into compartments. Enter inside or
  outside sizes (or take them from the last box generator box), material, number of compartments or own compartment
  sizes such as `40; 60; *`, slot clearance, kerf or cutter diameter, and an optional lower divider height. All slots go
  to half height, so all top edges end flush. Optional outer frame with half-lap corners and a base plate. Live preview
  from above and of all parts; parts are placed side by side on the bed and labelled. For the router, slot corners get
  dogbones or T-bones. Clear messages for too many compartments, a slot wider than the part, a cutter wider than the
  slots and more.

## 0.3.9 Beta

**New**
- **Rotary axis for other stock shapes:** new *Stock shape* setting in the Rotary section (laser and milling): round,
  square/rectangular, polygon (across flats) or cone (diameter at start and end, length).
  - **Square and polygon:** the faces lie side by side in the blue band with their A angle. Each face is worked flat:
    the A axis turns to the face, then normal X/Y/Z moves with Z measured from the face (arcs stay arcs, feed unchanged;
    faces of different height are compensated). Before every turn Z rises above the highest corner. A cut that runs
    over an edge is refused. Chuck and own A axis only – rollers and the Y/X connector are refused with a clear message.
  - **Cone:** the band follows the diameter, the wrap uses the local diameter and Z follows the slope. Chuck only.
  - The simulation draws the real stock shape and colours by depth below the real surface, and the live material
    removal works on the real body: flat faces with sharp corners, cone with the slope (the tool only acts on the face
    it stands on; cutting into the neighbouring face at a corner is not simulated). The 3D preview on the part and 3D
    milling from STL still need round stock: they say so instead of showing a wrong result.
- **Gamepad control** (Xbox, PlayStation, generic; machine tab → *Gamepad*, off by default): left stick drives X/Y,
  right stick drives Z (or assign buttons), speed follows the stick, with an adjustable dead zone and four speed
  steps on the D-pad. The machine moves only while the dead-man button (default LB/L1) is held, and stops at once on
  release (GRBL jogging with short steps, then jog cancel 0x85). Nothing moves during a job or tool change, on alarm,
  while a dialog is open, or when the window loses focus; losing the gamepad or the connection also stops it. The bed
  limit of the jog buttons applies. Buttons for zero point, homing, start/pause/resume and stop can be assigned; a job
  only starts after a confirmation on screen. Live view of the pressed buttons and sticks. GRBL machines only for driving.
  Controllers are read natively (gilrs), because the window on macOS may not report them.
- **Coordinate systems G54–G59** (GRBL family, machine tab → *Status & position*): a dropdown shows the system the
  controller really reports (`$G`), plus a *Zero here* button (X, Y and Z). Locked during a job (also when paused), while
  probing, during a tool change and on alarm. M30 and every reset silently put GRBL back on G54: a system you chose is
  set again afterwards, and a job does not start if that fails. The console and macros count as choosing a system.
- **Macro buttons** (machine tab → *Macros*): your own buttons with multi-line G-code, e.g. a park position. Lines are
  sent one by one, each waiting for the answer; the first error stops the macro, and clicking the running button cancels
  it (feed hold, then reset). Locked during a job (also when paused), on alarm, while probing or during a tool change.
  The first run, and the first run after a change or import, shows what will be sent and asks. Hovering a button also
  shows its lines. Characters GRBL would swallow on the way (`?`, `!`, `~`, umlauts) are refused when saving. Export and
  import as a file.
- **Cut direction per operation** (milling parameters and extra operations): *Default*, *Climb* or *Conventional*, for
  contours, circles, arcs, pockets, chamfers and rest machining, including tabs and finishing passes. *Default* changes
  nothing in existing jobs. Zigzag pockets alternate by nature, so the choice applies to their walls only; adaptive pockets
  stay climb (with a warning); threads, facing, V-carve, lines and open paths have no side and are not affected.
- **Lead-in and lead-out for milled contours** (milling parameters, off by default): for closed outside and inside
  contours and circles, as a tangent arc or a 45° line with its own length or radius. The cutter plunges in the waste (also
  as a ramp) instead of on the contour, which avoids the plunge mark. Each depth pass then runs on its own with a retract
  in between. The lead stays outside the part (inside mode: in the hole) and keeps clear of other shapes; a place with
  room is searched, then half the length is tried, and if nothing fits there is a warning and the contour is cut without.
  Works with tabs and ramps. Finishing passes still enter on the roughing path; with lead-out they return to it before
  lifting.
- **Arc fitting** (milling parameters, off by default): runs of short G1 pieces at constant Z become real G2/G3 arcs, so
  the machine stops stuttering on round shapes. Tolerance adjustable (default 0.01 mm); the new path never leaves it.
  Straight runs, corners and low-poly shapes stay as they are, feed changes are kept, the console reports the saved lines.
  Milling only, and off while the rotary axis is on.

**Fixed**
- **Zero point in the wrong coordinate system:** the zero buttons, the gamepad and the probe routines always wrote to
  G54 (`G10 L20 P1`). They now write to the active system (`P0`).
- **Job resume forced G54:** a resumed job that does not choose a system itself now stays in the active one.
- **Vector export with thousands of points:** round holes that are stored as many points (generators, imports, traced
  shapes) are now exported as one real circle, and curves in a contour as real arcs in the same path (SVG, DXF). Deviation
  at most 0.02 mm. PDF and PLT stay fine line pieces.

## 0.3.8 Beta

**New**
- **Install guide** in the README (English and German): macOS, Windows and Linux – on Linux the AppImage goes
  into the app menu with an icon, plus .deb/.rpm and the serial port group (`dialout`, on Arch/CachyOS `uucp`).

**Fixed**
- **Linux: dropdowns** are drawn by CNC Craft itself – before, GTK drew them as grey boxes with the text cut off
  at the top and bottom (seen on CachyOS / KDE).
- **Linux: smeared, too bold text** – CNC Craft now brings its own interface fonts on Linux (Open Sans and
  Roboto Mono, already in the app). Before, Linux often fell back to a font with only a regular weight and drew
  bold text by thickening it.

## 0.3.7 Beta

0.3.6 was not published as a release (the macOS builds could not run), so 0.3.7 also brings everything from 0.3.6 below.

**New**
- **Light mode:** the new ☀️ / 🌙 button at the top right switches between dark and light. The choice is kept.
  The design area, panels and dialogs turn light; path colours become stronger so they stay easy to see on white.
  Simulation, 3D view and previews keep their dark background.

**Fixed**
- **Linux: black window or garbled text** on some systems (e.g. Debian, CachyOS, NVIDIA graphics). WebKitGTK's
  DMA-BUF renderer is now turned off at start, unless the variable `WEBKIT_DISABLE_DMABUF_RENDERER` is already set. Dropdowns no
  longer show up as empty white boxes with a light GTK theme.
- **Linux: far too many ports in the list** – the onboard serial ports `/dev/ttyS0 … ttyS31` that every Linux PC
  reports are hidden now (real serial cards and all USB boards stay).

**Improved**
- **📡 network search is always visible** next to the port list for GRBL machines; clicking it switches to
  *Network* by itself (before, the button only showed up after choosing *Network* first).

## 0.3.6 Beta

**New**
- **More materials and a better look:** the material view (toolbar 🪵, 3D view, 3D milling, simulation) now has
  29 materials in groups – wood (birch, beech, oak, walnut, plywood, MDF, cork), plastic (acrylic black/white/
  clear/red, engraving laminate, POM, HDPE, PVC foam board, XPS), metal (aluminium raw, E6/EV1 silver anodized,
  E6/C4 brown anodized, black anodized, brass, copper, steel, stainless steel) and other (PCB, leather, slate,
  granite, cardboard). New surfaces: brushed metal, matt anodized, MDF, cork, granite, foam. Milled areas show what
  is underneath: anodized aluminium turns bare silver, engraving laminate shows its second colour, PCB shows FR4,
  plywood shows its layers. The simulation uses the real surface image and gives metal and acrylic a shine.
- **Cutting data:** copper, stainless steel and fibre composite (GRP/CFRP) added to the material database.
- **Material removal live in the simulation (router):** the *Simulation* tab can now show the stock being milled
  away while the G-code plays – with the real cutter shape (end mill, ball, bull nose, V-bit, drill), shank,
  collet nut and spindle at the current position. Works with play, pause, step and jumping back and forth
  (snapshots), and live during the real job. Drawn on the graphics card, smooth even with large jobs. The stock size
  comes from the stock settings, the thickness is found automatically (cut-throughs stay open) or can be typed in.
  The cutter per section is read from the G-code comments (tool library name, or `D=…`).
  Toggle *Material* / *Only paths* in the toolbar.
  - **Laser:** burn marks on the material, darker with more energy (power ÷ speed), and cuts that go through once
    there is enough energy for the material thickness (from the laser layer) – with laser head and beam.
  - **Plasma:** the kerf (from the plasma cut settings) goes through the sheet, with heat tint next to it – with
    torch and arc.
  - **Rotary axis:** milling and laser work are shown on the round part. Like on the machine, the part turns while
    the cutter / laser head stays on top.
- **Collision warnings in the simulation:** a rapid move (G0) or a move with the spindle off that goes into
  material, a shank touching material above the cutting edge, or the collet nut touching the stock is listed with
  its G-code line – click it to jump there.
- **Rotary axis for milling:** the *Rotary* section (tab *Cut*) now also works on the router – engrave,
  contours, pockets, V-carve and drilling on a round part clamped in a chuck. Draw on the unrolled surface as with
  the laser (blue band = circumference); Y becomes the A axis in degrees (or Y travel on the Y port). Arcs are split
  into short lines, Z = 0 is the top of the part with the tool above the axis centre, and a warning appears if the
  depth reaches the centre. The 3D preview shows the **milling result on the round part** (from the real G-code).
- **3D models (STL) on the rotary axis:** with the rotary axis switched on, *3D milling* gets a choice
  *Flat / All around / From several sides*.
  - **All around** (4th axis simultaneous): the part turns while the tool cuts from above. Roughing in layers from
    the outside in (lines along the axis, lines that would only cut air are skipped), finishing as lines along the
    axis or as a spiral all around. A core of chosen diameter always stays; the stock beyond both ends holds the
    part. Preview: the milling result on the round part. Pick which model axis lies on the rotary axis and the length.
  - **From several sides** (indexing, 2–12 sides, needs a separate A axis): the model is milled from above like
    normal 3D milling, side by side; in between the A axis turns at safe height. The round blank above the model
    is roughed from its real top, and a core around the axis stays and holds the part.
  - Calculated in the app core like normal 3D milling (about 3 s for 200,000 triangles all around).
- **Simulation with the rotary axis in 3D:** jobs for the rotary axis are no longer shown flat (unrolled) but
  wrapped around the round part – the blank is drawn as a wireframe cylinder with its axis, the paths sit where the
  tool touches the part, coloured by depth below the surface; rapid moves go around at safe height. Works for the
  current design (rotary switched on) and for loaded G-code with an A axis (also milling from several sides and
  the laser roller rotary). The info panel shows the diameter and the A range. The G-code reader of the
  simulation now understands the A axis (rotation counts for the time estimate).
- **Rotary axis along X or Y, direction of rotation:** new settings in the *Rotary* section (laser and milling):
  *Rotary axis lies along X / along Y* and *Reverse direction of rotation*. Along Y, Y is along the part and X goes
  around – the blue band stands upright, the rotary sits on the X connector instead of Y (or on its own A axis,
  which then turns about Y), and the frame moves along Y. Internally everything is calculated as along X and turned
  by 90° (a rotation, not a mirror), so G-code, 3D preview, 3D milling from STL (all around / several sides) and
  the simulation work the same in both layouts. *Reverse* is for a rotary that turns the other way round (text or
  the part would otherwise come out mirrored). The setup hints adapt (X 0 above the axis centre when along Y).
- **Text in the shadow box:** a name or saying (two lines possible, any font) either *standing in front* – the letters
  stand in the front layer on a thin bar from edge to edge (one bar per line), in the sky above the landscape – or
  *engraved at the back* on the back plate. The text sits below the moon/sun and the stars keep clear of it; with a
  single-line font it is engraved as a line. Tests check the front layer stays one piece with the letters in it.
- **Decorations for every season:** the *Christmas ornament generator* is now the *Decoration ornament* generator,
  and it, the *3D slot ornament* and the *Shadow box* get a **Theme**: Christmas, Easter, Halloween, Spring, Summer,
  Autumn, Love (Valentine's, Mother's Day, wedding) or all. The theme picks matching shapes, decorations, toppers
  and landscapes. New shapes (all drawn for CNC Craft): egg, bunny, pumpkin, ghost, bat, flower, butterfly, sun,
  shell, maple leaf, acorn, mushroom – the text field is found automatically as the biggest rectangle that fits.
  New cut-out decorations: eggs, flowers, bats, pumpkins, leaves, suns, butterflies. New toppers: bunny ears, witch
  hat, cat ears, leaves, flower. New landscapes: Easter (eggs with zigzag band, tulips, flowers), Spring (tulips,
  flowers, trees), Summer (palms), Autumn (leafy trees, mushrooms with spots), Halloween (gravestones with a cross,
  bare trees, pumpkins with glowing faces). Shadow box: outlines egg, pumpkin and ghost, and a sky to match the
  theme (stars and crescent moon, bats and full moon, butterflies and sun …). Shapes too narrow for a hanging hole
  get a small ring on top instead. Tests check every theme lists only existing parts, every part belongs to a theme,
  and every theme as a two-layer ornament, shadow box and slot ornament stays one piece per part.
- **3D slot ornament** (Generators): two identical parts – one with a slot from the top, one from the bottom –
  slotted together crosswise make a three-dimensional snowflake, fir tree, star, bauble, bell or heart. Slot width =
  material thickness + adjustable clearance; cut-out decorations keep their distance to the slot, optional engraved
  line along the edge, hanging hole (or ring) in the part whose top stays whole. Tests check that both parts are one
  piece each and the slots meet exactly in the middle.
- ***Christmas ornament generator*: paper-cut style, toppers and gifts.** *Frame only* gives a one-piece frame with
  the name standing on its bar and a landscape at the bottom – no back plate. New *Topper* on top of any shape:
  antlers, bow or cap (the hanging hole stays in the shape). New landscape *Gifts*: presents with ribbon and bow,
  mixed with fir trees.
- **Word tile ornament** (Generators): names laid into each other like a small crossword on letter tiles with
  points (English, German or none) – the layout is found automatically (most compact of many tries, 🎲 for another
  one). `<3` gives a heart tile that can cross too. Three parts to glue: round or square back plate with hanging
  hole, frame with a wavy footer where family name and year are engraved, and the tiles – cut out separately (guide
  lines on the back plate show where they go) or engraved directly on the back plate. Tests check that every row of
  tiles is exactly one of the names, that the tiles fit above the footer without overlapping, and that both plates
  are one piece.
- **Shadow box / light arch** (Generators): several layers with a winter landscape one behind the other – hills, fir
  trees and little houses whose windows and doors are cut out so an LED string behind shines through; big in front,
  smaller and higher towards the back for depth. Outline arch, bell, bauble, heart or Christmas tree, 1–6 layers,
  frame width, new landscape with 🎲. Back plate with stars and moon (engraved or cut out), optional bow on top and a
  hole for the LED cable. Optional stand: a base plate with slots, every layer has two tabs that fit exactly
  (material thickness and gap between layers adjustable). Tests check that every layer is one piece with a window,
  all layers line up, and the tabs fit the slots.
- ***Christmas ornament generator*: two layers, arch shape, vertical name.** *Two layers* makes a frame with the
  name standing on a thin bar (one bar per text line, so "Merry / Christmas" works) and a landscape at the bottom
  (hills, fir trees or a village), plus a full back plate to paint or stain – decorations are engraved on the back
  plate and show through the window. New shape *arch* (tag with a round top) and *Name vertical*.
- **Ask before closing:** closing the window or quitting (Cmd+Q, Alt+F4) or opening another project with unsaved
  changes now asks "Save / Don't save / Cancel". The window title shows "●" while there are unsaved changes.
- **Crash recovery:** while there are unsaved changes, the project is saved automatically every 90 seconds to the
  app data folder (not next to your file). If CNC Craft crashes or is killed, the next start offers to restore it.
- **Report a bug from inside the app** (ⓘ → "Report a bug"): title, area, severity, what happened, steps and what
  you expected. Version, system, machine/board/firmware and the last 50 console lines can be sent along (each can be
  unticked, with a preview). IP and MAC addresses, Wi-Fi names and passwords, host names and user names in file
  paths are removed automatically. CNC Craft sends nothing itself: it opens the GitHub bug form in your browser with
  all fields filled in, and you submit it there. "Copy" puts the whole report on the clipboard as a fallback.

**Fixed**
- **Rotary feed rate:** with an A axis the controller reads F as degrees per minute, so rotary jobs ran much
  slower (or, on the Y port, slightly faster) than set. CNC Craft now sets F for every move so the speed on the
  surface matches the layer/tool setting.
- **Quitting with Cmd+Q (macOS)** now also stops a running job safely (laser/spindle off), like closing the window.

**Improved**
- **README and website:** feature lists updated (material simulation, rotary milling, 29 materials, new
  generators, crash recovery, bug report), "New in 0.3.6" on the website with pictures of the material simulation
  and the three new generators, gallery of all 17 generators.
- **GitHub:** issue forms for bug reports (with a "Safety" level for machines that moved unexpectedly or did not
  stop), feature requests, missing boards/machines and translations; questions and project pictures go to
  Discussions. New `CONTRIBUTING.md`, `SECURITY.md` (report security problems privately) and a pull request checklist.

## 0.3.5 Beta

**New**
- **Export drawing as SVG, DXF, PDF or PLT** (new ⤴ button in the file toolbar, Ctrl+E, or right-click → Export):
  the selection – or everything if nothing is selected. SVG in real mm size with one Inkscape layer per laser layer
  (name and colour), groups kept as groups, circles and arcs stay true curves, pictures embedded. DXF R12 (ASCII, mm)
  with LINE, ARC, CIRCLE and POLYLINE, one DXF layer per laser layer (router: per milling type) with a matching
  colour. PDF (one page in drawing size, lines only) and PLT/HPGL for cutting plotters (one pen per layer). DXF, PDF
  and PLT cannot hold pictures – they are skipped with a note.
- **Right-click menu on the canvas:** on a shape or selection – cut, copy, paste, duplicate, delete, group/ungroup,
  bring to front/send to back, rotate/mirror, align, union/subtract/intersect, offset, convert to path, laser layer
  (router: milling type) and export selection; on the empty canvas – paste, import, select all, export everything,
  show everything. Shortcuts are shown next to the entries, entries that do not fit are greyed out, works with the
  arrow keys, Enter and Escape. A right-click while drawing still finishes the line or cancels as before.
- **Birth letter generator** (Generators): a big wooden letter with the baby's name, birth date, time, length and
  weight. Name, date and birth data (with clock, ruler, weight and little-feet symbols) are placed inside the letter
  automatically, up to three own pictures (PNG, JPG or SVG – e.g. animal line drawings) as large as they fit, and
  small motifs (hearts, stars, leaves, flowers, butterflies) fill the rest. "Make the letter thicker" turns any font
  into a chunky letter with round corners. Outline on the cutting layer, name on the fill layer, small texts in
  single-line font and symbols on the weakest line layer, pictures as image engraving.
- **Images:** SVG files can now be loaded as pictures (rendered sharp at 1600 px).
- **Gear generator** (Generators): real involute spur gears to laser or mill – number of teeth, module, pressure
  angle (20° default), backlash and profile shift (with a hint when few teeth would be undercut). Centre hole: none,
  round bore, bore with keyway (width and depth from DIN 6885-1 for 6–110 mm shafts, or your own values) or D-flat
  for motor shafts; optional lightening holes. Optionally a matching second gear: the preview shows both meshing with
  the centre distance and ratio, on the bed they are placed side by side. Router mode warns when the cutter is wider
  than the tooth gaps and points to Dogbones for square keyway corners.
  Also in the gear generator: **racks** (same module and pressure angle, optionally with a matching pinion shown in
  mesh), **timing belt pulleys** (GT2, HTD 3M, HTD 5M, T5 – outside diameter from the belt pitch, optional flanges to
  glue on) and **chain sprockets** for roller chains (ISO 606 sizes 04C … 12B and bicycle chain, roller seats with
  free roller entry). Pulleys and sprockets get the same bore, keyway, D-flat and lightening hole options.
- **Living hinge generator** (Generators): cut pattern that lets a flat sheet of plywood or MDF bend – straight cuts,
  waves or slots, staggered row by row with bridges, always with a solid edge at top and bottom. Set panel size (or
  pattern only), hinge zone width, spacing, cut length and bridge, or let it suggest values from the material
  thickness. Shows how tight it bends (inner radius for 90° and 180°) and the total cut length, and warns about too
  thin strips, too short bridges or a cutter that is too wide in router mode.
- **Ruler & clock face generator** (Generators): ruler in mm (ticks every 1/5/10 mm, numbers in cm) or inch
  (1/16"), with optional hanging hole; protractor (half circle, 1°/5°/10° ticks, numbers every 10°, centre cross);
  clock face (60 minute ticks, 12 hour marks, numbers 1–12, Roman numerals or none, hole for the clock movement).
  Ticks and numbers go to the weakest line layer to engrave (numbers in single-line font), the outline to the
  strongest line layer to cut.
- **Wood joints generator** (Generators): two boards that fit exactly – finger joints for a corner (odd number of
  sections, dogbones or hidden T-bones in the inside corners) or a flat dovetail to join panels edge to edge (e.g.
  bigger than the bed; outer corners rounded a bit more than the cutter radius, so no dogbones are needed). The
  cutter diameter comes from the active tool (0 for the laser), clearance is split between both parts.
- **Slot-together shelf generator** (Generators): two side panels and 2–10 shelves with cross slots (half the depth
  each) that plug together without glue or screws. Slot width = material thickness + clearance, dogbones in the slot
  bottoms for the router, optional arch at the bottom so the shelf stands on two feet. Shows a front view and lays
  all parts out in rows across the bed width; warns when they do not fit on the bed.
- **Vent grille generator** (Generators): rectangle (with corner radius) or circle filled with honeycomb, round holes,
  squares or slots; set hole size, web and an edge without holes. Only whole holes are used and the pattern is
  centred. Optional plate outline and mounting holes; shows the open area in percent and warns when the cutter is
  bigger than the holes.

**Improved**
- **Translations:** 175 texts (settings, GRBL messages, spindle) that were only in English and German are now
  also in French, Spanish, Italian, Dutch and Polish.
- **README (English and German):** the feature list is complete again and grouped by area – design & import with
  all generators, router CAM, laser, plasma, simulation, machine control, setup help (wiring diagrams for all 10
  boards) – plus four more screenshots (image engraving, material view, shape tools, several beds).
- **Website (English and German):** "New in 0.3.5" with a picture gallery of all 14 generators instead of the old
  0.3.0 video, new feature cards for generators, export and 3D milling, router CAM and simulation cards updated.

## 0.3.4 Beta

**New**
- **Puzzle generator** (Generators): jigsaw cut lines with real tabs (neck and round head, drawn for CNC Craft) –
  every piece looks different, neighbouring pieces always share the same edge so they fit exactly. Choose columns
  and rows, tab size, irregularity and a new random pattern (🎲); shape rectangle, rounded rectangle, oval or heart.
  If something is selected – e.g. an imported picture to engrave – the puzzle is laid exactly over it (the preview
  shows the picture under the lines); otherwise it goes to the middle of the bed. The lines go on the cut layer, so
  the picture is engraved first and then cut. Tests check that lines never cross except at the piece corners, that
  the same seed gives the same puzzle, and that lines end at the outline.
- ***Puzzle generator*: load the picture right in the dialog and engrave only inside the puzzle.** *Load picture*
  puts the picture on the bed together with the puzzle (height follows the picture, on the engrave layer).
  *Engrave only inside the puzzle* gives the picture the puzzle outline as a mask – with an oval or heart nothing is
  engraved outside (also works for a picture that was selected before). The preview shows the clipped picture.
- **Letter topper generator** (Extras): every character becomes its own topper – a letter, number or sign in a
  decorative frame, or the whole text on one topper (e.g. *50* for a birthday cake). Frames: oval, circle,
  rectangle, hexagon or heart; edge plain, scalloped, with beads (scallops with small holes) or double (engraved line
  in the ring). Mount: a pointed stick for a cake or flower pot, a hole on top, two holes for a garland, or none.
  Buttons fill in A–Z, a–z or 0–9. The character is sized so it reaches into the ring and is firmly joined to the
  frame; single-line fonts become strokes, *Boldness* thickens thin fonts, and loose bits that would fall out are
  left out with a note. Preview of all toppers, then they are placed on the bed in rows, each as a group. Tests check
  for every frame, edge and mount that each topper is one piece and the holes have enough material around them.
- **Christmas ornament generator** (Extras): a pendant with a name to laser or mill – bauble with cap, star (5–12
  points), Christmas tree, bell, heart or snowflake, all drawn for CNC Craft. The name (with an optional second
  line, e.g. the year) is fitted into the shape and engraved, cut out like a stencil, engraved as a line or made a
  separate part to glue on. Hanger as a hole (placed as high as it fits with enough material around it) or a ring
  on top, optional decorative line along the edge, text size in %. Live preview with the finished size in mm, then
  the ornament is placed on the bed as a group. Tests check closed one-piece outlines, that the hole and the name
  lie inside the shape and that the name stays clear of the hole.
- ***Christmas ornament generator*: name in a band and decorations.** *In a band* cuts a window around the name –
  the letters stay and hang on a thin bar along the baseline, like a lace ornament (loose bits such as the dot on an
  i are left out, with a note). *Decoration* cuts small motifs into the free space around the name: stars,
  snowflakes, little trees, hearts, dots or mixed – evenly spread and mirrored, with enough material between them,
  to the edge, the name and the hanging hole so the ornament stays one piece. Tests check exactly that.
- **Birdhouse generator** (Extras): a nest box from flat panels for laser or CNC – front with entry hole, back,
  two side walls, floor and a two-part pitched roof. Walls and floor hold with finger joints like in the *Box
  generator*. Choose inner width, depth and height, roof pitch (20–60°), roof overhang, material thickness, finger
  width, kerf and the entry hole (26 / 28 / 32 / 34 / 45 mm, with the matching birds); the hole sits just below the
  eaves. Options: perch hole, drainage holes in the floor, vent holes under the eaves, hanging holes in the roof
  overhang, and a front flap for cleaning that swings on pins through the side walls. Live preview of the panels or
  a rotatable 3D view, finished size in mm, then the panels are placed on the bed (each panel with its holes as a
  group). Tests check closed outlines, matching finger joints, that the roof halves lie on the gables and side
  walls without overlapping, and that the entry hole sits inside the front.
- **Ornament (mini birdhouse) in the *Birdhouse generator*:** a second kind next to the nest box – a small hanging
  birdhouse for the Christmas tree or the window (about 25–120 mm). The walls plug into a base plate with tabs (base
  rectangular, rounded, oval or with a wavy edge, adjustable margin – or a finger-jointed floor). A ridge plate sits
  in slots in both gables and carries the hanging loop (ring, arch or point); the two equal roof halves lean against
  it. Entrance as circle, arch, heart or square with any width, optional decorative frame to glue around it and a
  hole for a toothpick perch. Each kind remembers its own values. Tests check closed outlines for every combination,
  that every tab has its slot in the base, that the roof halves touch the ridge plate without overlapping, that the
  loop is free above the roof and that the frame fits around the entrance.
- **Plug-in roof and many more shapes in the *Birdhouse generator*:** the roof no longer needs glue – tabs on the
  gable slopes go through slots in both roof halves (nest box and ornament; with the cleaning flap only the back
  gable has tabs). New decorative roof edges at the eaves (scallops, points, teeth, waves, petals, scallops with
  holes) with an adjustable pattern count. Ornament: more hangers on the ridge (heart, star, crown, wings, fir tree
  besides ring, arch and point), more entrance shapes (triangle, pentagon, star, diamond, flower, leaf, fir tree,
  clover) and more base plates (circle, flower, rosette, notched or concave corners). All shapes are drawn for
  CNC Craft. Tests check that every roof slot sits on a gable tab through the full roof thickness and that all
  shapes give closed outlines with their holes inside.
- **Connected names with score lines in the *Name generator*:** where letters overlap (negative letter spacing,
  script fonts), the edge of the upper letter is kept as a fine engraving line (weakest line layer), so the name is
  cut as one piece but still reads clearly – also where the symbols touch the name. New: *Finished width* in mm
  (the lettering is scaled to exactly that width), *Boldness* (thickens thin fonts, the holes of o, a, e stay open),
  *engrave as line* for the name inside an outline, ten new symbols drawn for CNC Craft (cat, dog, fish, bird,
  butterfly, bunny, crown, music note, bone, anchor) and your own symbol from an SVG file. Tests check that score
  lines lie inside the part and hidden edges are left out.
- **As many symbols as you like in the *Name generator*:** instead of one symbol in front and one behind, the symbols
  are shown as a picture grid – click to add, drag them in the preview to any place (on top of the name, above,
  below), set size and rotation, remove them again. Each symbol is merged into the one-piece outline and gets score
  lines where it covers the name. Symbols at the end stay at the end when the name gets longer; old settings with
  front/back symbols are taken over.
- **3D view in the *Box generator*:** shows the finished box built from the panels – drag to rotate, mouse wheel to
  zoom, double-click to reset. *Pull apart* moves the panels away from each other so you can see how the finger
  joints, dividers, ramps and drawers fit. Works for every box type (the round box shows its bent wall as a plain
  surface). Tests check that every panel has its place and no panel sits inside another.
- **Three more box types in the *Box generator*:** *Polygon box* (5–12 sides, hexagon by default – walls with tabs in
  slots of the bottom plate, lift-off lid), *Dice tower* (open at the top, three sloped ramps with tabs in slanted
  slots of the side walls, exit at the bottom front) and *Drawer cabinet* (shelf open at the front with one fitting
  drawer and front plate per compartment).
- **More patterns in the *Mandala generator*:** four new shapes (onion domes, hourglasses, long holes, fans), a
  *Pattern shape* choice (mixed at random, or one shape for all rings), two new edges (zigzag, lace) and two new
  centres (star, ring of dots). Bridges between the holes stay at least the chosen bridge width.
- ***Flash board* knows the new wiring boards:** 6 Pack CNC Controller and Jackpot (ESP32, FluidNC) can be flashed
  directly, with links to their wikis. Arduino Mega + RAMPS and BTT SKR Pro are listed with a guide instead, since
  CNC Craft cannot flash them (Mega: Arduino IDE with grbl-Mega-5X; SKR Pro: firmware.bin on the SD card, grblHAL
  marks the board as untested). *Wiring* picks the board chosen under *Flash board*.
- **BTT SKR Pro V1.2 (grblHAL) in *Wiring*:** pins from grblHAL's board map, layout after BTT's pin diagram – endstops
  X−/Y−/Z− (3.3V / GND / signal), seven motor connectors (Z0/Z1 ganged, E0 as A), spindle PWM on EXP1 PA8, spindle
  enable on FAN1, coolant on HEAT0/HEAT1, probe on the BLTouch connector, door and buttons on EXP1. Notes on the
  3.3 V inputs and PWM (level shifter for 5 V lasers), the two power inputs and Trinamic drivers.
- **Arduino Mega 2560 + RAMPS 1.4 (grbl-Mega-5X) in *Wiring*:** pins from grbl-Mega-5X's RAMPS map – endstop header
  (X/Y/Z min and max, S − +), five driver sockets X Y Z E0 E1, MOSFET outputs D8 (spindle PWM), D9/D10 (mist,
  coolant), servo header (D4 spindle enable, D6 for laser TTL), AUX-2 buttons and door (A9–A12). Notes on 12 V
  only, the + / − short on endstops, the probe on Mega pin A15 and the config.h option for the laser on D6.
- **Jackpot CNC Controller (V1 Engineering, FluidNC) in *Wiring*:** the board of many MPCNC and LowRider machines,
  drawn after the FluidNC wiki page and V1 Engineering's example *config.yaml* – seven inputs (X Y Z A B C, probe),
  5V outputs (laser on gpio.27, router SSR), two MOSFET outputs (air, plasma relay), module socket, six TMC2209
  sockets. Notes on UART-only drivers, active-low inputs (:low for NO switches) and the start-up pulse on gpio.26.
- **6 Pack CNC Controller (FluidNC) in *Wiring*:** Bart Dring's modular board, drawn after the 6-Pack wiki with a
  common module set – two 4x opto input modules (limits, probe, tool setter, door), 4x 5V output (laser PWM on IO26,
  air via SSR), relay module (router on/off, plasma torch) and six driver sockets with motor terminals. Every part has
  steps and the FluidNC *config.yaml* lines; inductive NPN sensors work with 5 V or their own supply. Notes on
  jumpers (MS/SPI, Vcc, TMC5160), GPIO2 at boot, socket #5 (no PWM, random state at power-on), RS485 in socket #4
  and external drivers.
- **Inductive sensors (NPN/PNP) in *Wiring*:** for limit switches and the tool length sensor you can now choose
  *Mechanical switch*, *Inductive NPN* or *Inductive PNP* and the sensor supply (5 / 12 / 24 V) – on every board.
  The drawing shows the 3 wires (brown +V, blue GND, black signal) the way the board needs them: directly where the
  inputs allow it (PiBot with the SW-VCC jumper, Ruida, 5 V NPN sensors on 5V/GND/S), otherwise through an
  optocoupler/level module that switches to GND. Each board shows its input type (logic voltage, optocoupler,
  sensor supply), with clear warnings where 12–24 V would destroy the input (Arduino CNC Shield, MKS DLC32), notes
  on PNP and 5 V sensors and how to invert the input ($5/$6 or *:low* in FluidNC).
- **More parts in *Wiring*:** Arduino CNC Shield – push buttons for Hold, Resume and Abort (A1, A2, A0);
  MKS DLC32 MAX – flame sensor (Flame, IO36) and buzzer (+BEEPER−);
  PiBot V4.96 Pro and V5.88 Ultra – new view *VFD (RS485)*: Modbus wiring A/B, example VFD parameters (Huanyang)
  and the FluidNC *config.yaml* sections, with a note on pins shared with the 0–10 V outputs.
- **Rotary in *Wiring*:** new view for every board – on the Y connector instead of the Y motor (CNC Shield,
  MKS DLC32; MKS: unplug Y2 too), on the A axis for PiBot (FluidNC) and with its own driver on AXIS_U for Ruida.
  Steps link to the *Rotary* panel in the Laser tab (Y travel per rotation, A in degrees).
- **PiBot V5.88 Ultra:** limit switches X+ and Y+ on their own inputs, and EXTRA IO (IO10/IO15) with a relay
  module, switched with M64/M65 via *user_outputs* in the YAML.
- **Display in *Wiring*:** MKS DLC32 V2.1 – TS24/TS35 touch screen on EXP1/EXP2 (with the matching board firmware);
  MKS DLC32 MAX – 3.5" touch screen on the RJ11 “LCD” socket, switched on with $47=1; PiBot boards – SSD1306 OLED
  on the OLED header with the FluidNC *i2c0* / *oled* sections.
- **Computer stays awake during a job:** while a job runs on any connected machine, CNC Craft keeps the computer
  from going to sleep (macOS `caffeinate`, Windows power request, Linux `systemd-inhibit`) – like a video player.
  The screen may still turn off. Sleep is allowed again as soon as the job ends or stops.
- **On connect: read bed size and home:** two new ticks under *Connect*. *Read bed size on connect* (on by default)
  takes the X/Y travel from the board ($130/$131) as bed size, so the bed limit for jogging and spoilboard
  surfacing matches the machine. *Home on connect* (off by default) runs homing ($H) right after connecting –
  only once per connection, not again after a board reset.
- **PiBot Controller V5.88 Ultra board:** new in *Wiring* (ESP32-S3) – drawn after PiBot's pin map and test YAML:
  10 opto-isolated inputs in two rows (limits ±, probe, tool setter), white EN STP DIR GND terminals for external
  drivers and green motor terminals for all six axes, PWM 5 V outputs (spindle IO45, laser IO46), 0–10 V with
  forward/reverse, isolated RS485, two MOSFET outputs (500 mA) and both power inputs, with FluidNC *config.yaml*
  hints for every part. Also listed in *Flash board* with a link to PiBot's YAML templates.
- **PiBot FluidNC V4.96 Pro board:** new in *Wiring* – drawn like the real board (PiBot pin map and test YAML):
  six axes with one terminal each for motors or external drivers (EN STP DIR GND with jumpers), limit inputs,
  probe and tool setter, laser PWM, 0–10 V with forward/reverse, RS485, relay, MOSFET outputs and both power
  inputs. Every part has step-by-step help with the matching FluidNC *config.yaml* entries and jumper hints
  (SW-VCC, VDD, GPIO26 relay/input). The board is also listed in *Flash board* with a link to PiBot's YAML templates.
- **Centerline trace:** *Trace image* has a new option *Centerline* – instead of outlines, one single line in the
  middle of each stroke (handwriting, sketches, line drawings), ideal for engraving as a line or with a V-bit.
  The image is thinned to 1 pixel, followed along strokes and crossings, short stubs are dropped.
- **Lower power in corners (lasers without M4, e.g. Marlin):** new option in the laser settings. CNC Craft works
  out where the machine brakes before corners and accelerates when starting (acceleration in mm/s², junction model
  like GRBL) and lowers the S value there in the G-code, never below a set minimum – against burnt corners and dark
  start points. Only shown when M4 is off.
- **Surface the spoilboard:** new command in the extras menu (router). Mills the whole bed (or any area) flat in one
  pass set – the same facing path as *Face both sides*, without the flip steps.
- **Material database (router):** 📚 next to the material in the tool settings opens a table of all materials of the
  cutting data calculator – cutting speed, feed per tooth (factor × Ø and maximum) and step down, with an example
  for a 6 mm cutter. Built-in materials can be adjusted to your machine and reset, own materials can be added,
  renamed and deleted. New built-in materials: POM (Delrin), HDPE and rigid foam. The Fusion 360 import also
  recognises them in cutting data presets.
- **Material presets for plasma:** 📋 *Material presets* in the plasma library – starting values for mild steel,
  stainless steel and aluminium from 1 to 12 mm for 40 A and 60 A air plasma (speed, kerf, pierce height and delay,
  cut height, lead-in). One click creates a cut.
- **My presets (laser and plasma):** in the material presets, a tested laser layer or plasma cut can be saved as an
  own preset and later added again with one click – even after the layer has been changed or deleted.
- **Fibre laser presets:** the laser material presets now also offer *Fibre laser* (reference 30 W) with presets
  for metal: stainless steel (dark marking and deep engraving), steel, bare and anodised aluminium, brass, copper,
  titanium, slate and ABS – converted to your source power, with frequency hints and a 0.03 mm line interval. Only
  for fibre lasers that CNC Craft controls via GRBL (e.g. xTool F1 Ultra, gantry machines); galvo machines with an
  EZCAD controller are not supported, which the dialog says.
- **Mandala generator:** new command next to the box generator. A round disc with patterns in rings (petal, drop,
  circle, diamond, arch, spike), the same all around – diameter, symmetry, number of rings, bridge width, edge
  (round, wavy, petals) and centre can be chosen, every click on *New pattern* gives a different mandala. All
  holes keep the bridge width to each other and to the edge, so the part stays in one piece. Created as a group:
  outer contour *outside*, patterns as holes – or only engraved.
- **Tool wear compensation (router):** each tool has a new field *Wear compensation* (mm). Toolpaths are calculated
  with the nominal Ø minus this value, so a worn cutter can be corrected without changing its real Ø – part too big
  or hole too small: increase the value; negative if the cutter cuts bigger (e.g. runout). Used for contours,
  pockets, rest machining, thread milling and 3D milling; not for V-bits, chamfer mills, countersinks and drills.
  The tool list shows the corrected Ø (“cuts Ø2.95”). Instead of the offset you can also enter the *Measured Ø*
  (calipers or test cut – a 4 mm cutter is rarely exactly 4.00 mm); both fields update each other.
- **Tool coating:** tools have a *Coating* field (uncoated, TiN, TiAlN, AlTiN, AlCrN, CrN, ZrN, DLC), shown in the
  tool list. For information only – cutting data are not changed. The Fusion 360 import detects the coating from
  the tool name.
- **Face stock on both sides (against warping):** new button *Face both sides …* in 3D milling. Wood, plastics
  and aluminium have internal stresses – if a 3D job removes a lot of material from one side only, the part warps.
  The wizard makes a facing job (zigzag rows over the area, several depths, plunging next to the stock): mill side 1,
  flip the plate, zero Z again, mill the same job for side 2. The material thickness in 3D milling is reduced
  automatically, with a warning if the stock would become thinner than the model.
- **Facing as a milling operation:** new button *Facing* under *Path correction* (and as an extra operation per
  shape). The bounding rectangle of the shape is milled flat in rows down to the milling depth – e.g. to face stock
  or a spoilboard. Rows run past the edge, plunging happens next to the area; facing runs first within its tool.
- **Re-measure tool during long jobs (thermal drift):** new option in the tool change section, **off by default**.
  When on, newly generated G-code gets measuring points at safe places (between shapes, cutter up) – the first one
  at the start of the job is the reference, then one every set number of minutes (estimated run time). There the job
  stops the spindle, measures the tool and shifts Z zero by the difference to the reference. With a fixed sensor
  it runs by itself; with a normal hand probe plate it measures at the tool change position (plate on a surface that
  is not milled) and asks to remove the plate before continuing. Differences above 0.3 mm are not applied without
  asking. No guessed drift formula – only measured values are used. GRBL/grblHAL only.

**Improved**
- **Much faster with large 3D models (3MF, STEP, STL):** the vertex and triangle lists of a 3MF are read straight
  from the bytes instead of through the XML parser, several model files at once in background threads (the window
  stays usable); merging equal corners, the shaded 3D preview (own depth-buffer drawing instead of sorting millions
  of triangles) and the automatic height search (each cut only looks at the triangles near its height) are many
  times faster. Results are exactly the same as before. Measured: 1 GB lithophane 3MF (12.5 million triangles)
  ~45 s → ~8 s; 3MF with 1.6 million triangles 2.1 s → 0.25 s; height search over all 6 views of a 2.7 MB STEP
  11 s → 1.6 s.
- **Milling G-code is created much faster for fine contours:** contours with very many points (STL slices, traced
  pictures, DXF made of tiny pieces) are simplified to 0.005 mm before the cutter offset – far below what a machine
  can cut, corners always stay. Offsetting gets up to 50× faster and the G-code much shorter, so the machine also
  gets fewer tiny moves. Measured with 400 contours of 1,000 points, 6 mm deep: inside 59 s → about 2 s, outside
  18 s → under 1 s, pockets 24 s → about 2 s; G-code 3.9 million → 0.7 million lines with the same cut length.
  Finding islands in pockets no longer recalculates every shape for every pocket, and *Adapt feed in curves* no
  longer slows down with many shapes.
- ***Generate G-code* shows only the start and end of long G-code in the console** (first and last 100 lines and a
  note where to see all of it) – hundreds of thousands of lines made the console and the whole program sluggish.
- **Console stays fast during long jobs:** it keeps the last 1,000 lines, adds new messages once per frame instead
  of one by one, and counts repeated messages (“… (×25)”) instead of filling up. Before, every message cost more the
  fuller the console was (about 30 ms each with 40,000 lines), so the whole program got slower the longer a job ran.
  It only scrolls down if you are already at the bottom, so reading older messages is no longer interrupted.
- **G-code simulation draws the toolpaths on the graphics card (GPU):** all moves are uploaded once (WebGL2), so
  rotating, zooming and the live progress stay smooth even with huge programs. Measured with 1 million moves:
  about 1,070 ms → 31 ms per frame; with 100,000 moves 81 → 7 ms. Same colours, dashes and line widths as before;
  clicking a toolpath still jumps to its line. Without WebGL2 the canvas draws them as before.
- **Picture engraving uses the graphics card (GPU):** *Adjust picture* (levels, curve, local contrast, denoise,
  sharpen, invert) runs on the GPU via WebGL2 for large pictures – about 60 ms instead of 400–500 ms for a
  24 × 34 cm photo at 0.1 mm. The engrave dialog now computes its preview in a background thread, so it opens at once
  and moving a slider no longer freezes the window (before: 1.5–2 s per change). Error diffusion (Jarvis, Floyd,
  Stucki, Atkinson, Sierra) is up to 6× faster on the CPU (Jarvis 1.4 s → 0.23 s) with exactly the same dots. Mask
  and preview pixels are also made in the background thread, and the G-code reuses the finished result, so it has
  the same dots as the preview. Without WebGL2 (e.g. some Linux systems) everything runs on the CPU as before.
- **Scaling an engrave picture no longer stutters:** while you drag, the picture is shown stretched instead of
  being rastered again on every mouse move (a large photo at 0.1 mm took about 1 s each time). When the size stays
  still, it is rastered once in a background thread, so the window does not freeze; the G-code always uses the exact
  result. The blur behind *Sharpen* and *Local contrast* is also about 40 % faster with exactly the same result.
  Measured with a 24 × 34 cm puzzle photo: about 900 ms → under 10 ms per mouse move.
- **Smoother drawing area with large drawings:** only shapes in the visible area are drawn, points closer than half
  a pixel on screen are skipped, and the cutter-width view no longer recomputes offset outlines while shapes are only
  moved. Offsets are worked out on a simplified outline and spread over several frames instead of freezing the
  window. Measured with 2,000 shapes / 500,000 points: dragging 300 shapes 933 → 59 ms per frame, first draw
  5.5 s frozen → no frame over 80 ms, normal redraw 138 → 57 ms.
- **Own *Generators* menu** in the left tool bar: box, mandala, birdhouse, name, Christmas ornament and letter
  topper generators and the QR code are now in their own flyout, so *Extras* (nesting, surfacing, shape library,
  material test, serial numbers, 3D view, STL export, node graph) stays short – room for more generators.
- ***Name generator*:** the *Christmas bauble* and *Christmas star* templates moved to the new *Christmas
  ornament generator*, so the name generator is only about lettering. Saved settings that used one of these templates
  open as normal lettering.
- ***Box generator*, dice tower:** the ramps adapt to the height – 35° when there is room, flatter in a low tower
  (down to 20°), two ramps instead of three if needed; the dialog shows ramp count and angle. If it is still too low,
  it says how high it must be at least for the chosen depth, instead of the misleading “too small for this material
  thickness”.
- **Disabled buttons look disabled:** e.g. *Create panels* in the *Box generator* is greyed out while the sizes do
  not work.
- **MKS boards in *Wiring* checked against the Makerbase manuals:** the limit/probe inputs use a 5 V signal (texts
  no longer say 3.3 V); the MAX now lists its MKS special settings – flame $43, buzzer $41, door $48, air assist $44,
  tilt sensor $42 on “Probe”, roller mode $45 (Z connector) – and the laser power limits (up to 20 W on “Laser”,
  20–90 W on “Laser 2” MR30, above 50 W own power supply). On the V2.1 “Probe” is the flame input with laser firmware.
- **Wiring data is checked by tests:** every drawn wire must end at a pin that exists on the board, and every text
  of the wiring diagrams must exist in all 7 languages with the same placeholders.
- **Shorter travel moves when milling:** within each kind of operation (drilling, inside, pocket, outside …) the
  shapes are now ordered for the shortest rapid moves, like laser and plasma already were. Inside still comes
  before outside, and anything inside a closed shape is milled before that shape. Example job with 48 holes:
  4.3 m → 1.3 m of travel.
- **Adaptive feed in curves is now off by default:** milling jobs with many curves ran too slowly. Turn it on
  under *Milling parameters* → *Adapt feed in curves* and set the minimum feed (%) when needed.
- **Thread mills in the tool list** now show *single-tooth* or the pitch next to the number of flutes.
- **Resume from a line in the G-code editor:** click a line in the Simulation tab's G-code list (or a toolpath),
  then *Resume from here* starts the resume dialog at exactly that line.

**Fixed**
- **V-carve inlay:** the plug shapes now get correct bounds, so they can be clicked and are not hidden by the
  visible-area check.
- ***Flash board*:** the list of firmware links no longer shows an untranslated entry (“fl.link.webuiFile”) before a board is chosen.
- **Spindle stopping on every rapid move:** a milling job no longer starts while the board is in laser mode
  ($32=1) – GRBL would switch the spindle off on each G0 and back on for cutting without spin-up time. The console
  explains how to set $32=0.
- **Slots and round contours no longer mill in tiny back-and-forth steps:** the inside/outside offset of finely
  divided arcs (slots, imported circles, rounded corners) left tiny loops at every arc point, so the cutter jerked
  forward and back and the path had up to four times as many points. Those loops are now removed.
- **Manual jogging could drive past the bed:** a 100 mm step at X 150 on a 205 mm bed went to 300 mm – into the
  limit switch or the frame. Jog steps in X/Y are now shortened to the bed edge (bed size from the top bar, origin
  bottom left); an axis already outside the bed may only move back towards it.
- **Surface the spoilboard drove past the bed:** the passes ran a cutter radius + 1 mm beyond the bed on both
  sides (with a 30 mm cutter 16 mm past the limit switches). Now the cutter centre stays on the bed – the radius
  still reaches the edge.
- **Plasma height probing stopped too early (only down to Z −60):** probing now moves relative to the current
  height with the new setting *Probe distance* (default 100 mm, counted from the safe height), so it also finds
  the sheet when work Z0 is far above it.
- **Dozens of “Error 9” lines after an alarm:** the board rejects every job line still in its receive buffer;
  these identical messages are now collapsed into one line (“… ×38”).
- **grblHAL alarms 11–18 were shown as “unknown alarm”:** they now have their own texts in all languages – e.g.
  alarm 15 (dual-axis homing with auto-squaring could not find the second limit switch). Only used with grblHAL,
  since FluidNC numbers these alarms differently.
- **Inch jobs (G20):** jogging and *Frame job* now always send `G21`. Before, an inch job could leave the machine in
  inch mode, and the next jog or frame (calculated in mm) would have travelled 25.4 times as far.

## 0.3.3 Beta

**New**
- **Licences in the app:** ⓘ (top right) → *Licences* shows the GPL, the bundled parts (firmware, fonts, STEP
  importer) and the licence texts of all 321 libraries compiled into CNC Craft. The list is generated by
  `tools/licenses/generate.py` (also in the release workflow) into `public/licenses/`.
- **Import Fusion 360 tool libraries:** *Import tools* in the tool library now also reads Fusion 360 tool
  libraries (.tools = ZIP with tools.json, or .json) as many tool dealers offer them for download. Flat, ball and
  bull nose end mills, chamfer mills, face mills, drills, countersinks and thread mills (also single-tooth with neck
  Ø and shoulder length) are taken over with their dimensions, flutes and pitch, inch libraries are converted, and
  the cutting data preset that fits the selected material is used (all presets are kept in the note). Holders,
  probes, taps and other types are skipped. Only the open file format is read – no third-party libraries are
  shipped with CNC Craft.
- **Drilling cycles for GRBL (G81, G82, G83, G73, G84, G74, G85, G89):** G-code from Fusion 360 and other CAM
  programs often contains canned drilling cycles, which GRBL does not know (error:20 in the middle of the job).
  CNC Craft now converts them into plain G0/G1/G4 moves just before the job is sent: simple drilling, dwell, peck
  drilling with full retract (G83) or chip breaking (G73), boring (G85/G89) and tapping (G84/G74: spindle reverses
  at the bottom – only with a floating tap holder, GRBL cannot sync the spindle). R/Z/Q/P stay valid for the
  following holes, G98 returns to the start height, G99 to R. Progress, *Resume from line* and the height map keep
  working on the loaded file. Programs with G91 cycles, missing R/Z/Q/F or a dwell that looks like milliseconds
  are refused with a clear message instead of guessing. The simulation, the 3D material view and the time
  estimate show the drilling moves of these cycles too.
- **Thread mill as a tool type:** new type *Thread mill* in the tool library with pitch and flank angle (metric 60°),
  drawn with its teeth, named e.g. *Thread mill P1.25 Ø6*. The cutting data calculator uses half the feed and one
  pitch as step-down. CNC Craft warns when a thread mill is used for normal contours.
- **Thread milling like in Fusion 360:** single-tooth thread mills (one tooth, any pitch – e.g. solid carbide
  single-profile thread mills) with neck Ø and shoulder length; the pitch then comes from the ISO coarse thread
  table (M8 → 1.25) unless you enter one (fine threads). The tool path now enters and leaves on a tangent arc that
  already follows the thread (half circle from the hole centre inside, quarter circle from outside for studs), can
  run several radial passes from the first contact to full depth and an optional spring pass. CNC Craft warns when
  the thread is longer than the neck reaches. The 3D view (*Milling result*) now shows the thread flanks in the
  hole or on the stud.
- **Thread milling (internal and external threads):** new operation *Thread milling* in *Operations* for circles,
  e.g. drill or mill the core hole first, then add *Thread milling* with the thread mill. Holes get an internal
  thread, studs (outside) an external thread. Settings: thread length, thread Ø (0 = automatic: core hole + pitch,
  so 6.8 mm becomes M8) and left-hand thread. The tool runs a helix with G2/G3 and one pitch per turn, always
  climb milling, entering and leaving radially at plunge feed; the feed is corrected for the tool centre. Metric
  ISO profile (60°): internal threads reach the nominal Ø, external threads the minor Ø. Thread operations always
  run after all other tools, so the hole or stud is finished first. The core hole does not have to be drilled: it can
  be milled with an end mill as *Inside* or *Pocket* (CNC Craft warns when an *Inside* contour would leave a core
  in the middle). Circles drawn with the ellipse tool or imported as polygons count as circles when they are round.
  Clear warnings when the tool is not a thread mill, the shape is not round, or the tool does not fit into the core
  hole.
- **Spindle inverter (VFD) over Modbus:** CNC Craft can now talk to a spindle inverter directly over
  Modbus RTU (RS-485 adapter) or Modbus TCP: set the speed, run forward / reverse / stop, and read the actual speed
  and the fault code. Small built-in Modbus engine (no extra libraries) with timeouts, retries after timeouts or
  line noise (CRC errors) and CRC16 checking. The registers come from profiles (data, not code): *Delta-style*
  (Delta VFD-E/M, MS300, GS20 …) and *Huanyang GT / P2A, Inovance-style*; custom profiles can be passed as JSON.
  The register maps are assumptions from common manuals – always check your own inverter manual first (the old
  Huanyang HY protocol is not supported). The spindle is stopped on disconnect and when the program closes.
  New section *Spindle inverter (Modbus)* in the *Machine* tab (milling): connection (RS-485 USB adapter with port,
  baud rate and parity, or IP address), device address, profile, max. speed and frequency, the register map of the
  profile to compare with the manual (*Custom profile* lets you enter every register yourself, *Use as custom
  profile* copies a built-in one), then speed, forward / reverse / stop and a live display of actual speed and
  fault code.
- **Laser and plasma: optimized cut order (shortest rapids):** new switch *Optimize cut order* in the laser and
  plasma settings (on by default). Until now the contours of a layer / cut were cut open lines first, then from small
  to large, so the head often jumped back and forth across the sheet. CNC Craft now picks the order with the shortest
  rapid moves: nearest neighbour first, then improved with 2-opt (with a time limit, so jobs with thousands of parts
  stay fast). Holes – and everything else that lies inside a closed contour, also a part inside the hole of a frame –
  are still always cut before that contour, the layer and cut order you set stays, and plasma pierce points and
  lead-ins are not moved. On the laser, open lines may be driven in the cheaper direction and closed contours without
  lead-in or tabs start at the point that is closest to the previous and the next contour. The G-code shows the rapid
  length before and after as a comment. Rapid detours around cut parts still work on top of the new order.
- **Milling: slow down in curves and inside corners (adaptive feed rate):** new switch *Slow down in curves* with a
  *Minimum feed (%)* in *Milling parameters* (on by default, minimum 50 %). In tight curves and inside corners the
  cutter wraps around more material, which made it chatter or break at the full feed. CNC Craft now measures how
  sharply the tool path turns within one cutter diameter (corners, G2/G3 arcs and arcs made of many short lines) and
  lowers F by the inner-arc rule *R / (R + cutter radius)* in 10 % steps, never below the minimum; straights keep the
  normal feed. The slowdown starts one cutter radius before the corner and ends one cutter radius after it (long lines
  and arcs are split for that), and F is only written when it changes. Plunges, ramps and helices keep their feed.
  Applies to contours, pockets and rest machining, not to drilling, V-carve, chamfers and adaptive pockets; G-code in
  inches, relative mode or another plane is left unchanged. Simulation and time estimate use the adapted feed.
- **Workshop sync: keep the libraries the same on two computers:** new button *🔄 Workshop sync* in the backup bar
  of the *Tools / Laser library / Plasma library* tab. Choose the same shared folder on both computers (NAS or network
  drive, Dropbox, USB stick) and CNC Craft keeps milling tools, laser layers and plasma cuts in sync through one file
  per library in `cnc-craft-sync/` – no network discovery and no open port. Every entry now carries a change time and
  the computer that changed it: the newer change wins per entry, deleted entries stay deleted (tombstones, cleaned up
  after 90 days), the list order is synced too, and old entries with the same ID but different content on both
  computers are both kept (one as a copy). Automatic sync when the window gets focus, shortly after a change and every
  minute (can be switched off), or *Sync now*. The files are written safely (temporary file + rename) with a lock
  against both computers writing at once; a damaged file in the folder is moved aside and ignored, and everything read
  from the folder goes through the libraries' normal checks. Before the first sync and before every sync that changes
  something locally a backup is written to `backups/library-sync-….json` in the app data folder (library backup
  format, last 20 kept). The console shows a short summary ("Milling tools: 3 changed, 1 new"). Machine settings
  (laser/plasma settings, spindle limits) and the default entry are not synced; the laser material presets are
  built in and need no sync, and box/nesting have no saved templates yet.
- **Smart workshop: switch the dust extractor, compressor … with the job:** new section *Workshop* in the *Machine*
  tab. Add devices on smart plugs (templates for Shelly Gen 1, Shelly Plus/Pro, Tasmota via HTTP or MQTT, Home
  Assistant webhook, or any HTTP/MQTT device): HTTP GET/POST/PUT with an optional body and bearer token, or an MQTT
  message (broker, port, optional user/password, topic, on/off payload). When a job starts on any machine (GRBL,
  Marlin, Ruida, K40) every enabled device is switched on; when the job ends (done, stopped, aborted or disconnected)
  and no other machine is still running a job, each device is switched off after its own run-on time (e.g. 30 s). A
  new job during the run-on time keeps the devices on. The requests run in their own threads with short timeouts in
  the Rust part (`workshop.rs`, no new dependencies) – a device that does not answer never affects the job, the result
  is only shown in the console (without addresses, passwords or tokens). *Test on/Test off* buttons per device. Only
  plain `http://` and MQTT without TLS (devices in the local network).
- **G-code editor in the Simulation tab:** click *Edit* above the G-code list to change lines (double-click or
  Enter), delete them (Del) or insert new ones after the selected line (empty line, `M0` pause, `F` feed rate, `G4 P1`
  wait), with undo/redo (Ctrl+Z / Ctrl+Shift+Z). The 3D view is re-read and redrawn after every change; *Apply* makes
  the edited text the job. While a job is running (GRBL) only lines the machine has not received yet can be changed:
  everything already sent plus a safety margin of 5 lines is locked (🔒), the change needs a confirmation and is
  checked again by the sender (new command `machine_job_patch`); progress and the resume mapping stay correct. For
  speed changes the editor offers the feed and spindle overrides instead of rewriting lines. Not available with an
  active height map.
- **Click a toolpath to find its G-code line:** clicking a path in the simulation view jumps to the matching line in
  the G-code list and highlights it; clicking a line highlights its path in yellow.
- **Plasma and laser: rapids go around parts that are already cut (tip-up / collision avoidance):** cut-out parts
  and hole slugs can tip up. When a rapid move (G0) between two cuts – or the final move to the park position – would
  cross a closed contour that has already been cut in this job, it now goes around that contour's bounding box with a
  margin (plasma 5 mm, laser 3 mm), via the shortest way past all cut pieces. If nothing is in the way, the move stays
  straight as before; start and end points never change. Contours with holding tabs stay in place and are not avoided.
  Detour lines are marked with a comment in the G-code and show up in the simulation. New setting *Avoid cut-out
  parts*: on by default for plasma (*Plasma settings*), off by default for laser (*Laser settings*, line cuts only).
  Written in TypeScript (`rapidAvoid.ts`) because the plasma and laser CAM run entirely in TypeScript; tests run with
  the new `npm test` (`node --test`).

**Improved**
- **Tool library with many tools:** above the list in the *Tools* tab there is now a row of filter buttons – *All*
  plus one per tool type in the library, with icon and count (e.g. *End mill 4 · Thread mill 6*) – and a search
  field (name, Ø, note, T number). With *All* the list is grouped by type; groups can be collapsed. The filter is
  remembered, a new tool starts with the type of the active filter, and ▲▼ swap the tool with its visible neighbour
  of the same type.
- **Licence and legal clean-up:** `THIRD_PARTY_NOTICES.md` is now in English and complete (updater, flate2, rayon,
  tokio, MPL-2.0 and Unicode-3.0 crates, libusb). The website names other programs only to describe similar
  workflows (no more “LightBurn + Estlcam + OpenBuilds = CNC Craft”) and has its own privacy policy page.
  `PRIVACY.md` now also covers the smart workshop devices, the workshop sync folder and the update download.
  Unused template logos (Tauri, Vite, TypeScript) were removed, `promo/` is ignored by git.
- **Ruida over USB is easier to find:** in the port list of a Ruida laser the USB ports are now marked
  *🔌 USB* (an FTDI port is picked automatically), and when no cable is plugged in the list still shows a USB entry
  with a hint (plug in the cable, switch the laser on, then 🔄) instead of only *Network*.
- **Tool change: choose how far Z lifts – also in “Manual” mode:** new setting *Lift Z at the change* (section
  *Probing* → *Tool change*): *height above work zero* (e.g. 40 mm – works on every machine), *all the way up* (to just
  below the limit switch: the homing position, `-$27` – needs homing upwards via `$22`, otherwise the height above work
  zero is used; the settings are read with `$$` first if needed), *safe height* (machine Z, as before) or *don't lift*.
  With homing no height goes above the homing position. Until now “Manual” did not lift at all, so the tool stayed at
  the program's own safe height (e.g. Z 5 – too low for a 19 mm touch plate). Now it lifts first and, after *Resume
  job*, moves back to the old XY position and height before the job continues (like the automatic modes).

**Fixed**
- **Live simulation follows the real machine:** during a job the simulation used the lines GRBL had confirmed – but
  "ok" only means "in the buffer", and grblHAL buffers many lines ahead. The tool was shown ahead of the real machine
  and jumped 4 times per second. Now the tool follows the position from the status reports (nearest path in program
  order, never past the buffered lines). Between two reports it moves on with the measured speed (the time estimate
  knows no acceleration, so short segments run slower on the machine) and glides to the target instead of jumping,
  at full frame rate (lower automatically for very large programs).

## 0.3.2 Beta

**New**
- **Tool change with tool length measurement (router, GRBL/grblHAL):** when a job reaches a tool change (`M6 T<n>`
  or CNC Craft's own `M0` with the tool change comment) the job stops, the spindle turns off, Z moves up to a safe
  height (machine Z, only upwards) and a small window shows the new tool (number, name and diameter from the tool
  list). The window floats at the bottom right, so you can still jog. New setting *Tool change* in the section
  *Probing*: *Manual* (just the notice, as before – with a button to probe with the touch plate), *Fixed sensor* or
  *Mobile touch plate*. Fixed sensor: if there is no reference yet, the old tool is measured on the sensor first; then
  move to the change position, you swap the tool and click *Measure tool*, CNC Craft measures it on the sensor and
  shifts the Z zero of the active coordinate system by the length difference (`G10 L20 P0`). Mobile touch plate: you
  insert the tool, place the plate and clamp, click *Probe*, Z is set to the plate thickness, then you confirm that
  the plate is removed. Afterwards the machine moves back to the position before the change and the job only
  continues after you click *Resume job* (the spindle turns on again if it was on). Uses the same software probing
  as the probing section (jog with debouncing instead of G38.2) with the existing plate thickness, sensor position and
  probing speeds; new: safe height, max. probing distance (no contact → nothing is set), start height above the
  sensor, change position and travel feed, plus *Measure reference now*. Safety: alarm, reset/E-stop, lost connection
  or Stop end the probing immediately and the job does not continue; switching machines is blocked meanwhile. All
  moves are jogs, so the program's modal state stays the same (inch and incremental mode are restored). Option
  *G-code: tool change as "M6 T…"* writes `M6 T<n>` instead of `M0` (also in 3D milling)
- **3D milling from STL models (router):** new button *3D milling* in the 3D import window (STL, 3MF, STEP) for
  reliefs, signs with a raised relief, bowls and other freeform shapes. Set the position and size on the bed, the model
  height and the material thickness (top of the model = top of the material, Z 0), then pick one cutter for roughing
  and one for finishing from the tool list. *Roughing* clears the material in Z layers (step down) with rings at the
  step-over distance and leaves a stock allowance; ramp entry when the tool has a ramp angle. *Finishing* follows the
  surface in lines along X, Y or both with drop-cutter geometry: ball end mills (sphere against faces, edges and
  corners) and flat end mills (flat disk) are calculated exactly, other types like a flat end mill (never too deep).
  Points on straight stretches are thinned out within the tolerance. Without roughing the finishing pass works in
  layers from the top. The calculation runs in the app core on all CPU cores, shows its progress and can be
  cancelled. The G-code follows the normal format (safe height, spindle, feed, plunge feed, tool change with M0) and
  can be loaded as a job or saved; the dialog shows the milled result from this G-code in 3D (same material removal
  simulation as the 3D view) together with path lengths and an estimated time
- **Split 3D models automatically (router):** new option *Split automatically* in the 3D import window (STL, 3MF,
  STEP). Instead of one slice height the whole part is analysed (milled from the view direction): the outline becomes
  a cut-out, through holes become inside cuts (both full thickness), and recesses become pockets with the depth of
  their floor – also stepped pockets one inside the other. Floors are found from the flat, upward-facing faces of the
  model. The window shows the counts, the thickness and the pocket depths; then choose the cutters with *Assign
  tools*. Not recognised yet: slopes and roundings (chamfers, radii), steps at the outer edge (reported) and holes only
  from below (reported)
- **Several operations per shape (router):** new section *Operations* for the selected shapes, like in Fusion: the
  first operation is the shape itself (cut side, tool, depth as before), further ones are added with ＋ – e.g. pocket
  with the 6 mm cutter, then chamfer with the 90° chamfer bit, then cut out with the 3 mm cutter, each with its own
  tool and depth. In the G-code every operation is milled like its own shape, so the order and tool changes follow
  automatically (holes and pockets first, then chamfers, cutting out last). Old projects stay as they are. When the
  selection has different types (e.g. outline and holes of an imported part), *Applies to* chooses which ones get the
  operations – e.g. only the holes get a chamfer
- **Chamfer operation:** new operation type *Chamfer* with a chamfer width. With a chamfer or V-bit the depth is
  calculated from the bit angle (width ÷ tan(angle/2)) and the tip runs half the tip diameter beside the edge –
  outside on outer contours, inside on holes, pockets and drill holes (countersink), on the line otherwise. Warnings
  when the bit has no angle or the chamfer is wider than the bit
- **Assign tools:** new button *Assign tools* in the tool section: one tool per operation type (cut out, holes,
  pockets, engraving, V-carve, drilling, chamfer) for the whole design or the selection, with a count per type
- **Cost calculator:** new button *Calculate costs* next to *Simulate*. For the current design it shows what the part
  costs and what it should cost: machine time from the G-code (same estimate as the simulation) × machine rate,
  material (outline of the parts + 5 mm margin, or the whole sheet) × price per m² plus waste %, labour (setup once per
  job + finishing per piece) × your hourly rate, extras per piece, quantity and markup %. Result: cost in total and per
  piece, sale price per piece and in total, and the profit. Rates and currency are remembered; *Copy as text* puts the
  calculation on the clipboard, e.g. for a quote. Prices without VAT. Also in the left toolbar (€ button below G-code
  and simulation). Extras:
  - *Material price list:* save prices per m² under a name (e.g. *Poplar 4 mm*) and pick them again; with the laser
    the entry matching the material and thickness of the layers in use is chosen automatically
  - *Quantity discount:* up to three tiers „from n pieces → markup %“, the result shows which markup was used
  - *Save as CSV:* the calculation as a table for Excel or an invoicing program (semicolon-separated with decimal
    comma in languages that use it)
- **Laser material presets:** new button *Material presets* in the laser library. Choose diode or CO₂ laser and its
  power in watts, then one click creates a layer with start values for e.g. *Poplar plywood 3 mm cut* (power, speed,
  passes, air, material and thickness) – 19 presets for plywood, hardwood, MDF, acrylic, cardboard, paper, leather,
  cork, felt, slate, glass and anodized aluminium. The values are given for a 10 W diode / 50 W CO₂ laser and are
  converted to your power: cutting keeps the power and changes passes and speed (same energy per mm), engraving keeps
  the speed and changes the power. Presets that would need too many passes are marked as too weak, unsuitable ones
  (e.g. glass with a diode) are disabled, with notes for acrylic, leather and glass. Engraving layers are put before
  the cutting layers. A clear note says these are cautious start values to check with the material test grid first
- **Rest machining (router):** new field *Rest material with* in the tool section of the selected shapes. Pockets
  and holes (inside) can get a second, smaller tool: after the shape's own tool has cleared everything quickly, the
  small tool mills only the spots the big one could not reach – inside corners and narrow places – so the corners
  get sharp without milling the whole shape with the small tool. A spot counts as cleared when the small cutter fits
  completely inside the big one's path there; each remaining piece is extended a little so it starts in cleared
  space. The small tool comes in its own block with a tool change; if the big tool also cuts parts out, the order is
  inside → rest material → cut out, so the part is not loose yet. Shapes where it cannot work (outside contours, rest
  tool not smaller) are reported
- **Drilling (router):** new path type *Drill* next to outside/inside/pocket. Selected circles and other closed shapes
  are drilled straight down in their centre, with chip breaking (peck drilling): after every depth per pass of the
  tool it comes fully out and goes back in rapidly to just above the last depth. Written as plain moves, because GRBL
  does not know G81/G83. Holes are drilled first within each tool and on the shortest route from hole to hole. A
  warning shows when the hole size does not match the tool diameter. On the work area the drill spot is shown as a
  dot of the tool size
- **Finishing pass (router):** new field *Finishing allowance* in the milling parameters of the selected shapes
  (0 = off). The roughing passes leave that much material at the wall (e.g. 0.2 mm), then the cutter goes around once
  more at full depth exactly on size – cleaner edges and more accurate fits. Works for outside and inside contours,
  circles, pockets (walls and islands) and with holding tabs (the finishing pass lifts over the tabs too). The cutter
  goes down on the roughing path, where everything is already cleared, and then moves sideways onto the final path, so
  it never plunges into the remaining material. If the cutter no longer fits with the allowance, the shape is milled
  without finishing pass and a warning is shown
- **Ramp entry (router):** new field *Ramp angle* per tool in the tool library. Instead of plunging straight down, the
  cutter goes into the material at that angle, back and forth along the start of its path (several times if the path
  is short), and ends exactly where the path starts – for contours, pockets, lines and contours with holding tabs (the
  ramp stops before the first tab). Circles go in as a helix. New tools get 3°, existing tools keep 0° (= plunge
  straight as before). Drills, V-bits, chamfer and countersink bits always plunge straight; paths too short for a
  ramp also plunge straight
- **Dogbones:** new entry *Dogbones* in the *Edit* group of the toolbar. Inside corners (seen from the material) of
  closed outlines get a circle with the cutter radius so square tabs and parts fit into milled pockets and slots:
  holes, cut-outs and pockets get them in their corners, outer contours (and islands in a pocket) in their re-entrant
  corners. Two types: classic dogbone (circle along the angle bisector) and T-bone (circle along the longer or shorter
  edge). The radius is suggested from the shape's tool in the tool library, plus an adjustable allowance (default
  0.05 mm); only corners up to an angle limit (default 100°) with edges of a minimum length are changed, so roundings
  stay. Preview with the circles highlighted and a count; corners whose edges are too short for the circle are
  skipped and reported. Rectangles become polylines, the arcs are split finely into points
- **Adjust material thickness:** new entry *Adjust material thickness* in the *Edit* group of the toolbar. A
  slot-together model drawn for e.g. 3 mm is converted to the measured sheet thickness (e.g. 3.6 mm): slots and tabs
  (rectangular notches and protrusions as wide as the drawn thickness, within a tolerance) and rectangular holes get
  the new width, both walls move apart by half the difference so the centre stays put. All other sizes stay the same;
  optionally the whole model can be scaled first and a kerf allowance is added like in the box generator. The dialog
  suggests the drawn thickness (most common slot width), shows a preview with the changed spots highlighted (slots,
  tabs, holes in their own colour) and counts them; slots without enough room to widen are skipped and reported
- **STL for 3D printing:** new entry *STL for 3D printing* in the *Extras* group. The selection (or everything) becomes
  a 3D solid and is saved as binary STL. The shapes are grouped (laser: per layer, router: cut-outs / pocket / …,
  plasma: one group) and every group is a *base body* (height), *recess* (depth), *relief* (height) or left out.
  Cut-outs and holes stay open (even-odd like the cut), laser layers with *Fill* default to a recess, router pockets
  to a recess with their milling depth. Live 3D preview in the existing viewer with size and triangle count; the
  solids are closed (watertight) with outward normals, triangulated with earcut
- **Name generator:** new entry *Name generator* in the *Extras* group. A name becomes one connected lettering that
  can be cut out in one piece: letters (any font of the font system, letter spacing may be negative to overlap) are
  merged and connected by overlapping only, a baseline bar or an outline around everything (counters filled; the
  letters can be engraved on top, cut out, or become a separate part glued onto a backing plate – layered
  two-colour signs; *Place on bed* then inserts backing and lettering as two groups). Symbols from the shape library (heart, star, moon, paw …) in front
  and/or behind, hanger as ring (left or on top at the highest letter) or hole. Templates *Christmas bauble* and
  *Christmas star* with the name engraved or cut out. Live preview with size and a warning when the result falls
  apart into several pieces; tiny gaps where round letters meet the baseline are filled. *Place on bed* inserts it as
  one group in the middle of the bed (cut on the strongest line layer, engraving on the fill layer / as pocket)
- **3D milling result (router):** the 3D view (*Extras → 3D view*) now shows the real milling result for the router
  (new default view *Milling result (from G-code)*). The material is a fine height grid; every move of the G-code
  presses in the shape of its cutter – flat end mill, ball nose, bull nose, V-bit, chamfer, countersink and drill
  (the cutter per section follows the tool changes). Pockets, V-carving with sloped walls, grooves, holes, cut-outs
  (deeper than the thickness = open) and material left in inside corners become visible. Calm material surface
  (fine, faint grain), darker with depth relative to the deepest cut; the result is cached while only material or
  thickness change
- **Material test grid (laser):** new entry *Material test grid* in the *Extras* group of the left toolbar. It creates
  a grid of squares with rising power (columns) and rising speed or line interval (rows), as fill or line. Every square
  is lasered with its own values (no extra layers per square), the values are written next to the grid with the
  single-line font on a separate low-power layer. The material preview shows squares with more power darker
- **QR codes:** new entry *QR code* in the *Extras* group. Links or text (UTF-8, umlauts) become a QR code made of
  closed areas (touching dots are merged into one outline, holes included) – fill it with the laser or pocket it with
  the router. Size and error correction (L/M/Q/H) are adjustable, the dialog shows a preview, the version and the dot
  size and warns about dots that are too small. Double-click a QR code to edit it. Own small encoder, no extra library
- **Serial numbers and variable text:** new entry *Serial numbers / CSV* in the *Extras* group. Texts and QR codes in
  the selection can contain placeholders: `{n}` for a running number (start, step, leading zeros) and `{column name}`
  or `{1}`, `{2}` … for values from a CSV file (separator `;`, `,` or tab, detected automatically; one copy per row).
  The copies are arranged in a grid that is sized by the largest copy, frames and other shapes are copied along.
  The dialog shows the first and last values before creating anything
- **Adaptive clearing (router):** new pocket strategy *Adaptive* next to *Parallel* and *Contour*. The cutter keeps an
  even engagement: rings from the inside out, a material map checks before every step how much of the cutter is in
  the material, and where it would be too much (first cut, corners, narrow spots) it switches to small trochoidal
  loops (climb). New material is entered with a helix instead of plunging straight down. Loops and helix are sized so
  they never come closer than the tool radius to walls or islands. In tests the engagement mostly stays around 65–70°
  (max. about 135°) instead of 180° full-width cuts, the path is about as long as with *Contour*
- **Probe surface / height map (router, GRBL):** new part *Probe surface* in the probing section of the *Machine*
  tab. Starting at the current position (front left corner) a grid of up to 20 × 20 points is probed with the same
  debounced two-step software probing as the touch plate (no G38.2, all moves relative, Z goes up after every point,
  the guard stops the machine if the probe triggers while travelling). Optionally Z = 0 is set at the first point.
  Before the way back the bit goes above the highest measured point. A small colour map shows the result.
  With *Compensate when sending* every job gets Z adjusted to the surface: long lines are split, arcs (G2/G3, I/J or R)
  become short lines, the job progress still counts the original lines. G-code that cannot be converted safely
  (G91, G20, G92/G10, G38, drilling cycles, rotary axis, other planes, invalid arcs) is refused instead of milled wrong
- **Resume a job:** new button *Resume from …* below the job buttons and *Resume from here* in the simulation. Pick a
  line, a shape/layer from the list or *shortly before the abort* (a few lines earlier, because GRBL acknowledges lines
  while they are still in its buffer). CNC Craft reads the G-code up to that point and sends a preamble that restores
  the state: units, G90, plane, coordinate system, safe Z, spindle (M3/M4 with speed and spin-up time), coolant,
  moving to the position, slowly down to the depth and the feed rate. The laser stays at S0 until the first cutting
  line, which gets its power back. Plasma can only resume where the torch is off. The dialog shows the preamble,
  warns about an earlier tool change and moves the simulation to the spot; the job progress keeps the original line
  numbers (also together with the height map)
- **V-carve (router):** new path mode *V-Carve* – the V-bit follows rings inside the area that get deeper the
  further they are from the edge (depth = distance / tan(half angle), tip diameter included), giving sharp top edges
  and pointed corners like Vectric. Letters with holes and nearby shapes are carved as one area. The depth field is the
  maximum depth; wider parts get a flat bottom. Deep carvings are cut in layers (step-down of the tool). Needs a V-bit
  with an angle in the tool library
- **V-carve inlay:** new button *Inlay* makes a pocket from the selection (flat bottom at the pocket depth) and places a
  mirrored plug next to it. The plug is carved around the outside with a start depth of pocket depth minus glue gap,
  so it fits upside down into the pocket; the dialog shows all depths
- **More fonts in the text tool:** 26 free fonts are now included (SIL Open Font License / Apache 2.0, licence texts
  in `public/fonts/`): sans serif (Open Sans, Oswald, Josefin Sans, Nunito), serif (Lora, Libre Baskerville,
  Roboto Slab, Cinzel), script (Dancing Script, Great Vibes, Pacifico, Lobster, Caveat, Permanent Marker),
  stencil (Allerta Stencil, Stardos Stencil, Saira Stencil One), display (Bebas Neue, Anton, Bungee, Black Ops One,
  Righteous, Abril Fatface) and monospace (Roboto Mono, Special Elite). They work the same on every computer
- **Single-line font for engraving:** *Relief SingleLine* draws letters from simple open lines – the laser or
  engraver runs every stroke only once instead of going around the outline
- **System fonts:** every font installed on the computer (macOS, Windows, Linux) can be chosen in the text tool.
  Need another font? Install it in the system and reload the list with ↻. A .ttf/.otf file can also be loaded
  directly (valid until the app is restarted)
- **New font picker:** search field, every font name shown in its own font, groups *Included*, *Own files* and
  *System*, style tags (serif, script, stencil …)

**Improved**
- **Font picker:** its styles moved from the text dialog into the main stylesheet, so other dialogs (name generator)
  can use it too
- **Auto enhance with two profiles and local contrast:** the engraving window now offers *Gentle* (natural look) and
  *Strong* (more contrast and detail – fur, hair, fine structures). New slider *Local contrast* boosts detail against
  the surroundings; bright edges are held back much more than dark ones and almost white areas are left alone, so no
  bright halos appear around hard edges. Flat pictures automatically get more local contrast. The before/after rating
  shows the effect
- Projects remember the font of each text. If it is missing on another computer, the text tool shows a clear
  hint and uses Open Sans instead; the existing shapes in the project stay unchanged
- Bold/italic of system fonts use the real bold/italic files when the font has them

**Fixed**
- The 3D import window was titled *STL for 3D printing* and the node graph window *Name generator* – the new STL
  export and name generator had reused their text keys. Each window has its own title again

## 0.3.1 Beta

**New**
- **Rotary (laser engraving on round items):** new section *Rotary* in the Laser tab – connection (rotary on the Y
  connector, like xTool RA2 / Creality / LaserPecker roller rotaries, or its own A axis on grblHAL/FluidNC), type
  (roller or chuck), item diameter, roller diameter and Y travel per rotation. You draw on the unrolled surface:
  X = along the item, Y = around it; a blue band on the bed shows the circumference. When the G-code is made, Y is
  converted (roller: by the roller diameter, chuck: by the item diameter; A axis: in degrees). Warning when parts lie
  outside the circumference. The simulation shows the unrolled surface; framing moves only along X on an A axis
- **3D view (new button in the left toolbar):** see the result from all sides – drag to turn freely in every
  direction (also upside down), right-drag/Shift to move, wheel to zoom, double-click to reset. *Cut-out parts:*
  everything that is cut through (laser: line layers from 70 % power, router: outside/inside, plasma: all closed
  shapes) becomes a solid part with the chosen thickness, the top shows the material with the engraving (like the
  material view), laser-cut edges on wood/leather/cardboard are charred dark; optionally the remaining sheet with
  its holes and the parts lifted out of it. *Round item:* with the rotary switched on, the design is wrapped around
  a cylinder with the set diameter. Small WebGL viewer, polygons are triangulated with earcut (ISC)
- **Shape library:** new button in the left toolbar – 42 ready-made shapes in four groups (basic shapes, stars &
  badges, symbols, maker parts such as tag, keychain, coaster, puzzle piece, plate and bracket with holes). Click a
  shape to place it in the centre of the bed at the chosen width; holes are recognised as inside contours
- **Tone curve for image engraving:** new section *Tone curve* in the engraving window – click to add a point, drag
  to bend the brightness, double-click to remove a point; the brightness distribution of the picture is shown behind
  the curve. Quick buttons: S-curve (more contrast), lighter midtones, straight. Smooth curve without overshoot
  (monotone cubic); saved with the image
- **Split into tiles:** new button in the shape tools – a design larger than the machine is cut into tiles of a chosen
  size (or the bed size). Areas are cut at the tile borders and stay areas, lines become line pieces, parts that fit
  completely into one tile stay unchanged, images are split (not rotated ones). Each tile can go onto its own bed at
  the origin, with small registration marks in the corners (weakest line layer / 0.3 mm deep) for lining the pieces
  up
- **Node graph (first version, new button in the left toolbar):** build a workflow from blocks instead of clicking
  step by step – drag an output onto an input, every node shows a small live preview and its result, settings of the
  selected node on the right. 24 nodes in five groups: *sources* (shapes/image taken from the bed as a copy,
  rectangle, circle, polygon), *shapes* (move/rotate/scale/mirror, position, offset, union/subtract/intersect/exclude,
  round corners, grid copies, pattern fill, nesting, tiles, laser layer/cut side/depth, merge), *image* (remove
  background, tone curve, brightness/contrast/gamma/sharpen/invert, engraving method and line interval, size and
  position, mask with closed shapes), *numbers* (number, calculate – green inputs let one number drive several
  settings) and *output*. "Place on bed" puts the result on the bed and replaces the previous result of the same
  output; tiles can go onto their own beds. Only changed nodes are recalculated; connections that would form a loop
  are refused. The graph is saved in the project file (`nodeGraph`, including the shapes taken from the bed) and
  remembered between sessions. *Live* option on the source node: follows changes of those shapes on the bed and
  recalculates at once. *Templates:* six included workflows (coaster set, sign with two holes, photo on slate, round
  photo with cut-out, nest parts, large design in tiles), own templates saved by name, and templates as `.cncgraph`
  files to share. Templates keep only the workflow, not the taken shapes – loading one keeps the shapes already
  taken, so the same motif can be tried with different workflows

**Improved**
- **Rotary checks the connected controller:** the A-axis mode is refused for Ruida, K40 and Marlin (their
  translators drop A values, everything would be engraved on one line) – both when the G-code is made and when a job
  is started; the panel explains that the A axis needs grblHAL, FluidNC or Grbl_ESP32 with a 4th axis. Warning when
  a GRBL board reports no 4th-axis settings ($103 missing, plain GRBL would stop with error 20), and on Ruida a
  reminder to switch the controller's own rotary function off so Y is not converted twice
- **Tidier toolbars:** related buttons now sit in groups that open when you move the mouse over them (or click),
  with icon, name and shortcut. Top bar in one row: *Combine* (union, subtract, intersect, split, weld & score),
  *Edit* (offset, round corners, pattern fill, fix centred, tiles, split into parts), *Image* (mask, split),
  *Rotate/mirror* and *Align*; file, undo, copy/paste/duplicate/delete, group and view stay single buttons. Left bar
  from 20 to 10 buttons: *Shapes* (line, rectangle, ellipse, polygon, arc), *Curves* (draw curve, edit points),
  *Measure* (measure, dimension) and *Extras* (nesting, box generator, shape library, 3D view, node graph). A tool
  group shows the last used tool and selects it with one click; keyboard shortcuts work as before and switch the
  group icon too. Corner radius and number of corners in the top bar only appear while that tool is active
- **Tidier right side:** sections remember whether they are open or closed; rarely used ones (origin, work area,
  rotary, material plate, probing) start closed. *Object* tab without a selection shows only the layers and a short
  hint instead of empty fields. *Machine* tab: a fixed bar at the top always shows state, position, job progress and
  Start/Pause/Stop while you scroll; *Connection* closes by itself once connected (opens again after disconnecting)
  and manual jogging moved up. The console remembers when it is folded, counts new messages in its header and opens
  by itself on errors or alarms
- **Round box is much easier to assemble:** a ring with tabs now sits on top (like the bottom), so the bent wall
  holds its shape by itself – no more holding the curve while the glue dries. The seam moved from the front corner
  to the middle of the longer straight side and locks like a puzzle (dovetail knobs into matching sockets, placed
  between two tabs); the living hinge reaches a little into the straight parts so the curves bend evenly. The lid's
  inner plate fits into the ring
- **Four new box types:** *sorting box with lid* (dividers one material thickness lower so the two-part lid fits),
  *round cup* (round box without lid – pens, brushes), *lantern / tea-light house* (arched windows in all four
  walls, vent hole in the lid) and *money box* (coin slot up to a 2-euro coin, round hole in the bottom with a
  two-disc plug)
- **Four more box types:** *tissue box* (long opening with round ends in the lid), *birdhouse / nest box*
  (entrance hole up to 32 mm high in the front, vent holes in the sides, drain holes in the bottom), *planter*
  (6 mm drain holes in the bottom) and *index box / tray* (half-round finger notch at the top of the front)

**Fixed**
- Open sections in the right panel were cut off at 500 px – long sections now show completely
- **Probing could move up instead of down:** the target was calculated from the work position, but GRBL sends the
  work offset (WCO) only now and then – with an outdated value the target lay above the bit. Probing and lifting now
  move relative (G91 G38.2 Z−…, always back to G90 afterwards), so the direction no longer depends on reported
  positions
- **Probing safety guard:** while probing runs, the status is polled faster and checked on every report – if the probe
  reports contact but the machine keeps moving (e.g. during the fast lift/travel to the tool sensor, or when the
  board does not evaluate the probe input), or Z rises during a downward probe, the machine is stopped at once
  (feed hold + reset) with a clear message. Each phase is logged (search, measure, lift, travel). The tool sensor
  only runs after its position was set. New live line in the probing section shows "Probe: open / contact" so you
  can test the clamp before probing
- **Tool sensor measurement:** the guard switches itself on again as soon as the probe opens after a measurement (it
  ignored the probe for the whole lift before, so pressing it did not stop the move); after lifting before the
  sensor travel the search distance grows by the same amount (it searched only the normal distance and never reached
  the sensor); lift is limited to 30 mm (100 mm ran into the Z limit switch). Before travelling to the sensor Z only
  goes up as far as just below the top (machine Z −1 mm) – when it is already up there it goes straight to the
  sensor and probes downwards
- **Probing works with interference on the probe input (like Estlcam):** on the Arduino CNC Shield the probe input
  picks up a pulse from the stepper signals about every 0.3 mm while moving; GRBL's G38.2 stops at every one and a
  pulse right at the start gives alarm 4. Probing is now done by CNC Craft itself: Z moves down as a jog, the status
  is polled quickly and only a contact that is closed in two reports in a row counts; then the jog is cancelled
  cleanly (no reset, no alarm) and the position after stopping is the contact height. If the probe is open again
  after stopping, the search continues with the rest of the distance. Fast search at most 150 mm/min, the result
  comes from the slow measurement. After the fast contact Z goes up 2 mm (more, up to 8 mm, while the probe is still
  closed); if the slow contact lies more than 0.5 mm BELOW the fast one, the fast one was interference and Z is not
  set. After measuring Z always goes up (at least 2 mm, 5 mm when nothing is set). The guard only stops a move after
  two reports in a row and stays quiet until the machine has stopped after a contact (it used to reset while the jog
  was still braking → alarm 3)

## 0.3.0 Beta

**New**
- **Release the machine with one key (F11, like Estlcam):** the 🔓 button now does a reset first and then clears the
  alarm ($X). After a limit switch alarm GRBL only accepts $X after a reset, so “Unlock” alone often did not work and
  the board had to be restarted. If a limit switch is still pressed, hard limits ($21) are switched off briefly so
  you can jog away; they turn back on by themselves as soon as all switches are free (also restored on the next
  connect if the connection drops)
- **Dimensions and constraints:** new *Dimension* tool (D) – click shape A, then shape B (corner, edge middle or
  centre snaps; clicking inside a hole picks the hole), then place the dimension line (mouse beside = vertical,
  above/below = horizontal). The dimension stays on the canvas: when the reference shape is moved or resized, the
  other shape (with its group) follows; moving the dependent shape itself just updates the value. Double-click the
  number to type a new distance. Clicking the same shape twice gives a size dimension (width/height) – double-click
  to set a new size. Click a number and press Del to remove it. New toolbar button *Fix centred*: the selected parts
  always stay centred on the largest selected shape (e.g. a hole in a plate), shown with ⊕. Dimensions are saved
  in the project and are part of undo
- **Curves with points and handles (Bézier):** two new tools in the left toolbar. *Draw curve* (B): click = corner,
  click and drag = smooth point with handles, click the first point = close, double-click/Enter = finish open,
  Esc = cancel. *Edit points* (N): click any contour (lines, rectangles, circles and polylines are converted) –
  drag nodes, drag handles (smooth points keep both sides in line, Alt = only one side), drag a line between two
  nodes to bend it, double-click a line to insert a node, double-click a node to switch corner ↔ smooth, Del deletes
  the selected node. Curves stay editable after moving, scaling, rotating and mirroring and are saved in the project;
  G-code, nesting and offsets use the smooth contour (max. 0.02 mm deviation)
- **Material view:** new selector in the toolbar (🪵) – light wood (birch), dark wood (walnut), black and clear
  acrylic, leather, slate, cardboard, anodized aluminium. The bed shows the material surface at real scale,
  engravings appear in the burn colour of the material (dark on wood/leather, light on acrylic/slate/aluminium),
  cuts as a gap; images too. Laser: fill layers = engraved area, line layers = engraved line, strong line layers
  (from 70 %) = cut; mill: pockets recessed, other paths as gaps. Display only – the G-code does not change
- **Image effects** (engraving window, new row of buttons): stippled dots (jittered), spiral (one continuous spiral
  from the centre, thicker where dark), wavy lines and crosshatch (more layers the darker it is). Screen size and
  angle adjustable; also in the expert method list
- **Pattern fill:** select a closed area (e.g. a coaster) together with a motif – the area is filled with copies of
  the motif in a grid (horizontal/vertical spacing, every 2nd row offset, centred). Only whole motifs, or clipped at
  the edge for closed motifs. Each copy is its own group
- **Weld and score:** overlapping parts (e.g. script lettering, overlapping shapes) become one cut contour; the
  visible transitions – edges of an upper part that lie on a lower one – stay as score lines (laser: the weakest line
  layer, mill: 0.3 mm deep). Drawing order decides what is on top
- **Split image:** select an image and one or two straight lines – nearly vertical lines split left/right, nearly
  horizontal ones top/bottom. Each piece becomes its own image with the same engraving settings (mask carried over);
  the lines are removed
- **Nest inside your own contour (offcut):** select a closed shape (e.g. an offcut or a round disc) together with the
  parts and tick “Nest inside the largest selected contour” – the parts are placed only inside it, “margin” is the
  distance to its edge, holes inside the contour are avoided
- **Image: remove background** (engraving window): the colour of the image border counts as background; everything
  connected to the border within the tolerance is not engraved – good for product photos and logos on a plain
  background. Areas enclosed by the motif stay
- **Image mask:** select an image and a closed contour, click the new mask button – the image is engraved only inside
  the contour (moves, scales and rotates with the image). The contour stays so it can be cut out; select only the
  image and click again (or “Remove mask” in the engraving window) to remove the mask
- **Shape tools (new group in the toolbar):** *Union* merges the selected shapes into one area, *Subtract* removes
  all other selected shapes from the largest one (holes, cut-outs), *Intersect* keeps only the overlap. A group
  counts as one part, so holes of imported parts stay holes; the result gets outside/inside and keeps tool, laser
  layer, plasma cut and depth. *Split* cuts closed shapes with an open line, polyline or arc (selected together; the
  cutting line is removed). *Round corners* gives every real corner of rectangles and closed polylines an arc or a
  chamfer with the chosen radius (smaller on short edges, curves stay as they are). Uses the library
  polygon-clipping (MIT)
- **Image engraving (laser):** when you import a photo or picture (PNG, JPG, BMP, GIF, WEBP) you now choose
  “Engrave” or “Trace” (as before). Engrave inserts the picture as an image on the canvas – move, scale, rotate and
  mirror it like any other shape; it shows exactly what will be burned. The engraving window (double-click the image)
  has a before/after preview with a draggable divider (whole image or 100/200/400 %), six **engraving types** –
  photo (Jarvis), graphic (Atkinson), black & white, line engraving, dot screen and newspaper (45° halftone) –
  **auto enhance** (stretches the tones, balances the midtones, sharpens a little) with a **rating** before → after
  (contrast, detail, brightness, pure black/white), sliders for brightness, contrast, gamma, sharpness, denoise,
  black/white point and invert (acrylic, slate), and an expert section with all **dithering methods**
  (Jarvis, Floyd-Steinberg, Stucki, Atkinson, Sierra, Bayer, halftone, line screen, threshold, grayscale with power
  modulation). Line interval (with DPI), minimum power for grayscale and overscan are adjustable; estimated time
  shown. G-code: line by line, alternating direction, empty margins skipped, laser on only where it burns, works for
  rotated images too. New images go to the engraving layer (power/speed from the layer). In mill and plasma mode
  images are skipped with a note

**Fixed**
- **Used material area was shared by all beds:** every bed now has its own material plate. A job marks the used
  area only on the bed it was started from, and bed 2, 3 … no longer show the hatching of bed 1. New *Clear plate*
  button (🧱) in the bed bar frees the used area of the active bed without restarting the app
- **Job aborted with an unclear reason:** when the board restarts by itself in the middle of a job, the console now
  says so (“the board restarted by itself – usually interference from the spindle or a weak power supply”)
  instead of just “reset”
- **Trace image did not open in some web views:** the picture is now loaded with `onload` instead of `decode()`,
  which could hang when the image was not part of the page
- **Message when no G-code was made:** shows the actual reason (e.g. “images are only engraved with the laser”)
  instead of “no objects”
- **Wiring diagram – terminal labels on top of the part name:** the outer terminals of the CO2 laser power supply
  (AC L, AC N, Anode, Cathode) were labelled inside the box, right over its name. Outer terminals are now labelled
  outside the box

## 0.2.9 Beta

**New**
- **Nesting (like “Nest” in LightBurn):** new icon on the left below “Measure” – packs the parts (selection, otherwise
  everything) tightly on the bed. Settings: spacing between parts, distance to the bed edge, rotation (off / 90° / 45° /
  automatic – tries every 15° step and the angle with the smallest bounding box, but only rotates when it saves space),
  small parts inside holes of large parts, **start point** (top/middle/bottom × left/center/right) and **direction**
  (right, left, up or down – for “center” the finished block is moved to the middle). Parts are placed by their real
  shape, groups and holes stay with their part, unselected shapes stay in place and are avoided. Undo with Ctrl+Z
- **Duplicate with a count or “fill the bed”:** the duplicate button in the toolbar now opens a dialog – enter the number
  of copies or choose “As many as fit on the bed”, optionally nested right away (spacing and edge distance in the dialog,
  rotation, start point and direction as in Nesting). Copies that no longer fit are left out. Ctrl+D still makes one
  quick copy

- **Pocket milling:** “Pocket” now really clears the area (before, the shape was skipped with a warning). Both
  modes from “Pocket mode”: *Parallel* = zigzag passes, *Contour* = rings from the inside out; each finished with a
  clean pass along the wall. Shapes inside the pocket (e.g. text, circles) stay standing as islands. Works for closed
  polylines and circles; stepover 40 % of the bit diameter. The canvas shows the pocket area filled in tool colour

- **Holding tabs (like Estlcam):** under “Milling parameters” set the number of tabs, tab length and tab height for the
  selected shapes. When cutting out (Outside/Inside, closed contours and circles) the tabs are spread evenly; only the
  passes deeper than the tab top move up to tab height over the tab (not all the way up). Tabs are shown as yellow
  marks on the canvas. **Automatic or placed by hand:** “Tabs: Automatic” spreads the count evenly; with “Place tabs”
  you click on a contour to add a tab and on a yellow tab to remove it (automatic tabs are taken over first). Tabs
  placed by hand stay on the contour when the part is moved, rotated or scaled; cutting always starts in the largest
  gap between tabs, never on a tab. **Laser and plasma too:** there the tab has no height – the laser switches off
  (S0) and jumps over the tab; the plasma torch switches off and pierces again after the tab (full pierce sequence,
  no overcut into a tab). The gap on the path is tab length + kerf. Tab settings now have their own panel section
  in all three modes (height only for the mill).
  Warnings if the tabs are higher than the cut depth or do not fit on the contour. The old
  “Holding tabs (mm)” field only worked for single lines and lifted to safe height

- **Detect material with the camera (beta):** new button “🧱 Material (beta)” in the camera window. Works with a
  normal USB webcam once the camera is aligned (🎯): capture the empty bed, put the material on, detect. The sheet
  (also rotated) and its holes/offcuts are found by comparing with the empty bed (fallback without empty-bed image:
  brightness). Preview with green = material, red = holes; drag the four corners to correct by hand; sensitivity and
  minimum hole size adjustable. “Apply” marks everything without material as used in the material sheet. Clearly
  marked as beta with step-by-step guide and tips (light, move the head out of the picture …). It only detects where
  material lies, not which material – that stays the user’s choice (safety, e.g. PVC). Tested with synthetic camera
  images, not yet with a real camera

- **Box generator (like boxes.py):** new box icon in the left toolbar. Width, depth, height (outside or inside),
  material thickness, finger width, with/without lid and kerf; live preview of the panels. Creates 5 or 6 finger-jointed
  panels on the bed (selected, ready to nest). The joints are checked: the panels fill the box walls exactly – no
  overlaps, no gaps (corners belong to front/back). Box types: box with lid, open box, divider tray (dividers across/
  lengthwise with tabs in wall slots, half-lapped where they cross), carrying box (handle holes), drawer (larger front
  plate with finger hole) and box with lift-off lid (two-layer lid). Slots and holes are grouped with their panel.
  **Three more types:** *box with sliding lid* (lower front, liner strips inside carry the lid, retaining strips guide
  it; finger grip in the lid – joints checked like the other boxes), *shelf* (open front, shelf boards with tabs in
  slots of the side walls) and *round box* (corner radius adjustable; the wall is one strip with a living hinge in the
  curves, laser only – the bottom has tabs on the straight sides that sit in notches of the strip; two-layer lid)
- **Several beds in one project (like build plates in Bambu Studio / OrcaSlicer):** all beds lie on the canvas in a grid,
  three per row (from bed 4 on a new row below), with name and part count above each; the active bed is shown normally, the others dimmed. Click an empty spot
  of another bed to switch to it (the view stays put), drag parts onto another bed to move them there. Tab bar above
  the canvas as well – one tab per bed, “＋” adds a bed, double-click the active tab to rename it. Drawing, nesting,
  G-code, simulation and the job always use the active bed, so you work through the beds one by one.
  “✓ Done” marks a finished bed, “Move selection …” puts selected parts (whole groups) on another or a new bed,
  🗑 deletes a bed. Undo works per bed. Nesting has a new option “What doesn't fit → onto more beds”: parts that no
  longer fit go to the next bed (created if needed) and are nested there, until everything is placed. The project file
  (.cncc) keeps all beds in one file (older versions simply see all parts on one bed); the G-code file name contains
  the bed name when there are several beds
- **Wiring diagram for Ruida RDC6445G/S (CO2 laser controller):** board drawn after the Ruida manual (CN0 power,
  CN1 outputs, CN2 inputs, CN3/CN4 limits, AXIS_X…U, CN5/CN6 laser) with plans for power, external drivers (common
  anode), limit switches/NPN sensors, CO2 laser PSU + water flow switch, air relay, door and E-stop, plus a new
  “Inputs/outputs” plan (foot switch, manual laser button, status lamp) as in the manual’s overall wiring diagram;
  the laser PSU shows its mains (AC L/N) and tube (anode/cathode) terminals. Pin names are
  printed vertically like on the board; light housings get dark labels
- **Probing / tool length (mill, GRBL/grblHAL):** new section in the “Machine” tab. *Touch plate*: enter the plate
  thickness, Z probes down until contact and sets Z = plate thickness. *Tool length sensor*: sensor position (machine
  coordinates, “use current position”), height of the trigger point above the bed and material thickness – the tool is
  measured at the sensor and Z is set so that Z = 0 is on the workpiece top (Z at trigger = trigger height − material
  thickness). Two-step probing (fast search, back off 2 mm, slow measure), adjustable search travel, feeds and lift;
  aborts if the probe is already triggered or no contact is made
- **Test limit switches (GRBL):** with hard limits ($21=1) every press of a limit switch causes alarm 1 – even when
  standing still. “🧪 Test limit switches” at the input lights switches $21 off for the test and back on afterwards; if
  the connection drops during the test, $21=1 is restored on the next connect. The alarm 1 message now points to it
- **Reverse spindle direction:** if the spindle turns the wrong way (wiring), a tick in the spindle control swaps
  M3/M4 for the manual control and the generated mill G-code; the status shows the real direction

**Improved**
- **Nesting uses only free material:** used area of the material sheet (from jobs or the camera) and everything
  outside the sheet is avoided, with the same clearance as “lies on used area” (tool width + safety distance)
- **Single arcs outside/inside:** an arc on its own can now be milled outside (away from its centre) or inside
  (towards its centre) – still as a true G2/G3 arc. The tool band on the canvas follows
- **Outside/Inside/Pocket for lines and arcs:** separate lines and arcs whose ends meet are now joined into one closed
  contour when you choose Outside, Inside or Pocket – so a shape drawn from single arcs and lines can be milled outside
  or inside. Segments that do not close stay “on the line”, and the console says so (before, the console said
  “Outside” but they were silently cut on the line)
- **Faster website:** images as WebP in three sizes (phone 480 px, 960 px, large only when zoomed), hero image loads
  first, the video only when scrolled into view, CSS inlined, small logo – hero image 58 KB instead of 262 KB, 8 KB on
  phones. Links in text underlined, subtitle track for the video (accessibility).
  The site is generated with `tools/website/build.py`

**Fixed**
- **Wiring diagram CNC Shield V3 – spindle:** the 0–10 V converter and the relay were both drawn on the same pin
  (Z−). The converter is now on Z+ (also D11 on the shield), shows its own supply (+24V/0V) and its output to the
  VFD (AVI/ACM); the note says that usually only one of the two is needed (router via relay OR VFD via converter)
- **Inside offset failed on curved shapes:** for shapes made of many short segments (arcs, circles from polylines)
  the inside offset sometimes returned nothing at certain tool radii (e.g. exactly 1.5 mm = 3 mm bit), so “Inside”
  or a pocket was skipped with “tool does not fit”. Also removed occasional duplicate contours

## 0.2.8 Beta

**Neu**
- **Anschlussplan – Mikroschritte:** in „Schrittmotoren“ Treiber (A4988, DRV8825, TMC2208, TMC2209) und Mikroschritte wählen –
  die Zeichnung zeigt die Jumper M0/M1/M2 unter jedem Treiber (CNC Shield) bzw. die DIP-Schalter (MKS DLC32 / MAX),
  dazu die passenden Schritte pro mm für Zahnriemen und T8-Spindel
- **Anschlussplan – A-Achse klonen (CNC Shield):** „A-Achse klont X/Y/Z“ zeigt, wo die zwei Jumper für einen zweiten
  Motor (X2, Y2, Z2) hingehören (links A.STP, rechts A.DIR)
- **Anschlussplan – Externe Treiber:** neuer Bereich für TB6600/DM542 an allen Boards – Steuerleitungen (PUL/DIR/ENA mit
  gemeinsamer Masse) an die STEP/DIR-Leiste des Shields bzw. „E S D G“ der MKS-Boards, Motor und eigenes Netzteil am
  Treiber, DIP-Schalter, $0 und Schritte pro mm
- **Webseite** (GitHub Pages, Ordner `docs/`): Englisch und Deutsch, Download-Knopf mit der passenden Datei für
  Mac, Windows oder Linux, Funktionen, Bilder und häufige Fragen; ohne Tracking und ohne Cookies
- **grblHAL flashen:** im Reiter „Board flashen“ kann jetzt direkt die **.zip vom grblHAL Web Builder** gewählt werden.
  CNC Craft erkennt Bootloader, Partitionstabelle und Firmware mit ihren Adressen (ESP32: 0x1000, ESP32-S3: 0x0 /
  0x8000 / 0x10000) und flasht alles in einem Durchgang mit MD5-Prüfung. Gesperrt wird, wenn die Firmware für ein
  anderes Board gebaut ist (z. B. MAX-Firmware auf normalem DLC32), der Chip nicht passt oder der Flash zu klein ist.
  Neue Hilfe „grblHAL zusammenstellen“ mit dem genauen Board-Namen für den Web Builder (z. B. „MKS DLC32 MAX v1,
  8MB+ flash“)
- **grblHAL-Anleitung für die MKS DLC32 MAX im Reiter „Board flashen“** (jedes Board bekommt seine eigene, sie erscheint
  nur beim passenden Board): was im Web Builder auf welchem Reiter anzuhaken ist (General,
  Network/WebUI mit dem Hinweis, dass „Telnet server“ selbst angehakt werden muss, Plugins), was nach dem Flashen zu
  tun ist (USB, WLAN, Verbinden über Port 23) und wie die Weboberfläche aufs Board kommt (index.html.gz hochladen –
  nach jedem Flashen neu) – inkl. Login admin/admin bzw. user/user und Passwort ändern mit $330/$331
- **Zurück zur Original-Firmware der MKS DLC32 MAX:** eigener Abschnitt im Reiter „Board flashen“ – wo die Firmware
  bei Makerbase liegt (.rar erst auspacken), was danach zu tun ist (WLAN mit $50–$54 oder eigenes WLAN der MAX,
  Verbinden über Port 8080). Beide Anleitungen sind eingeklappt und werden nur bei Bedarf aufgeklappt
- **$$-Einstellungen für grblHAL:** die Seite fragt grblHAL nach seinen Einstellungen ($EG/$ES/$ESG) und zeigt sie
  nach den Gruppen des Boards (Spindel, Referenzfahrt, WLAN …) – mit passenden Feldern: Ja/Nein, Achsen-Masken,
  Optionen einzeln abhakbar, Auswahllisten, Passwörter verdeckt, Wertebereich und Hinweis „wirkt erst nach Neustart“.
  Wichtige Werte ($8 Doppelmotoren, Pull-ups, Spindel-PWM, $37, Referenzfahrt $43–$49, WLAN, $300, Werkzeugwechsel,
  Auto-Squaring …) sind in allen 7 Sprachen erklärt, die übrigen mit dem englischen Text von grblHAL. Wichtig:
  Werte wie $4, $21, $22 sind bei grblHAL Masken – die Seite schreibt sie jetzt richtig. Noch nicht an echten
  grblHAL-Boards getestet – Rückmeldungen willkommen
- **Anschlussplan – Motor A als X, Y oder Z:** beim CNC Shield V3 Schritt für Schritt, wie die zwei Jumper neben dem
  A-Steckplatz gesetzt werden (inkl. Warnung: „D12/D13“ nicht mit GRBL 1.1, kein Auto-Squaring). Bei der MKS DLC32 MAX:
  mit der MKS-Firmware ist A eine eigene Achse – für einen eigenen zweiten Motor (z. B. doppeltes X, Y mit
  Auto-Squaring) grblHAL über den grblHAL Web Builder (Board „MKS DLC32 MAX v1“, noch experimentell), Richtung mit $8

**Verbessert**
- **Anschlussplan:** MKS DLC32 V2.1 und MKS DLC32 MAX sehen jetzt aus wie das echte Board – schwarze Platine,
  Stecker an derselben Stelle wie im Makerbase-Pinplan, beim MAX in den Original-Farben (X rot, Y blau, Z grün,
  A lila …), Treibersockel mit DIP-Schaltern, Funkmodul, USB, SD und Hohlstecker. Die Farbmarkierung je Bauteil
  liegt als Rahmen außen herum, damit die Steckerfarbe erkennbar bleibt
- **Anschlussplan:** Maus über ein Kabel oder einen Pin hebt das Kabel hervor (dick und leuchtend, die anderen werden
  blass) – der Tooltip zeigt, von wo nach wo es geht (z. B. „Motor Y2 · 2B → Y2-Motor · 2B“)
- **Anschlussplan CNC Shield V3:** sieht jetzt aus wie das echte Shield (Plan „CNC Shield V3.00“, rote Nachbauten wie
  Osoyoo) – Arduino-Form, blaue Schraubklemme, gelbe Treiber-Sockel mit M0/M1/M2, Endschalter-Leiste rechts, SCL oben
  rechts, echte Pin-Abstände. Motoren Z und A werden unten angeschlossen gezeigt (weniger Kabelsalat)
- README jetzt auf Englisch (Startseite bei GitHub, besser über Google zu finden), deutsche Fassung in `README.de.md`;
  englische README mit englischen Screenshots (`docs/screenshots/en/`);
  GitHub-Projekt mit Beschreibung, Themen (Topics) und Discussions
- README: neuer Abschnitt „Mitwirken“ – wie man helfen kann und offener Hinweis, dass beim Programmieren das
  KI-Werkzeug Claude Code hilft
- **Laser „Füllen + Linie“ mit getrennter Leistung:** die Fläche hat jetzt eigene Werte „Leistung (Füllen)“ und
  „Geschwindigkeit (Füllen)“ – z. B. leicht gravieren mit 30 % und schnell, danach kräftig schneiden mit 100 % und
  langsam. Leistung/Geschwindigkeit oben gelten dann für die Linie. Bestehende Ebenen behalten ihre bisherigen Werte

**Behoben**
- WLAN einrichten mit grblHAL: 📡 WLANs in der Nähe werden jetzt über die Weboberfläche des Boards geholt
  (über USB/Telnet kennt grblHAL das nicht, es kam „Fehler 1“). Geht es nicht, steht der genaue Grund da
- WLAN einrichten mit grblHAL: der Name der Maschine wird jetzt in $320 geschrieben (Name im Heimnetz bei ESP32-Boards) –
  vorher in $300, das nur für Kabel-Netzwerk gilt
- **$$-Seite:** Ja/Nein-Felder zeigten „Spindel an/aus“ statt „Ein/Aus“. Neben Haken-Feldern (Achsen-Masken,
  grblHAL-Optionen) steht jetzt zusätzlich der Gesamtwert als Zahl – zum Ansehen und direkt Eintippen
- **$$-Seite:** WLAN-Passwörter von grblHAL ($75/$77) wurden in der einfachen Ansicht offen angezeigt – jetzt in jeder
  Ansicht verdeckt. Außerdem bleiben die grblHAL-Beschreibungen beim Umschalten zwischen Maschinen erhalten (fehlen sie,
  werden sie einmal automatisch nachgeladen)
- **WLAN einrichten mit grblHAL:** schaltet jetzt auch Telnet ein ($70), falls es aus ist – ohne Telnet konnte CNC Craft
  die Maschine per WLAN nicht finden (grblHAL nutzt Port 23 statt 8080 wie die MKS-Firmware). Danach startet das Board
  mit $REBOOT neu
- grblHAL auf MKS-Boards: CNC Craft schickt kein `[ESP800]` mehr (gab „Fehler 1“ in der Konsole)
- Einstellungen nach dem Flashen zurückspielen: nach einem Firmware-Wechsel (z. B. MKS → grblHAL) werden nur noch die
  Werte geschrieben, die bei beiden dasselbe bedeuten – vorher konnten z. B. $40–$54 falsch belegt werden
- Flashen trennt nur noch die Verbindung, die genau diesen Port benutzt – andere Maschinen bleiben verbunden
- **📡-Suche trennte eine verbundene WLAN-Maschine:** ESP32-Boards (z. B. MKS DLC32) erlauben nur eine Verbindung –
  die Suche nach einer weiteren Maschine hat die bestehende rausgeworfen. Jetzt lässt die Suche verbundene Maschinen
  in Ruhe und zeigt sie als „verbunden als Maschine 1“ an
- Dieselbe Netzwerk-Maschine kann nicht mehr doppelt verbunden werden, auch nicht einmal per Name und einmal per IP
- Mehrere Maschinen: beim Umschalten zeigt das Port-Feld jetzt den Anschluss der ausgewählten Maschine
  (WLAN: „Netzwerk“ mit ihrer IP) – vorher stand dort noch der Port der zuletzt verbundenen

## 0.2.7 Beta

**Neu**
- **Mehrere Maschinen gleichzeitig:** im Reiter „Maschine“ mit „➕ Weitere Maschine“ eine zweite (dritte …)
  Maschine verbinden – z. B. Laser per USB und Fräse per WLAN. Die Liste zeigt alle Maschinen mit Status und
  Job-Fortschritt; anklicken = auswählen. Befehle, Joggen, Konsole, $$ und Jobs gehen immer an die ausgewählte
  Maschine, die anderen arbeiten im Hintergrund weiter. Beim Umschalten wechseln Maschinenart (Fräse/Laser/Plasma),
  Zeichenfläche und Profil automatisch mit. Meldungen aus dem Hintergrund stehen mit „[Maschine 2]“ in der Konsole,
  die Restplatte wird auch nach Hintergrund-Jobs eingetragen – bei der richtigen Maschinenart
- **⛔ Alle stoppen:** hält laufende Jobs auf allen verbundenen Maschinen sofort an (Laser/Spindel aus).
  Beim Schließen des Programms werden alle Maschinen sicher angehalten
- Ein Anschluss kann nicht zweimal verbunden werden (Meldung statt Durcheinander)

## 0.2.6 Beta

**Neu**
- **Update direkt aus der App:** im ⓘ-Fenster gibt es bei einer neuen Version „Jetzt aktualisieren“. CNC Craft lädt
  das Update selbst, prüft die Unterschrift, installiert es und startet neu – kein Deinstallieren, kein Herunterladen
  im Browser mehr. Auf dem Mac entfällt dabei das „Trotzdem öffnen“. Während ein Job läuft, ist es gesperrt.
  Wirkt ab dieser Version: auf diese Version bitte noch ein letztes Mal von Hand aktualisieren
- **G-Code-Icons in der linken Werkzeugleiste:** unten in der Leiste gibt es jetzt drei Icons für
  „G-Code erzeugen“, „G-Code speichern“ und „Simulation“ – gleiche Funktion wie die Knöpfe im rechten Panel
- **Verbrauchte Fläche wird nicht mehr geschnitten:** Formen, die auf schon verbrauchter Fläche der Platte liegen
  (rot markiert), kommen nicht mehr in den G-Code – auch nicht in Simulation, Rahmen-Fahrt und Job. Die Konsole sagt,
  wie viele weggelassen wurden. Bei Gruppen fällt die ganze Gruppe weg. Abschaltbar in „Material-Platte“ mit
  „Formen auf verbrauchter Fläche nicht schneiden“
- **Freischnitt beim Laser:** neue Einstellung „Freischnitt (Anfahrlänge)“ je Laser-Ebene (Linie). Bei geschlossenen
  Konturen startet der Laser so viele mm daneben im Abfall – außen vor dem Teil, bei Löchern im Loch – und fährt
  dann an einer Ecke auf die Kontur. So gibt es keinen Einbrandpunkt an der Kante. Standard 0 = aus.
  (Beim Plasma gibt es das schon: „Anfahrlänge (Lead-in)“ je Schnitt)

**Behoben**
- **Plasma mit „Blechhöhe abtasten“:** am Jobende wird die Z-Verschiebung vom Abtasten (G92) mit G92.1 wieder
  aufgehoben. Vorher blieb sie nach dem Job aktiv, und Z stimmte beim nächsten Job oder beim Fahren von Hand nicht

**Sicherheit**
- **Content-Security-Policy eingeschaltet:** die Oberfläche führt nur noch Programmcode aus, der zur App gehört.
  Selbst wenn einmal fremder Text (z. B. von einem Board oder aus einer Datei) als HTML landen sollte, kann er
  keinen Code mehr starten. Verbindungen ins Internet nur noch zur Update-Prüfung (GitHub); Kamerabilder aus dem
  Netz und der STEP-Import funktionieren weiter

**Projekt**
- README mit Bildern der App (Design, Simulation, Laser, Plasma, Anschlussplan)

## 0.2.5 Beta

**Sicherheit**
- **Dateirechte enger:** die App darf nur noch Dateien lesen und schreiben, die du selbst im Öffnen- oder
  Speichern-Dialog ausgewählt hast (vorher: jede Datei auf dem Rechner). Ziehen aufs Fenster geht weiter wie bisher
- Projekt speichern hängt „.cncc“ nicht mehr selbst an – die Endung kommt vom Speichern-Dialog

## 0.2.4 Beta

**Sicherheit (bitte updaten)**
- **Trennen oder Programm schließen während eines Jobs:** die Maschine wird jetzt vorher sicher angehalten
  (GRBL: Vorschub-Halt, dann Reset – Laser/Spindel aus). Bisher fuhr sie den gepufferten G-Code noch zu Ende,
  und Laser/Spindel konnten danach eingeschaltet bleiben
- Texte von außen werden nicht mehr als HTML ausgeführt: USB-Gerätenamen, Firmware-Antworten von Boards,
  importierte Bibliotheken (Werkzeuge, Laser-Ebenen, Plasma-Schnitte) und eigene Sprachpakete können keinen
  Code mehr in die Oberfläche einschleusen
- `withGlobalTauri` ausgeschaltet (wurde nicht gebraucht)

**Neu**
- **Name der Maschine** im WLAN-Dialog (z. B. „laser-garage“): wird als Netzwerk-Name aufs Board geschrieben
  (Grbl_ESP32/MKS: [ESP112], FluidNC: $Hostname, grblHAL: $300) – auch ohne WLAN-Daten, nur zum Umbenennen.
  Die Maschine ist dann auch als laser-garage.local erreichbar
- **📡-Suche zeigt den Namen** jeder Maschine; Hinweis, wenn mehrere gleiche Boards nicht zu unterscheiden sind
- Verbindungs-Info zeigt den Namen im Netz
- **❤️ Unterstützen:** ❤️-Knopf oben rechts (Ko-fi und GitHub Sponsors), Abschnitt im ⓘ-Fenster und im README,
  „Sponsor“-Knopf auf GitHub; kleiner Hinweis nur nach dem 5., 25. und 100. fertigen Job, mit „Nicht mehr
  anzeigen“ – freiwillig, alle Funktionen bleiben für alle frei

**Verbessert**
- Neue IP automatisch finden: hat die Maschine einen eigenen Namen, wird nur die Maschine mit genau diesem Namen
  genommen – bei mehreren gleichen Boards verbindet sich die App nicht mehr versehentlich mit der falschen

**Projekt**
- CNC Craft steht offiziell unter **GPLv3** (LICENSE); THIRD_PARTY_NOTICES.md mit allen fremden Bestandteilen
  und ihren Quellen; PRIVACY.md (Datenschutz: keine Telemetrie, nur die abschaltbare Update-Prüfung)
- ⓘ-Fenster zeigt Lizenz und Datenschutz-Hinweis
- README: Abschnitte „Sicherheit und Haftung“, „Datenschutz“, „Code Signing Policy“ (Windows-Signierung über die
  SignPath Foundation ist beantragt)

## 0.2.3 Beta

**Neu**
- **📶 WLAN einrichten** (Reiter „Maschine“, bei Boards mit WLAN): Heimnetz oder eigenes WLAN des Boards setzen –
  auch mit Sonderzeichen, die GRBL unterwegs abfängt (! ? ~, Umlaute) oder als Kommentar liest (( ) ;):
  FluidNC bekommt sie %-kodiert, grblHAL schaltet sie kurz mit $39=0 frei, Grbl_ESP32/MKS DLC32 bekommen sie über
  die Weboberfläche des Boards. Das Passwort erscheint nie in der Konsole
- **Board-Auswahl im WLAN-Dialog:** Automatisch (erkannt), MKS DLC32 MAX / neuere MKS-Firmware ($50–$54),
  älteres MKS DLC32 / Grbl_ESP32 ([ESP100]), FluidNC, grblHAL – falls die Erkennung danebenliegt; wird gemerkt
- **MKS DLC32 MAX:** WLAN über die eigenen MKS-Einstellungen $50–$54 (per USB) bzw. [ESP401] über die
  Weboberfläche; die MAX wechselt sofort ins neue WLAN – danach prüft die App per USB, ob das Board angekommen
  ist, und zeigt seine neue IP (kein Neustart nötig)
- **WLANs in der Nähe auswählen:** das Board sucht selbst ([ESP410]) und zeigt die Netze mit Signalstärke und 🔒 –
  Namen anklicken statt abtippen
- **Erst-Einrichtung ohne IP:** Anleitung im Dialog über das eigene WLAN des Boards (MKS: „MKS_DLC…“,
  Passwort 12345678, 192.168.4.1), Knopf „WLAN des Boards einschalten“, 🔎 prüft vor dem Senden, ob das Board
  antwortet. Der Dialog liest per USB aus, ob das Board schon in einem WLAN hängt (dann wird dessen IP
  eingetragen) oder sein eigenes WLAN an hat, und prüft die Adresse alle paar Sekunden selbst
- **🏭 Werkseinstellung** im Reiter „Einstellungen ($$)“: Maschinen-Einstellungen ($RST=$), Nullpunkte ($RST=#)
  oder alles ($RST=*) zurücksetzen – vorher automatisch in eine Datei sichern, danach werden die Werte neu gelesen;
  Warnung, wenn „Alles“ bei ESP32-Boards die WLAN-Zugangsdaten löscht

**Verbessert**
- **WLAN-Suche 📡 zuverlässiger:** zuletzt benutzte/gefundene Adressen, Geräte aus der ARP-Tabelle und Namen wie
  fluidnc.local werden zuerst und mit langer Wartezeit geprüft (für „verschlafene“ ESP32-Boards); zu langsame
  Geräte werden ein zweites Mal gefragt; nur noch EINE Verbindung pro Port (ESP32-Telnet nimmt oft nur einen Client an)
- **Neue IP automatisch finden:** ist die Maschine unter der gespeicherten Adresse nicht erreichbar, sucht das
  Programm sie im Netz und verbindet sich mit der neuen Adresse (gleiche Firmware/gleicher Name wird bevorzugt)
- WLAN-Passwörter werden verdeckt: in der Konsole (z. B. bei $S) und im Einstellungs-Reiter ($52/$54)
- Fehlermeldungen beim WLAN-Senden zeigen die Antwort des Boards
- Konsole warnt bei Einstellungen mit Zeichen, die GRBL abfängt, statt ein verstümmeltes Passwort zu schicken

**Behoben**
- MKS DLC32 MAX: „Invalid $ statement“ beim WLAN-Senden ([ESP100]/[ESP101] gibt es dort nicht) und
  „Fehler 3 – Unbekannter $-Befehl“ beim Öffnen des WLAN-Dialogs ($AP/SSID)
- „Keine Antwort“ beim Umschalten des WLANs wurde als Fehler gemeldet, obwohl es geklappt hatte
- Einstellungen ($…) und ESP-Befehle ([ESP…]) werden unverändert gesendet – bisher wurden ( ) ; % und doppelte
  Leerzeichen entfernt (wie bei G-Code-Kommentaren)

## 0.2.2 Beta

**Neu**
- **Kamera 📷** (wie in LightBurn): frei verschiebbares Kamera-Fenster mit USB-Webcam oder IP-Kamera
  (ESP32-CAM, mjpg-streamer, Handy-App) – zuschauen, Foto speichern, Video aufnehmen, 180° drehen, spiegeln
- **Kamerabild auf der Arbeitsfläche:** entzerrt (Linse + Perspektive) unter der Zeichnung, live oder als
  Standbild – Teile genau aufs Material oder Reststück legen
- **Kamera ausrichten:** Assistent – Linse entzerren, dann 4 Punkte anklicken; der Laser kann dafür 4 Kreuze
  brennen (oder eigene Punkte wie die Bettecken), Lupe zum genauen Treffen, Prüfansicht mit 50-mm-Raster
- **Netzwerk-Suche 📡** (wie der IP-Finder in OpenBuilds): findet FluidNC, grblHAL, Grbl_ESP32 und
  MKS DLC32 im eigenen WLAN/LAN (Ports 23 und 8080, dazu 192.168.4.1 und xTool F1) – mit Firmware und
  Namen aus der Weboberfläche; Klick übernimmt die Adresse
- Ohne Port-Angabe wird beim Verbinden erst Port 23, dann 8080 (MKS-Original-Firmware) probiert
- macOS: Hinweistexte für die Erlaubnisse „Kamera“ und „Lokales Netzwerk“ (Info.plist, Entitlements)

**Behoben**
- Klick auf ⓘ (Info) oben rechts hat den aktuellen Reiter ausgeblendet

## 0.2.1 Beta

**Neu**
- **Bibliotheken sichern:** Fräswerkzeuge, Laser-Ebenen und Plasma-Schnitte als Datei exportieren
  und wieder importieren (Hinzufügen oder Ersetzen) – plus **Komplett-Sicherung** aller drei in einer
  Datei, z. B. vor einer Neuinstallation oder für einen zweiten Rechner
- **Laser-Bibliothek** und **Plasma-Bibliothek** als eigene Seite im Reiter „Werkzeuge“ (wechselt mit dem
  Modus), aufgebaut wie die Werkzeug-Bibliothek der Fräse: Liste, Kopieren, Reihenfolge, Standard (★),
  großer Editor mit Vorschau (Laser: Linie/Füllen mit Abstand und Winkel, DPI-Anzeige;
  Plasma: Seitenansicht mit Einstech- und Schneidhöhe, Anfahrt und Schnittspalt)
- Im Reiter oben **Fräse / Laser / Plasma umschalten** – zeigt jede Bibliothek, ohne den Maschinen-Modus zu ändern
- **Einstellungen überstehen Updates sicher:** alles wird zusätzlich als Datei im App-Datenordner
  gespeichert (eine Sicherung pro Tag, 14 Tage) und beim Start automatisch zurückgeholt, falls es fehlt.
  Der Ordner steht im Info-Fenster (ⓘ)
- Laser-Ebenen bekommen Material, Dicke und Notiz; Plasma-Schnitte Material, Blechdicke, Stromstärke und Notiz

## 0.2.0 Beta

**Neu**
- **3D-Modelle: STEP und 3MF** zusätzlich zu STL laden und als 2D-Kontur übernehmen
  (STEP über OpenCascade/occt-import-js, läuft im Hintergrund, ohne das Programm zu blockieren)
- **Anschlusspläne: Board-Auswahl** wie beim Board-Flasher (Liste nach Hersteller sortiert),
  neue Boards lassen sich einfach ergänzen
- **Update-Prüfung** über GitHub Releases (Info-Fenster ⓘ oben rechts): zeigt neue Versionen
  mit Änderungen und lädt die passende Datei für das eigene System herunter
- **Rechtes Panel in der Breite verstellbar** (Griff am linken Rand ziehen, Doppelklick = Standard),
  im CAM-Bereich und in der Simulation; die Breite wird gemerkt
- **Konsole in der Höhe verstellbar** (Oberkante ziehen, Doppelklick = Standard)

**Verbessert**
- Rechtes Panel ist standardmäßig breiter, die Konsole etwas kleiner – mehr Platz für die Einstellungen
- Anschlussplan-Seite lässt sich im Fenstermodus scrollen

**Bauen**
- Release-Workflow für macOS (Apple Silicon + Intel), Windows und Linux (GitHub Actions)

## 0.1.0 Beta

Erste öffentliche Beta: Design und CAM für Laser, Fräse und Plasma, Simulation, Maschinensteuerung
(GRBL/grblHAL/FluidNC, Marlin, Ruida, K40), Spindel/Laser/Plasma mit Overrides 10–200 % und THC,
Werkzeug-Bibliothek wie in Estlcam, Eingangs-Lämpchen für Endschalter und Taster,
Anschlusspläne, Board flashen, 7 Sprachen.
