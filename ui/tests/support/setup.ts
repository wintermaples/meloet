import { installFakeTransport } from "../../scenes/install";

// The tests run outside meloet: a screen that connects talks to the fake scenes, as on scenes.html. A test that calls
// vi.resetModules() gets a bridge with nothing put in, and puts the fake in again.
installFakeTransport();

// jsdom has no ResizeObserver; components that watch their size get one that never fires.
if (!("ResizeObserver" in globalThis)) {
  globalThis.ResizeObserver = class {
    observe(): void {}
    unobserve(): void {}
    disconnect(): void {}
  };
}
