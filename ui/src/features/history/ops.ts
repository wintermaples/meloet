// What the history feature hands to the command palette: each macro, by its name (not by its place in 「型を行う ▸」, which
// changes).

import { songBusy } from "../../commands/keydown";
import { fold } from "../../commands/palette";
import { provideRows } from "../../commands/registry";
import { macroOperations } from "./macros";

provideRows("macros", (c) => macroOperations(c.state, songBusy(c.state), c.deps.send, fold));
