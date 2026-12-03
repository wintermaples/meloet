// The layouts of a sound made of the song's audio (「並べ方」), as the params panel and the clip menus name them.

import type { SamplerLayout } from "../bridge";
import type { TextKey } from "../text";

/** In the order of the choices of 「並べ方」 and of the rows of 「音色にする ▸」. */
export const SAMPLER_LAYOUTS: readonly (readonly [SamplerLayout, TextKey])[] = [
  ["keys", "sampler.layoutKeys"],
  ["onsets", "sampler.layoutOnsets"],
  ["beats", "sampler.layoutBeats"],
];
