// The sentence for one reason a keyboard may not be heard (`KeyboardsView.trouble`), the same on the status line and in
// the sound settings.
import type { DriverView, KeyboardTroubleView } from "../bridge";
import { t, type TextKey } from "../text";

export function driverText(driver: DriverView): string {
  return driver.maker === null ? driver.name : t("keyboardTrouble.driver", { name: driver.name, maker: driver.maker });
}

/** The text and the values for its holes. */
export function keyboardTroubleSentence(trouble: KeyboardTroubleView): { key: TextKey; values: Record<string, string> } {
  switch (trouble.kind) {
    case "cannotOpen":
      return { key: trouble.oneProgram ? "keyboardTrouble.heldByApp" : "keyboardTrouble.cannotOpen", values: { keyboard: trouble.keyboard } };
    case "notWorking":
      return trouble.driver === null
        ? { key: "keyboardTrouble.notWorking", values: { device: trouble.device } }
        : { key: "keyboardTrouble.notWorkingDriver", values: { device: trouble.device, driver: driverText(trouble.driver) } };
    case "oldDriver":
      return { key: "keyboardTrouble.oldDriver", values: { driver: driverText(trouble.driver) } };
  }
}

export function keyboardTroubleText(trouble: KeyboardTroubleView): string {
  const { key, values } = keyboardTroubleSentence(trouble);
  return t(key, values);
}
