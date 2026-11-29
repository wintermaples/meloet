// The voice of a vocal take (round 13, V5), binary, version 1, little-endian: the reply of `voice_pitch`. The layout is
// fixed in crates/meloet-protocol/src/r13_v5.rs. A take never changes once made (fixing a note gives the clip a take
// with a new id), so the voice is fetched once and kept by the take's id.

import { VOICE_BLOB_LEN, VOICE_HEADER_LEN, VOICE_KIND, VOICE_VERSION } from "./generated/r13v5";

/** One note of the voice. Frames are of the take's file at its own rate, from the file's start. */
export interface VoiceBlob {
  /** The frames `from..to`. `from` names the blob in `fixPitch`. */
  from: number;
  to: number;
  /** The mean pitch as sung (a MIDI note number with its fraction); NaN when no pitch is found in the range. */
  note: number;
  /** How far it is moved, in cents. */
  cents: number;
  /** 「揺れを平らに」, 0..100. */
  flatten: number;
}

export interface Voice {
  take: number;
  /** The file frame of point 0, and the frames from one point to the next. */
  first: number;
  hop: number;
  /** In the order of `from`, none over another. */
  blobs: VoiceBlob[];
  /** The measured pitch at each point; NaN where no voice sounds. */
  notes: Float32Array;
}

export function decodeVoice(data: ArrayBuffer | ArrayBufferView): Voice {
  const view = ArrayBuffer.isView(data) ? new DataView(data.buffer, data.byteOffset, data.byteLength) : new DataView(data);
  if (view.byteLength < VOICE_HEADER_LEN) throw new Error(`voice is ${view.byteLength} bytes, shorter than the header`);
  if (view.getUint8(0) !== VOICE_KIND) throw new Error(`voice kind ${view.getUint8(0)}, expected ${VOICE_KIND}`);
  if (view.getUint8(1) !== VOICE_VERSION) throw new Error(`voice version ${view.getUint8(1)}, expected ${VOICE_VERSION}`);
  const n = view.getUint32(8, true);
  const m = view.getUint32(12, true);
  const expected = VOICE_HEADER_LEN + VOICE_BLOB_LEN * n + 4 * m;
  if (view.byteLength !== expected) throw new Error(`voice is ${view.byteLength} bytes, the header says ${expected}`);
  const blobs: VoiceBlob[] = [];
  for (let i = 0, p = VOICE_HEADER_LEN; i < n; i++, p += VOICE_BLOB_LEN) {
    blobs.push({
      from: view.getFloat64(p, true),
      to: view.getFloat64(p + 8, true),
      note: view.getFloat32(p + 16, true),
      cents: view.getInt16(p + 20, true),
      flatten: view.getUint8(p + 22),
    });
  }
  const notes = new Float32Array(m);
  for (let i = 0, p = VOICE_HEADER_LEN + VOICE_BLOB_LEN * n; i < m; i++, p += 4) notes[i] = view.getFloat32(p, true);
  return { take: view.getUint32(4, true), first: view.getFloat64(16, true), hop: view.getFloat64(24, true), blobs, notes };
}

/** Writes the voice binary (the fake and the tests). */
export function encodeVoice(v: Voice): ArrayBuffer {
  const bytes = new ArrayBuffer(VOICE_HEADER_LEN + VOICE_BLOB_LEN * v.blobs.length + 4 * v.notes.length);
  const view = new DataView(bytes);
  view.setUint8(0, VOICE_KIND);
  view.setUint8(1, VOICE_VERSION);
  view.setUint32(4, v.take, true);
  view.setUint32(8, v.blobs.length, true);
  view.setUint32(12, v.notes.length, true);
  view.setFloat64(16, v.first, true);
  view.setFloat64(24, v.hop, true);
  let p = VOICE_HEADER_LEN;
  for (const b of v.blobs) {
    view.setFloat64(p, b.from, true);
    view.setFloat64(p + 8, b.to, true);
    view.setFloat32(p + 16, b.note, true);
    view.setInt16(p + 20, b.cents, true);
    view.setUint8(p + 22, b.flatten);
    p += VOICE_BLOB_LEN;
  }
  v.notes.forEach((note, i) => view.setFloat32(p + 4 * i, note, true));
  return bytes;
}

/** How many voices are kept: undo and redo go back to takes that were just shown. */
export const KEEP_VOICES = 16;

/** Fetches the voice of each take once and keeps the newest KEEP_VOICES. A fetch that fails is forgotten, so the next `get` tries again. */
export class VoiceStore {
  private readonly pending = new Map<number, Promise<Voice>>();
  /** The one used last is last. */
  private readonly ready = new Map<number, Voice>();
  private generation = 0;

  constructor(private readonly fetch: (take: number) => Promise<ArrayBuffer>) {}

  get(take: number): Promise<Voice> {
    const had = this.peek(take);
    if (had) return Promise.resolve(had);
    let p = this.pending.get(take);
    if (!p) {
      const generation = this.generation;
      const asked: Promise<Voice> = this.fetch(take)
        .then((bytes) => {
          if (generation !== this.generation) return this.get(take);
          const voice = decodeVoice(bytes);
          if (voice.take !== take) throw new Error(`asked for the voice of take ${take}, got ${voice.take}`);
          this.ready.set(take, voice);
          for (const id of this.ready.keys()) {
            if (this.ready.size <= KEEP_VOICES) break;
            this.ready.delete(id);
          }
          return voice;
        })
        .finally(() => {
          if (this.pending.get(take) === asked) this.pending.delete(take);
        });
      p = asked;
      this.pending.set(take, p);
    }
    return p;
  }

  /** The voice if it is here already; it counts as used now. */
  peek(take: number): Voice | undefined {
    const voice = this.ready.get(take);
    if (voice) {
      this.ready.delete(take);
      this.ready.set(take, voice);
    }
    return voice;
  }

  /** Another song came: take ids start again per song. */
  clear(): void {
    this.generation += 1;
    this.pending.clear();
    this.ready.clear();
  }
}
