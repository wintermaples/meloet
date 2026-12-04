// page_probe.py: the page's JavaScript heap (performance.memory) and its DOM size every `everyMs` for `seconds`, beside a
// long --ui-script. `arg`: {"seconds": 700, "everyMs": 10000}. Chromium gives exact numbers when the browser runs with
// --enable-precise-memory-info (WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS on Windows). What was seen so far is also written as
// heap-so-far.json at each sample, so a run that is cut short keeps it.
const { seconds = 700, everyMs = 10000 } = arg ?? {};
const t0 = performance.now();
const samples = [];
while (performance.now() - t0 < seconds * 1000) {
  const m = performance.memory;
  samples.push({
    s: Math.round((performance.now() - t0) / 100) / 10,
    usedMb: m ? Math.round(m.usedJSHeapSize / 1e5) / 10 : null,
    totalMb: m ? Math.round(m.totalJSHeapSize / 1e5) / 10 : null,
    nodes: document.getElementsByTagName("*").length,
    canvases: document.getElementsByTagName("canvas").length,
  });
  await report("heap-so-far", samples);
  await new Promise((r) => setTimeout(r, everyMs));
}
return { seconds, everyMs, samples };
