// page_probe.py: what the timestamp of an animation frame means in this browser. For `seconds` (arg {"seconds": 30}),
// every frame the page asks for keeps its timestamp and performance.now() when its first callback ran
// (window.requestAnimationFrame is wrapped, so no frame is added). KeyToScreen (ui/src/gl/measure.ts) takes a key as drawn
// at the timestamp of the next frame; in Chromium that is the frame's begin time, which can be before the callback runs
// (and before the key came), in WebKitGTK about when it runs. KeyToScreen also keeps the callback's start (callbackMs).
const { seconds = 30 } = arg ?? {};
const ts = [];
const ran = [];
const asked = window.requestAnimationFrame;
const seen = (t) => {
  if (ts.length > 0 && ts[ts.length - 1] === t) return;
  ran.push(Math.round(performance.now() * 100) / 100);
  ts.push(Math.round(t * 100) / 100);
};
window.requestAnimationFrame = (callback) =>
  asked.call(window, (t) => {
    seen(t);
    callback(t);
  });
await new Promise((r) => setTimeout(r, seconds * 1000));
window.requestAnimationFrame = asked;
const lag = ran.map((r, i) => Math.round((r - ts[i]) * 100) / 100).sort((a, b) => a - b);
const q = (p) => lag[Math.min(lag.length - 1, Math.floor(p * lag.length))];
return { frames: ts.length, lagMs: { p50: q(0.5), p95: q(0.95), max: lag[lag.length - 1], min: lag[0] }, ts, ran };
