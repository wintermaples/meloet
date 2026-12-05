// The fake's part of the materials of the shelf. The fake reads no folder and plays nothing: two made-up folders as
// the proposal card's picture has them; choosing a row only marks it as sounding, a star and taking a folder off change the list,
// and placing says on the status line what Rust would have put in (no clip is made here). A row only in the cloud is made
// ready (「読み込み中」) when chosen, and its use says so on the status line, as Rust does.
import type { FakeState } from "./fake";
import type { Change, Command, MaterialView, MaterialsView } from "../src/bridge/types";

const item = (id: number, folder: number, path: string, lengthMs: number | null, tempoCenti: number | null, more: Partial<MaterialView> = {}): MaterialView => ({
  id,
  folder,
  path,
  lengthMs,
  tempoCenti,
  tempoGuessed: false,
  key: null,
  star: false,
  onlineOnly: false,
  ...more,
});

/** 「~/音の素材/ドラム」 with a kick, an 808 in C, a loop of 120 and a groove whose tempo the onsets gave; 「~/音の素材/ベース」 with two. */
export function fakeMaterials(): MaterialsView {
  return {
    folders: [
      { id: 1, shownPath: "~/音の素材/ドラム", missing: false },
      { id: 2, shownPath: "~/音の素材/ベース", missing: false },
    ],
    items: [
      item(11, 1, "groove_02.wav", 8_000, 9_000, { tempoGuessed: true }),
      item(12, 1, "kick_808_long.wav", 1_200, null, { key: { root: 0, minor: false } }),
      item(13, 1, "kick_tight_01.wav", 400, null, { star: true }),
      item(14, 1, "ループ/kickloop_120bpm.wav", 4_000, 12_000),
      item(21, 2, "bass_Am_95bpm.flac", 10_105, 9_500, { key: { root: 9, minor: true } }),
      item(22, 2, "sub_hit_F#.ogg", null, null, { key: { root: 6, minor: false } }),
    ],
    scanning: false,
    cut: false,
  };
}

/**
 * The same folders with a file of each only in the cloud (OneDrive's "online only"): listed without being read, so no length;
 * the tempo and the key are their names'.
 */
export function fakeMaterialsOnlineOnly(): MaterialsView {
  const view = fakeMaterials();
  const cloud = { onlineOnly: true };
  view.items.splice(0, 0, item(15, 1, "fill_snare_100bpm.wav", null, 10_000, cloud));
  view.items.splice(6, 0, item(23, 2, "bass_slide_Dm.wav", null, null, { ...cloud, key: { root: 2, minor: true } }));
  return view;
}

const ONLINE_ONLY: Change = { section: "status", value: { message: { id: "materialOnlineOnly" } } };

/** `null`: not this command. */
export function reduceMaterials(state: FakeState, command: Command): Change[] | null {
  const shelf = state.shelf;
  const materials = state.materials;
  const onlineOnly = (id: number | null) => materials.items.some((i) => i.id === id && i.onlineOnly);
  switch (command.type) {
    case "selectMaterial": {
      const cloud = onlineOnly(command.material);
      const chosen: Change = {
        section: "shelf",
        value: { ...shelf, material: command.material === null ? null : { material: command.material, state: cloud ? "loading" : "playing" } },
      };
      return cloud ? [chosen, ONLINE_ONLY] : [chosen];
    }
    case "stopMaterial":
      return shelf.material ? [{ section: "shelf", value: { ...shelf, material: { ...shelf.material, state: "stopped" } } }] : [];
    case "toggleMaterialStar":
      return [
        {
          section: "materials",
          value: { ...materials, items: materials.items.map((i) => (i.id === command.material ? { ...i, star: !i.star } : i)) },
        },
      ];
    case "removeMaterialFolder":
      return [
        {
          section: "materials",
          value: {
            ...materials,
            folders: materials.folders.filter((f) => f.id !== command.folder),
            items: materials.items.filter((i) => i.folder !== command.folder),
          },
        },
      ];
    case "addMaterialFolder":
    case "rescanMaterials":
      return [];
    case "placeMaterial": {
      const found = materials.items.find((i) => i.id === command.material);
      if (!found) return [];
      if (found.onlineOnly) return [ONLINE_ONLY];
      const file = found.path.slice(found.path.lastIndexOf("/") + 1);
      return [
        {
          section: "status",
          value: { message: { id: "audioImported", file, track: { number: state.song.tracks.length + 1, name: "歌 1" }, tick: command.at?.tick ?? 0, count: 1, skipped: 0 } },
        },
      ];
    }
    default:
      return null;
  }
}
