// The screen's copy of the Rust state. Components read `current`; they never change the state
// themselves. To change something, they `send` an intent and wait for the patch.

import {
  connect,
  post as bridgePost,
  send as bridgeSend,
  type AppState,
  type Command,
  type Event,
  type Telemetry,
} from "../bridge";
import { asSong, heardEntry as entryHeard } from "../time/heard";
import { noteCopied } from "./copied";

let state = $state.raw<AppState | null>(null);
let rev = $state(0);
let failure = $state<string | null>(null);
let connected = $state(false);
let telemetry = $state.raw<Telemetry | null>(null);
let heardEntry = $state<number | null>(null);

export const current = {
  get state(): AppState | null {
    return state;
  },
  get rev(): number {
    return rev;
  },
  get failure(): string | null {
    return failure;
  },
  /** True once `send` works. The first state can arrive a moment before this. */
  get connected(): boolean {
    return connected;
  },
  /** The latest telemetry. Sent about 60 times a second while something moves. */
  get telemetry(): Telemetry | null {
    return telemetry;
  },
  /** While another order of the sections is heard, which entry of it sounds. */
  get heardEntry(): number | null {
    return heardEntry;
  },
};

const eventListeners = new Set<(e: Event) => void>();
const telemetryListeners = new Set<(t: Telemetry) => void>();

/** Key on/off and pedal events, called the moment they arrive (before any re-render). */
export function onEvent(listener: (e: Event) => void): () => void {
  eventListeners.add(listener);
  return () => eventListeners.delete(listener);
}

/** Every telemetry message, called the moment it arrives. */
export function onTelemetry(listener: (t: Telemetry) => void): () => void {
  telemetryListeners.add(listener);
  return () => telemetryListeners.delete(listener);
}

/** Once the screen is up a failure is not shown (only before the first state): the console has every one. */
function failed(e: unknown): void {
  console.error("meloet:", e);
  failure = String(e);
}

export async function start(): Promise<void> {
  try {
    await connect({
      onState(next, nextRev) {
        state = next;
        rev = nextRev;
      },
      onEvent(e) {
        for (const listener of eventListeners) listener(e);
      },
      onTelemetry(raw) {
        // While another order of the sections is heard, the position is counted in what is heard. The screen shows the
        // song, so everything reads it as a place of the song.
        const pieces = state?.timeline.sections.heard?.pieces ?? null;
        const entry = pieces && raw.position?.state === "playing" ? entryHeard(pieces, raw.position.tick) : null;
        if (entry !== heardEntry) heardEntry = entry;
        const t = asSong(raw, pieces);
        telemetry = t;
        for (const listener of telemetryListeners) listener(t);
      },
      onError: failed,
    });
    connected = true;
  } catch (e) {
    failed(e);
  }
}

/** Resolves to the rev after the command (null if it failed). The same rev as before means nothing changed. */
export function send(command: Command): Promise<number | null> {
  noteCopied(command);
  return bridgeSend(command).catch((e) => {
    failed(e);
    return null;
  });
}

/** Sends a command without waiting for its rev: the keys of the PC keyboard, which must not wait for one another. */
export function post(command: Command): void {
  bridgePost(command).catch(failed);
}
