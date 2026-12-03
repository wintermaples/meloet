// The fake's steps for the intents of `Command::Export` (crates/meloet-protocol/src/command/export.rs), each asked in this order.
// An intent not here, or that none of its steps answers, is answered by fake.ts's `reduce`.

import type { ExportCommand } from "../../src/bridge/generated/ExportCommand";
import type { Routes } from "./index";
import { exportDialog } from "./steps";

export const exportRoutes: Routes<ExportCommand> = {
  openExport: [exportDialog],
  closeExport: [exportDialog],
  setExport: [exportDialog],
  chooseExportPlace: [exportDialog],
  startExport: [exportDialog],
  cancelExport: [exportDialog],
  showExported: [exportDialog],
  playExported: [exportDialog],
  openHandoff: [exportDialog],
  openPack: [exportDialog],
};
