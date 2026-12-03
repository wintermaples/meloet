// The pan knob's needle and the shortest fader of the mixer. Pure functions that do not know the DOM.
// The fader scale (dB and a place on it, the scale marks) is in geom/faderScale.ts.

/** Pan knob needle angle (degrees). Far left −150, far right 150 (L 20 is −30° in the scene mixer). */
export function panAngle(pan: number): number {
  return (pan / 100) * 150;
}

/** The shortest fader length (px at 100 %). The band table in spec 3: 「516 (toolbar 32 + strips 484; keeps a fader length of 120)」. */
export const FADER_MIN = 120;
