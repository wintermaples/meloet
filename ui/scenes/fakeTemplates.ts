// For the fake: templates as Rust's `play/templates.rs` keeps them, for as long as the page lives (the fake keeps only
// their names and kinds). Keeping and deleting are no steps. Adding a track, putting a chain and a new song from a template do
// nothing in the fake.

import type { FakeState } from "./fake";
import { TEMPLATE_NAME_MAX } from "../src/bridge/types";
import type { Change, Command, StatusMessage, StripRef, TemplateKind, TemplatesView } from "../src/bridge/types";

/** As Rust's `templates::name_of`. */
function textOf(text: string): string | null {
  const name = [...text.trim()].slice(0, TEMPLATE_NAME_MAX).join("").trimEnd();
  return name === "" ? null : name;
}

function withTemplate(before: TemplatesView, name: string, kind: TemplateKind, effects: number): TemplatesView {
  if (before.list.some((x) => x.kind === kind && x.name === name)) {
    return { list: before.list.map((x) => (x.kind === kind && x.name === name ? { ...x, effects } : x)) };
  }
  const id = Math.max(0, ...before.list.map((x) => x.id)) + 1;
  return { list: [...before.list, { id, name, kind, effects }] };
}

/** For scenes: a template kept on this PC. */
export function fakeTemplate(state: FakeState, name: string, kind: TemplateKind, effects = 0): void {
  state.library.templates = withTemplate(state.library.templates, name, kind, effects);
}

function stripEffects(state: FakeState, strip: StripRef): number | null {
  const slots =
    strip.kind === "track"
      ? state.song.tracks.find((t) => t.id === strip.id)?.slots
      : strip.kind === "return"
        ? state.song.returns.find((r) => r.bus === strip.bus)?.slots
        : strip.kind === "folder"
          ? state.song.folders.find((f) => f.id === strip.id)?.slots
          : state.song.master.slots;
  return slots ? slots.filter((s) => s !== null).length : null;
}

/** The intents of templates. null: not one of them. */
export function reduceTemplates(state: FakeState, command: Command): Change[] | null {
  let view = state.library.templates;
  let notice: StatusMessage | null = null;
  switch (command.type) {
    case "keepTemplate": {
      const name = textOf(command.name);
      if (name === null) return [];
      const from = command.from;
      if (from.kind === "track" && !state.song.tracks.some((t) => t.id === from.track)) return [];
      const effects = from.kind === "chain" ? stripEffects(state, from.strip) : 0;
      if (effects === null || (from.kind === "chain" && effects === 0)) return [];
      view = withTemplate(view, name, from.kind, effects);
      notice = { id: "templateKept", name };
      break;
    }
    case "deleteTemplate":
      view = { list: view.list.filter((x) => x.id !== command.id) };
      break;
    case "addTrackFromTemplate":
    case "putEffectChain":
    case "newSongFromTemplate":
      return [];
    default:
      return null;
  }
  const changes: Change[] = [];
  if (JSON.stringify(view) !== JSON.stringify(state.library.templates)) changes.push({ section: "library", value: { ...state.library, templates: view } });
  if (notice) changes.push({ section: "status", value: { message: notice } });
  return changes;
}
