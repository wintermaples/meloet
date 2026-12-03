// The fake's steps for the intents of `Command::Shelf` (crates/meloet-protocol/src/command/shelf.rs), each asked in this order.
// An intent not here, or that none of its steps answers, is answered by fake.ts's `reduce`.

import type { ShelfCommand } from "../../src/bridge/generated/ShelfCommand";
import type { Routes } from "./index";
import { drumPatterns, materials, pack, sampler, unadd } from "./steps";

export const shelfRoutes: Routes<ShelfCommand> = {
  stopSample: [drumPatterns],
  fetchPack: [pack],
  packLater: [pack],
  stopPackFetch: [pack],
  addMaterialFolder: [materials],
  removeMaterialFolder: [materials],
  rescanMaterials: [materials],
  selectMaterial: [materials],
  stopMaterial: [materials],
  placeMaterial: [materials],
  toggleMaterialStar: [materials],
  makeSampler: [sampler],
  makeSamplerFromFile: [sampler],
  setSamplerLayout: [sampler],
  setSamplerKeys: [sampler],
  removeAddedFile: [unadd],
  confirmRemoveAddedFile: [unadd],
  cancelRemoveAddedFile: [unadd],
};
