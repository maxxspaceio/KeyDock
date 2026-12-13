import { describe, expect, it } from "vitest";

import { buildSearchIndex, scoreApp } from "./search";
import type { AppView } from "../types";

function app(id: string, name: string): AppView {
  return {
    id,
    name,
    description: "开发工具",
    category: "dev",
    exePath: `C:/Apps/${id}/app.exe`,
    installSource: { kind: "none", value: "" },
    launchArgs: "",
    workingDir: "",
    iconPath: "",
    pinned: false,
    installed: true,
    iconDataUrl: null,
    launchCount: 0,
    lastLaunched: 0,
  };
}

describe("应用搜索", () => {
  it("优先匹配名称前缀，其次才是子序列", () => {
    const vscode = app("code", "Visual Studio Code");
    const prefixScore = scoreApp(vscode, undefined, "visual");
    const subsequenceScore = scoreApp(vscode, undefined, "vsc");
    expect(prefixScore).not.toBeNull();
    expect(subsequenceScore).not.toBeNull();
    expect(prefixScore!).toBeGreaterThan(subsequenceScore!);
  });

  it("通过缓存索引支持拼音和首字母", async () => {
    const clip = app("clip", "剪贴板");
    const index = await buildSearchIndex([clip]);
    const document = index.get(clip.id);
    expect(scoreApp(clip, document, "jian")).not.toBeNull();
    expect(scoreApp(clip, document, "jtb")).not.toBeNull();
    expect(scoreApp(clip, document, "不存在")).toBeNull();

    const secondIndex = await buildSearchIndex([clip]);
    expect(secondIndex.get(clip.id)).toBe(document);
  });
});
