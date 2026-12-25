// The print sheet's typefaces, registered for the canvas preview (screens/print/SheetCanvas.tsx).
// Arimo is the BIR forms' face: one variable file per style (wght 100-900), Tinos its metric twin in two
// static weights. These WOFF2 files are lossless transcodes of the same sheet-font TTF subsets
// crates/bir-sheet/fonts/ carries for the PDF and raster painters, not independently hinted copies.
// Licensed OFL, like Inter.
// Import once for its side effect, from App.tsx beside "./theme/fonts"; do not import the .woff2 files elsewhere.
import Arimo from "./fonts/arimo-latin-wght-normal.woff2";
import "./fonts/arimo-latin-wght-italic.woff2";
import Tinos from "./fonts/tinos-latin-400-normal.woff2";
import "./fonts/tinos-latin-700-normal.woff2";

/** The families the sheet font files register under ("Arimo", "Tinos"), as the frozen CSS names them. */
export const SHEET_FONTS = { arimo: Arimo, tinos: Tinos } as const;
