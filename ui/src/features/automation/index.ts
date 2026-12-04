// The face of the automation feature: what the shell and other features import from it (docs/architecture.md 7).
export { default as AutoLane } from "./AutoLane.svelte";
export { default as LaneAddRow } from "./LaneAddRow.svelte";
export { default as LaneHead } from "./LaneHead.svelte";
export { default as LaneOverlay, type LaneOverlayData } from "./LaneOverlay.svelte";
export { default as WriteLine } from "./WriteLine.svelte";
export { laneAddOpenFor, openLaneAdd } from "./laneAdd.svelte";
export { laneMenu } from "./laneMenu";
