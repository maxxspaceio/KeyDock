import { useEffect, useState } from "react";

import { call, errorMessage } from "../lib/api";
import { Icon } from "./Icon";
import type { AppEntry, InstallKind } from "../types";
import { CATEGORY_OPTIONS } from "../types";
import type { ToastMessage } from "./Toast";

const INSTALL_OPTIONS: Array<{ value: InstallKind; label: string; hint: string }> = [
  {
    value: "github",
    label: "GitHub Release",
    hint: "填仓库地址或 Release 链接，KeyDock 自动挑选 x64 安装包并下载运行",
  },
  {
    value: "file",
    label: "本地安装包",
    hint: "选择一个本地 .exe / .msi 安装包",
  },
  {
    value: "url",
    label: "直接下载地址",
    hint: "直接指向安装包的下载链接，需带 .exe / .msi 后缀",
  },
  { value: "none", label: "暂不配置", hint: "先只登记启动路径，稍后再补安装来源" },
];

export function AppForm({
  initial,
  onCancel,
  onSave,
  notify,
}: {
  initial: AppEntry;
  onCancel: () => void;
  onSave: (app: AppEntry) => Promise<void>;
  notify: (message: string, type?: ToastMessage["type"]) => void;
}) {
  const [draft, setDraft] = useState<AppEntry>(initial);
  const [preview, setPreview] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const isEdit = Boolean(initial.id);

  const patch = (changes: Partial<AppEntry>) => {
    setDraft((current) => ({ ...current, ...changes }));
  };

  const patchSource = (changes: Partial<AppEntry["installSource"]>) => {
    setDraft((current) => ({
      ...current,
      installSource: { ...current.installSource, ...changes },
    }));
  };

  useEffect(() => {
    const path = draft.iconPath.trim();
    if (!path) {
      setPreview(null);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      call<string | null>("preview_icon", { path })
        .then((url) => {
          if (!cancelled) setPreview(url);
        })
        .catch(() => {
          if (!cancelled) setPreview(null);
        });
    }, 220);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [draft.iconPath]);

  const pick = async (kind: "exe" | "installer" | "icon" | "directory") => {
    try {
      const path = await call<string | null>("pick_file", { kind });
      if (!path) return;
      if (kind === "exe") patch({ exePath: path });
      else if (kind === "installer") patchSource({ kind: "file", value: path });
      else if (kind === "icon") patch({ iconPath: path });
      else patch({ workingDir: path });
    } catch (err) {
      notify(errorMessage(err), "error");
    }
  };

  const submit = async () => {
    setError(null);
    if (!draft.name.trim()) {
      setError("请填写应用名称");
      return;
    }
    setSaving(true);
    try {
      await onSave(draft);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setSaving(false);
    }
  };

  const sourceHint =
    INSTALL_OPTIONS.find((option) => option.value === draft.installSource.kind)?.hint ?? "";

  return (
    <div className="modal-backdrop" onMouseDown={onCancel}>
      <div
        className="modal form-modal"
        onMouseDown={(event) => event.stopPropagation()}
        role="dialog"
        aria-modal="true"
        aria-label={isEdit ? "编辑应用" : "新增应用"}
      >
        <header className="modal-header">
          <div>
            <h2>{isEdit ? "编辑应用" : "新增应用"}</h2>
            <p>配置 KeyDock 需要启动与安装的信息</p>
          </div>
          <button className="icon-btn subtle" onClick={onCancel} aria-label="关闭">
            <Icon name="close" size={16} />
          </button>
        </header>

        <div className="form-body">
          <div className="form-row two-col">
            <label className="field">
              <span className="field-label">
                应用名称 <em>*</em>
              </span>
              <input
                value={draft.name}
                onChange={(event) => patch({ name: event.target.value })}
                placeholder="例如 HueCopy"
                autoFocus
              />
            </label>
            <label className="field">
              <span className="field-label">分类</span>
              <select
                value={draft.category}
                onChange={(event) => patch({ category: event.target.value })}
              >
                {CATEGORY_OPTIONS.map((option) => (
                  <option key={option.value} value={option.value}>
                    {option.label}
                  </option>
                ))}
              </select>
            </label>
          </div>

          <label className="field">
            <span className="field-label">描述</span>
            <input
              value={draft.description}
              onChange={(event) => patch({ description: event.target.value })}
              placeholder="一句话说明这个应用做什么"
            />
          </label>

          <label className="field">
            <span className="field-label">可执行文件路径</span>
            <div className="field-inline">
              <input
                className="mono"
                value={draft.exePath}
                onChange={(event) => patch({ exePath: event.target.value })}
                placeholder="C:\Apps\HueCopy\HueCopy.exe"
                spellCheck={false}
              />
              <button className="btn btn-ghost" onClick={() => pick("exe")}>
                <Icon name="folder" size={15} />
                选择
              </button>
            </div>
            <span className="field-hint">
              {draft.installSource.kind !== "none"
                ? "配置了安装来源时可留空，安装完成后自动检测并回填"
                : "用于检测是否已安装，并作为启动入口"}
            </span>
          </label>

          <div className="form-divider">
            <span>安装来源</span>
          </div>

          <div className="install-source">
            <label className="field">
              <span className="field-label">方式</span>
              <select
                value={draft.installSource.kind}
                onChange={(event) =>
                  patchSource({ kind: event.target.value as InstallKind })
                }
              >
                {INSTALL_OPTIONS.map((option) => (
                  <option key={option.value} value={option.value}>
                    {option.label}
                  </option>
                ))}
              </select>
            </label>

            {draft.installSource.kind !== "none" && (
              <label className="field source-value">
                <span className="field-label">
                  {draft.installSource.kind === "github"
                    ? "GitHub 仓库 / Release 地址"
                    : draft.installSource.kind === "file"
                      ? "本地安装包"
                      : "下载地址"}
                </span>
                <div className="field-inline">
                  <input
                    className="mono"
                    value={draft.installSource.value}
                    onChange={(event) => patchSource({ value: event.target.value })}
                    placeholder={
                      draft.installSource.kind === "github"
                        ? "https://github.com/owner/repo/releases"
                        : draft.installSource.kind === "file"
                          ? "C:\Downloads\Setup.exe"
                          : "https://example.com/Setup.exe"
                    }
                    spellCheck={false}
                  />
                  {draft.installSource.kind === "file" && (
                    <button className="btn btn-ghost" onClick={() => pick("installer")}>
                      <Icon name="folder" size={15} />
                      选择
                    </button>
                  )}
                </div>
                <span className="field-hint">{sourceHint}</span>
              </label>
            )}
          </div>

          <div className="form-row two-col">
            <label className="field">
              <span className="field-label">启动参数</span>
              <input
                className="mono"
                value={draft.launchArgs}
                onChange={(event) => patch({ launchArgs: event.target.value })}
                placeholder="--dev --port 8080"
                spellCheck={false}
              />
              <span className="field-hint">可选，支持用双引号包裹带空格的参数</span>
            </label>
            <label className="field">
              <span className="field-label">工作目录</span>
              <div className="field-inline">
                <input
                  className="mono"
                  value={draft.workingDir}
                  onChange={(event) => patch({ workingDir: event.target.value })}
                  placeholder="留空则使用 exe 所在目录"
                  spellCheck={false}
                />
                <button className="btn btn-ghost" onClick={() => pick("directory")}>
                  <Icon name="folder" size={15} />
                </button>
              </div>
            </label>
          </div>

          <label className="field">
            <span className="field-label">自定义图标</span>
            <div className="field-inline">
              <div className="icon-preview">
                {preview ? <img src={preview} alt="" /> : <Icon name="install" size={16} />}
              </div>
              <input
                className="mono"
                value={draft.iconPath}
                onChange={(event) => patch({ iconPath: event.target.value })}
                placeholder="留空则自动提取 exe 图标"
                spellCheck={false}
              />
              <button className="btn btn-ghost" onClick={() => pick("icon")}>
                <Icon name="folder" size={15} />
                选择
              </button>
            </div>
            <span className="field-hint">支持 PNG / ICO / JPG / SVG</span>
          </label>

          {error && (
            <div className="form-error">
              <Icon name="alert" size={15} />
              {error}
            </div>
          )}
        </div>

        <footer className="modal-footer">
          <button className="btn btn-ghost" onClick={onCancel} disabled={saving}>
            取消
          </button>
          <button className="btn btn-primary" onClick={submit} disabled={saving}>
            {saving ? "保存中…" : "保存配置"}
          </button>
        </footer>
      </div>
    </div>
  );
}
