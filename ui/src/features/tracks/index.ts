// The face of the tracks feature: what the shell and other features import from it (docs/architecture.md 7).
export { default as TemplateBox } from "./TemplateBox.svelte";
export { default as TrackHeads } from "./TrackHeads.svelte";
export { addTrackRows, belowMenuBar, chainRows, deleteRows, newSongRows, openTemplateBox } from "./templates.svelte";
export { TRACK_COLORS, trackRows, vocalInputRows } from "./trackMenu";
import "./ops";
