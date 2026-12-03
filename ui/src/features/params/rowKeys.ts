// ← → on a parameter list (the focus is on the list, not on a row's control) move the chosen row's value
// (spec 4 "In the parameters: move the value / move it finely"). The row's own control does the step; an on/off row
// is turned on by → and off by ←.

/** true when the key was taken: it does not go on to the keys of the rest of the app. */
export function arrowToChosenRow(ev: KeyboardEvent, list: HTMLElement | undefined, param: number | null): boolean {
  if (ev.key !== "ArrowLeft" && ev.key !== "ArrowRight") return false;
  if (ev.ctrlKey || ev.metaKey || ev.altKey || ev.isComposing || param === null || !list) return false;
  ev.preventDefault();
  ev.stopPropagation();
  const row = list.querySelector<HTMLElement>(`[data-param="${param}"]`);
  const control = row?.querySelector<HTMLElement>('[role="slider"]');
  if (control) {
    control.dispatchEvent(new KeyboardEvent("keydown", { key: ev.key, code: ev.code, shiftKey: ev.shiftKey, bubbles: true, cancelable: true }));
    return true;
  }
  // An on/off row: → turns it on, ← off (the row's own switch is pressed, so it acts as a click would).
  const toggle = row?.querySelector<HTMLButtonElement>('[role="switch"]');
  if (!toggle || toggle.disabled || row!.classList.contains("disabled")) return true;
  if ((toggle.getAttribute("aria-checked") === "true") !== (ev.key === "ArrowRight")) toggle.click();
  return true;
}
