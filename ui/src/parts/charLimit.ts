// `use:charLimit={max}` on a name box: at most `max` characters as Rust counts them (`chars()`, code points), where `maxlength`
// would count UTF-16 units. Left alone while an IME composes; fitted when the composition ends.
import type { Action } from "svelte/action";

/**
 * `value` cut to `max` characters after typing put the caret at `caret` (a UTF-16 index), or null when it fits.
 * As `maxlength` does, what was just put in before the caret is dropped first; never half a character.
 */
export function fitChars(value: string, caret: number, max: number): { value: string; caret: number } | null {
  const over = [...value].length - max;
  if (over <= 0) return null;
  const before = [...value.slice(0, caret)];
  const kept = before.slice(0, Math.max(0, before.length - over)).join("");
  const rest = [...value.slice(caret)].slice(0, max - [...kept].length).join("");
  return { value: kept + rest, caret: kept.length };
}

export const charLimit: Action<HTMLInputElement, number> = (el, max) => {
  let limit = max;
  const fit = () => {
    const r = fitChars(el.value, el.selectionStart ?? el.value.length, limit);
    if (!r) return;
    el.value = r.value;
    el.setSelectionRange(r.caret, r.caret);
    // `bind:value` hears it.
    el.dispatchEvent(new Event("input", { bubbles: true }));
  };
  const oninput = (e: Event) => {
    if (!(e instanceof InputEvent && e.isComposing)) fit();
  };
  el.addEventListener("input", oninput);
  el.addEventListener("compositionend", fit);
  return {
    update(next: number) {
      limit = next;
    },
    destroy() {
      el.removeEventListener("input", oninput);
      el.removeEventListener("compositionend", fit);
    },
  };
};
