// page_probe.py: how many WebGL2 contexts the page holds before the oldest is lost, and whether contexts of canvases
// thrown away still count. `arg` (page_probe.py --arg): {"drop": N, "lose": true, "made": M}. First N contexts are made in
// canvases that are let go at once (after loseContext() with "lose"; then gc() when the page has it: the browser argument
// --js-flags=--expose-gc), then M more, one every 50 ms, kept alive. After each one: which contexts are lost, the page's own
// (its canvases in the document; the pool's spare is not in it) and the kept ones. The attributes are those of
// ui/src/gl/renderer.ts.
const { drop = 0, lose = false, made = 40 } = arg ?? {};
const attrs = { alpha: true, antialias: false, depth: false, stencil: false, preserveDrawingBuffer: true };
const t0 = performance.now();
const page = [...document.querySelectorAll("canvas")].filter((c) => c.getContext("webgl2"));
const kept = [];
const who = (c) => (page.includes(c) ? `page${page.indexOf(c)}` : kept.includes(c) ? `kept${kept.indexOf(c)}` : "dropped");
const events = [];
const heard = (e) => events.push({ ms: Math.round(performance.now() - t0), type: e.type, who: who(e.target), kept: kept.length });
window.addEventListener("webglcontextlost", heard, true);
window.addEventListener("webglcontextrestored", heard, true);
const lost = (list) => list.filter((c) => c.getContext("webgl2").isContextLost()).map(who);
const make = () => {
  const c = document.createElement("canvas");
  c.width = 64;
  c.height = 64;
  const a = performance.now();
  const gl = c.getContext("webgl2", attrs);
  const b = performance.now();
  gl.clearColor(0, 0, 0, 0);
  gl.clear(gl.COLOR_BUFFER_BIT);
  gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4));
  return { c, gl, contextMs: Math.round((b - a) * 10) / 10, firstReadMs: Math.round((performance.now() - b) * 10) / 10 };
};
for (let i = 0; i < drop; i++) {
  const { gl } = make();
  if (lose) gl.getExtension("WEBGL_lose_context").loseContext();
  await new Promise((r) => setTimeout(r, 20));
}
const collected = typeof gc === "function";
if (collected) {
  for (let i = 0; i < 3; i++) {
    gc();
    await new Promise((r) => setTimeout(r, 200));
  }
}
await new Promise((r) => setTimeout(r, 500));
const afterDrop = { lostPage: lost(page) };
const steps = [];
for (let i = 0; i < made; i++) {
  const m = make();
  kept.push(m.c);
  steps.push({ i, contextMs: m.contextMs, firstReadMs: m.firstReadMs, lostPage: lost(page), lostKept: lost(kept) });
  await new Promise((r) => setTimeout(r, 50));
}
await new Promise((r) => setTimeout(r, 3000));
window.removeEventListener("webglcontextlost", heard, true);
window.removeEventListener("webglcontextrestored", heard, true);
return { arg: { drop, lose, made }, collected, pageContexts: page.length, afterDrop, steps, events, finalLostPage: lost(page), finalLostKept: lost(kept) };
