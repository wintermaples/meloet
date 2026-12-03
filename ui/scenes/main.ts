// The page of the fake scenes (scenes.html): the screen of src/main.ts, talking to the fake instead of Rust.
// `?scene=<name>&scale=<100|125>&theme=<id>&lang=<ja|en>` picks what it shows (fake.ts); `?measure=1&uiScript=…` measures.
import { installFakeTransport } from "./install";

installFakeTransport();
// After the transport is in: src/main.ts greets as soon as it runs.
await import("../src/main");
