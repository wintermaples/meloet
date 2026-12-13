// The face of the plugins feature: what the shell and other features import from it (docs/architecture.md 7).
export { default as FavoriteBox } from "./FavoriteBox.svelte";
export { default as PluginPlaces } from "./PluginPlaces.svelte";
export { default as ScanStoppedDialog } from "./ScanStoppedDialog.svelte";
export { default as ScanStrip } from "./ScanStrip.svelte";
export { default as StartupCommands } from "./StartupCommands.svelte";
export { default as WindowsMenu } from "./WindowsMenu.svelte";
export { scanStripText } from "./scan";
export { categoryHeadingMenu, favoriteRowMenu, keepFavoriteRow, openFavoriteBox } from "./favorites.svelte";
