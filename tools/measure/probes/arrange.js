// page_probe.py: the arrange moved sideways (Shift + wheel), clips dragged, and the arrange zoomed (Ctrl + wheel). A wheel
// event a frame, each sent in a task after the frame as a real wheel event comes (arrange_parts.py --how task does the same
// through MELOET_PIPE); a drag is a press on a clip, a move a frame for 4 frames, and the release, as ui/src/dev/script.ts
// drags a note. The record has the shape of ui/src/dev/script.ts and is also written as ui-script.json, so
// ui_script_summary.py reads it with the frame profile. Give a song with clips on several tracks (make_song.py --tracks 24).
const PARTS = [["arScroll", 600], ["arDrag", 50], ["arZoom", 200]];
const frame = () => new Promise((r) => requestAnimationFrame(r));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const settle = () => new Promise((done) => queueMicrotask(() => queueMicrotask(done)));
const lanes = () => document.querySelector(".lanes-view");
const labels = () => [...document.querySelectorAll(".clip-label")];
const began = performance.now();
while (!(lanes() && labels().length > 0)) {
  if (performance.now() - began > 60000) throw new Error("the arrange did not show clips");
  await sleep(200);
}
await sleep(1500);
// The ruler's strip moves with a scroll, the labels' places and widths change with a zoom or a clip moved. While a clip is
// dragged its label is drawn again moved by a transform; the clip's own label comes back at its new place with Rust's answer.
const places = () => labels().filter((e) => !e.style.transform).map((e) => `${e.style.left}/${e.style.width}`).join(",");
const dragged = () => labels().some((e) => e.style.transform);
const shape = () => `${document.querySelector(".bar-strip")?.style.transform}|${places()}`;

let direction = 1;
async function wheel(kind) {
  const el = lanes();
  const r = el.getBoundingClientRect();
  const before = shape();
  const atMs = performance.now();
  el.dispatchEvent(
    new WheelEvent("wheel", {
      deltaY: kind === "arScroll" ? 100 * direction : -100 * direction,
      deltaMode: 0,
      shiftKey: kind === "arScroll",
      ctrlKey: kind === "arZoom",
      clientX: r.left + r.width / 2,
      clientY: r.top + 40,
      bubbles: true,
      cancelable: true,
      composed: true,
    }),
  );
  await settle();
  return { atMs, inputMs: performance.now() - atMs, changed: shape() !== before };
}

/**
 * Drags the clip of the second label well inside the view by 128 px (two bars at the first zoom), pressed 60 px after its start
 * (make_song.py's clips start at the song's head, and the drags begin with the view there, so the labels are at the clips'
 * starts), and waits for the answer that moves it.
 */
async function drag(sign) {
  const v = lanes().getBoundingClientRect();
  const label = labels().filter((e) => {
    const r = e.getBoundingClientRect();
    return r.top > v.top + 10 && r.bottom < v.bottom - 40;
  })[1];
  if (!label) throw new Error("no clip to drag");
  const x = label.getBoundingClientRect().left + 60;
  const y = label.getBoundingClientRect().bottom + 6;
  const pressed = document.elementFromPoint(x, y);
  const send = (type, px, buttons) =>
    (type === "pointerdown" ? pressed : document.elementFromPoint(px, y) ?? pressed).dispatchEvent(
      new PointerEvent(type, { clientX: px, clientY: y, button: 0, buttons, pointerId: 1, pointerType: "mouse", isPrimary: true, bubbles: true, cancelable: true, composed: true }),
    );
  const before = places();
  const atMs = performance.now();
  send("pointerdown", x, 1);
  await settle();
  const inputMs = performance.now() - atMs;
  for (let m = 1; m <= 4; m++) {
    await frame();
    send("pointermove", x + (128 * sign * m) / 4, 1);
  }
  await frame();
  const upAt = performance.now();
  send("pointerup", x + 128 * sign, 0);
  let replyMs = null;
  while (performance.now() - upAt < 3000) {
    if (!dragged() && places() !== before) {
      replyMs = performance.now() - upAt;
      break;
    }
    await frame();
  }
  await frame();
  await sleep(50);
  return { atMs, inputMs, changed: replyMs !== null, replyMs };
}

const record = { script: PARTS.map(([k, n]) => `${k}:${n}`).join(","), done: false, error: null, parts: [] };
for (const [kind, count] of PARTS) {
  const rec = { kind, count, startMs: performance.now(), endMs: 0, steps: [], frameGapsMs: [], marks: [] };
  record.parts.push(rec);
  let last = null;
  let on = true;
  const tick = (ms) => {
    if (last !== null) rec.frameGapsMs.push(Math.round((ms - last) * 100) / 100);
    last = ms;
    if (on) requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
  if (kind === "arDrag") {
    // Back to the song's head.
    direction = -1;
    for (let i = 0; i < 400 && (await wheel("arScroll")).changed; i++) await frame();
  }
  for (let i = 0; i < count; i++) {
    let s;
    if (kind === "arDrag") {
      s = await drag(i % 2 === 0 ? 1 : -1);
    } else {
      await frame();
      await sleep(0);
      s = await wheel(kind);
      if (!s.changed) {
        // At an end: turn around and count the step that moves.
        direction = -direction;
        s = await wheel(kind);
      }
    }
    rec.steps.push(s);
    if ((i + 1) % 100 === 0 || i + 1 === count) rec.marks.push({ done: i + 1, atMs: performance.now(), wallMs: Date.now() });
  }
  on = false;
  rec.endMs = performance.now();
  await sleep(1000);
}
record.done = true;
await report("ui-script", record);
return { parts: record.parts.map((p) => ({ kind: p.kind, steps: p.steps.length, moved: p.steps.filter((s) => s.changed).length })) };
