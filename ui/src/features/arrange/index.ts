// The face of the arrange feature: what the shell and other features import from it (docs/architecture.md 7).
export { default as Arrange } from "./Arrange.svelte";
export { default as ClashHead } from "./ClashHead.svelte";
export { default as FileDropNotice } from "./FileDropNotice.svelte";
export { clashMenuRow } from "./clash";
export { dropPlaceAt, overDropArea } from "./fileDrag.svelte";
export { clipWaves, framesPerPx, takeTiming, type WaveClip, waveLevel, waveLook, type WaveLook } from "./wave";
export type { WaveBook } from "./wavePeaks.svelte";
import "./ops";
