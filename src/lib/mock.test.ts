import { describe, expect, it } from "vitest";

import { mockInvoke } from "./mock";
import type { Settings, StateView } from "../types";

describe("浏览器预览关键交互", () => {
  it("记录启动统计并持久化快捷键提示状态", async () => {
    await mockInvoke("launch_app", { id: "1" });
    const launched = await mockInvoke<StateView>("get_state");
    expect(launched.apps.find((app) => app.id === "1")?.launchCount).toBeGreaterThan(0);
    expect(launched.apps.find((app) => app.id === "1")?.lastLaunched).toBeGreaterThan(0);

    const dismissed: Settings = {
      ...launched.settings,
      hotkeyNoticeDismissed: true,
    };
    await mockInvoke("update_settings", { settings: dismissed });
    const hidden = await mockInvoke<StateView>("get_state");
    expect(hidden.hotkeyWarning).toBeNull();

    await mockInvoke("update_settings", {
      settings: { ...hidden.settings, hotkey: "Ctrl+Shift+K" },
    });
    const changed = await mockInvoke<StateView>("get_state");
    expect(changed.settings.hotkeyNoticeDismissed).toBe(false);
    expect(changed.hotkeyWarning).not.toBeNull();
  });
});
