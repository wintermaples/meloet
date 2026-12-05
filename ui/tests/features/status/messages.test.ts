// The status texts without the status line: a message and what they read of it (features/status/messages.ts).
import { describe, expect, it } from "vitest";
import type { AppState } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import { statusTexts, type StatusTextInputs } from "../../../src/features/status/messages";
import { t } from "../../../src/text";

const app = (): AppState => fakeScene("empty")!.state;
const words = (shown: { parts: { text: string }[] } | null) => shown?.parts.map((p) => p.text).join("") ?? null;
const piano = { number: 1, name: "ピアノ" };

describe("statusTexts", () => {
  const inputs = (more: Partial<StatusTextInputs> = {}): StatusTextInputs => ({ app: app(), rollDrums: false, overdubName: null, platform: "other", ...more });

  it("says nothing without a message, and a core message's text", () => {
    const { shown } = statusTexts(inputs());
    expect(shown(null)).toBeNull();
    expect(words(shown({ id: "nothingToUndo" }))).toBe(t("msg.nothingToUndo"));
  });

  it("says a file only in the cloud is downloaded as it is used", () => {
    const { shown } = statusTexts(inputs());
    expect(words(shown({ id: "materialOnlineOnly" }))).toBe("このファイルはまだ PC にありません。使うと、ダウンロードします。");
  });

  it("names the undo key of the platform it is given", () => {
    const other = words(statusTexts(inputs()).shown({ id: "trackDeleted", track: piano }));
    const mac = words(statusTexts(inputs({ platform: "mac" })).shown({ id: "trackDeleted", track: piano }));
    expect(other).toContain(t("key.ctrl"));
    expect(mac).toContain(t("key.cmd"));
  });

  it("reads the overdubbed clip's name each time a text is made", () => {
    let overdubName: string | null = null;
    const { shown } = statusTexts({
      ...inputs(),
      get overdubName() {
        return overdubName;
      },
    });
    const recording = { id: "recording", track: piano, take: 2 } as const;
    expect(words(shown(recording))).toBe(t("msg.recording", { track: t("track.label", piano), take: 2 }));
    overdubName = "イントロ";
    expect(words(shown(recording))).toContain(t("msg.overdubRecording", { track: t("track.label", piano), clip: "イントロ" }));
  });
});
