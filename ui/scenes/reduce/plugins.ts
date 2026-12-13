// The fake's steps for the intents of `Command::Plugins` (crates/meloet-protocol/src/command/plugins.rs), each asked in this order.
// An intent not here, or that none of its steps answers, is answered by fake.ts's `reduce`.

import type { PluginsCommand } from "../../src/bridge/generated/PluginsCommand";
import type { Routes } from "./index";
import { pluginFavorites, startupCommands } from "./steps";

export const pluginsRoutes: Routes<PluginsCommand> = {
  keepPluginFavorite: [pluginFavorites],
  shelfChooseFavorite: [pluginFavorites],
  renamePluginFavorite: [pluginFavorites],
  setPluginFavoriteCategory: [pluginFavorites],
  deletePluginFavorite: [pluginFavorites],
  renamePluginFavoriteCategory: [pluginFavorites],
  addStartupCommand: [startupCommands],
  setStartupCommand: [startupCommands],
  removeStartupCommand: [startupCommands],
  runStartupCommand: [startupCommands],
};
