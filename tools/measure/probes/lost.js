// page_probe.py: what the page sees when a process under it ends (page_probe.py --kill gpu-process@MS). For `seconds`
// (arg {"seconds": 20}): every webglcontextlost and webglcontextrestored of the page's canvases, how many animation frames
// ran each second, and at the end which canvases are lost. Writes lost-so-far.json at each second, so a page that goes
// with its renderer keeps what it saw.
const { seconds = 20 } = arg ?? {};
const t0 = performance.now();
const ms = () => Math.round(performance.now() - t0);
const canvases = () => [...document.querySelectorAll("canvas")];
const events = [];
const heard = (e) => events.push({ ms: ms(), type: e.type, canvas: canvases().indexOf(e.target), w: e.target.width, h: e.target.height });
window.addEventListener("webglcontextlost", heard, true);
window.addEventListener("webglcontextrestored", heard, true);
let frames = 0;
let on = true;
const tick = () => {
  frames++;
  if (on) requestAnimationFrame(tick);
};
requestAnimationFrame(tick);
const perSecond = [];
// From the events only: getContext on a canvas that has no context yet would make one.
const state = () => {
  const lost = new Map();
  for (const e of events) lost.set(e.canvas, e.type === "webglcontextlost");
  return [...lost].map(([canvas, isLost]) => ({ canvas, lost: isLost }));
};
while (performance.now() - t0 < seconds * 1000) {
  await new Promise((r) => setTimeout(r, 1000));
  perSecond.push(frames);
  frames = 0;
  await report("lost-so-far", { events, perSecond });
}
on = false;
window.removeEventListener("webglcontextlost", heard, true);
window.removeEventListener("webglcontextrestored", heard, true);
return { seconds, events, perSecond, canvases: state() };
