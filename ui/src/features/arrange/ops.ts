// The operations of a clip's right-click menu (Arrange.svelte) that are in no menu of the menu bar, done to the chosen
// clips: the command palette lists them under 「選んだクリップ」, and a key can be set for them. The menu's rows name them
// (MenuRow.op) and do the same to the clip pressed.

import type { SamplerLayout } from "../../bridge";
import { busy, chosenClip } from "../../commands/keyOps";
import { defineOps } from "../../commands/registry";
import type { Ctx, Op } from "../../commands/types";
import { compable } from "../../model/comp";
import type { ListRow } from "../../parts/menu/list";
import { startClipRename } from "../../state/clipName.svelte";
import { closeComp, compBand, openComp } from "../../state/compState.svelte";
import { t, type TextKey } from "../../text";
import { bounceable } from "./bounce";

const chosen = (c: Ctx) => [...c.state.arrange.selectedClips];

/** An audio clip without 「いいとこ取り」 is chosen: it can be turned round or measured. */
function audio(c: Ctx): boolean {
  const clip = chosenClip(c);
  return clip !== null && clip.audio !== null && clip.comp.length === 0 && !busy(c);
}

function clipOp(id: string, usable: (c: Ctx) => boolean, run: (c: Ctx) => void, key?: () => string, label = id as TextKey): Op {
  return { id, label, where: "palette.whereClip", key, usable, run };
}

defineOps("arrange", () => [
  clipOp(
    "menu.renameClip",
    (c) => chosenClip(c) !== null && !busy(c),
    (c) => {
      const clip = chosenClip(c);
      if (clip) startClipRename(clip.id);
    },
    () => t("key.renameTrack"),
  ),
  clipOp("menu.reverse", audio, (c) => c.deps.send({ type: "reverseClips", clips: chosen(c) })),
  clipOp("menu.normalize", audio, (c) => c.deps.send({ type: "normalizeClips", clips: chosen(c) })),
  clipOp(
    "menu.bounceClips",
    (c) => {
      const clip = chosenClip(c);
      return clip !== null && clip.audio === null && !busy(c) && bounceable(c.state.song.tracks, c.state.arrange.selectedClips);
    },
    (c) => c.deps.send({ type: "bounceToAudio", clips: chosen(c) }),
  ),
  // The chosen clip shows in the piano roll when the band opens; an open band stays open.
  clipOp(
    "arrange.openInPianoRoll",
    (c) => chosenClip(c)?.audio === null,
    (c) => {
      if (chosenClip(c)?.audio === null && !c.state.workspace.layout.lower.some((b) => b.band === "pianoRoll"))
        c.deps.send({ type: "toggleBand", band: "pianoRoll" });
    },
    undefined,
    "menu.openInPianoRoll",
  ),
  {
    ...clipOp(
      "menu.comp",
      (c) => audioClip(c) !== null && compable(audioClip(c)!),
      (c) => {
        const clip = audioClip(c);
        if (clip && compable(clip)) {
          if (compBand.clip === clip.id) closeComp();
          else openComp(clip.id);
        }
      },
    ),
    checked: (c) => audioClip(c) !== null && compBand.clip === audioClip(c)!.id,
    hint: needsTakes,
  },
  {
    ...clipOp(
      "takeTable.open",
      (c) => audioClip(c) !== null && compable(audioClip(c)!),
      (c) => {
        const clip = audioClip(c);
        if (!clip || !compable(clip)) return;
        c.deps.send(c.state.workspace.takeTable?.clip === clip.id ? { type: "closeTakeTable" } : { type: "openTakeTable", clip: clip.id });
      },
    ),
    checked: (c) => audioClip(c) !== null && c.state.workspace.takeTable?.clip === audioClip(c)!.id,
    hint: needsTakes,
  },
  clipOp(
    "menu.extractGroove",
    (c) => chosenClip(c) !== null && !busy(c),
    (c) => {
      const clip = chosenClip(c);
      if (clip && !busy(c)) c.deps.send({ type: "extractGroove", clip: clip.id });
    },
  ),
  {
    id: "menu.makeSampler",
    label: "menu.makeSampler",
    where: "palette.whereClip",
    usable: sampled,
    items: (c) =>
      SAMPLER_LAYOUTS.map(([layout, label]): ListRow => ({
        kind: "row",
        label: t(label),
        id: label,
        usable: sampled(c),
        run: () => {
          const clip = audioClip(c);
          if (clip && sampled(c)) c.deps.send({ type: "makeSampler", clip: clip.id, layout });
        },
      })),
  },
]);

/** The chosen clip when it is an audio clip. */
function audioClip(c: Ctx) {
  const clip = chosenClip(c);
  return clip && clip.audio !== null ? clip : null;
}

const needsTakes = (c: Ctx): TextKey | undefined => {
  const clip = audioClip(c);
  return clip && !compable(clip) ? "comp.needsTakes" : undefined;
};

/** 「音色にする ▸」: an audio clip without 「いいとこ取り」 is chosen and the song can change. */
const sampled = (c: Ctx) => {
  const clip = audioClip(c);
  return clip !== null && clip.comp.length === 0 && !busy(c);
};

const SAMPLER_LAYOUTS: readonly (readonly [SamplerLayout, TextKey])[] = [
  ["keys", "sampler.layoutKeys"],
  ["onsets", "sampler.layoutOnsets"],
  ["beats", "sampler.layoutBeats"],
];
