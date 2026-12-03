// Puts the fake transport into the bridge, for the page of the fake scenes (main.ts) and for the tests (tests/support/setup.ts).
import { installTransport } from "../src/bridge";
import { createFakeTransport, fakeMeasureEnabled, fakeMeasureReport, fakeUiScript } from "./fake";

export function installFakeTransport(): void {
  installTransport(() => createFakeTransport(), { enabled: fakeMeasureEnabled, report: fakeMeasureReport, uiScript: fakeUiScript });
}
