// The operations of a clip's right-click menu (Arrange.svelte) that are in no menu of the menu bar, done to the chosen
// clips: the command palette lists them under 「選んだクリップ」, and a key can be set for them. The menu's rows name them
// (MenuRow.op) and do the same to the clip pressed.

import { busy, chosenClip } from "../../commands/keyOps";
import { defineOps } from "../../commands/registry";
import type { Ctx, Op } from "../../commands/types";
import { startClipRename } from "../../state/clipName.svelte";
import { t, type TextKey } from "../../text";
import { bounceable } from "./bounce";

const chosen = (c: Ctx) => [...c.state.arrange.selectedClips];

/** An audio clip without 「いいとこ取り」 is chosen: it can be turned round or measured. */
function audio(c: Ctx): boolean {
  const clip = chosenClip(c);
  return clip !== null && clip.audio !== null && clip.comp.length === 0 && !busy(c);
}

function clipOp(id: TextKey, usable: (c: Ctx) => boolean, run: (c: Ctx) => void, key?: () => string): Op {
  return { id, label: id, where: "palette.whereClip", key, usable, run };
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
]);
