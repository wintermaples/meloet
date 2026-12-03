// The buttons that fold away at the head of the mixer band when the row has no room (「ミュートのセット ▾」, then
// 「残したミックス ▾」). Each is a hidden ruler (data-fold-ruler, its width) and a shown slot (data-fold). A lower rank folds
// later: a button counts the rulers of the lower ranks as if they were shown, and leaves the higher ranks out, so the highest
// rank folds first and the answer of one never waits on whether another is shown.

/** Whether the button of `rank`, with the ruler `ruler`, fits in `row` beside the other parts. */
export function foldFits(row: HTMLElement, ruler: HTMLElement, rank: number): boolean {
  const style = getComputedStyle(row);
  const gap = parseFloat(style.columnGap) || 0;
  let used = (parseFloat(style.paddingLeft) || 0) + (parseFloat(style.paddingRight) || 0);
  let parts = 0;
  for (const el of row.children) {
    if (!(el instanceof HTMLElement) || el === ruler || el.hasAttribute("data-fold") || el.classList.contains("m-spacer")) continue;
    const other = el.getAttribute("data-fold-ruler");
    if (other !== null && Number(other) >= rank) continue;
    used += el.offsetWidth;
    parts += 1;
  }
  // The spacer is a part too, with its gap.
  used += gap * parts;
  return used + ruler.offsetWidth + gap <= row.clientWidth;
}

/** Keeps `set(fits)` up to date while the row or any ruler in it changes size. Returns the stop. */
export function watchFold(row: HTMLElement, ruler: HTMLElement, rank: number, set: (fits: boolean) => void): () => void {
  const measure = () => set(foldFits(row, ruler, rank));
  const seen = new ResizeObserver(measure);
  seen.observe(row);
  for (const el of row.querySelectorAll<HTMLElement>(":scope > [data-fold-ruler]")) seen.observe(el);
  measure();
  return () => seen.disconnect();
}
