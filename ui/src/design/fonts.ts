// The entry that loads the fonts. Imported once from main.ts.
// The woff2 files from @fontsource are used unchanged (OFL-1.1). IBM Plex Sans JP comes through our own
// @font-face rules over the same files (plex-sans-jp.css, written by tools/fonts/plex-ranges.mjs).
import "./plex-sans-jp.css";
import "@fontsource/ibm-plex-mono/400.css";
import "@fontsource/ibm-plex-mono/500.css";
import "@fontsource/ibm-plex-mono/600.css";

export { fontFamily } from "./tokens";
