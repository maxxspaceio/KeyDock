import { useCallback, useEffect, useState } from "react";

import { call, errorMessage, onEvent } from "../lib/api";
import { eventToHotkey, hotkeyLabel, hotkeyTokens } from "../lib/keys";
import { Icon } from "./Icon";
import type { InstallProgress, Settings, ThemeMode, UpdateInfo } from "../types";
import type { ToastMessage } from "./Toast";

const THEMES: Array<{ value: ThemeMode; label: string }> = [
  { value: "system", label: "跟随系统" },
  { value: "light", label: "浅色" },
  { value: "dark", label: "深色" },
];

export function SettingsView({
  settings,
  activeHotkey,
  hotkeyWarning,
  configPath,
  version,
  onBack,
  onChange,
  onImport,
  notify,
}: {
  settings: Settings;
  activeHotkey: string | null;
  hotkeyWarning: string | null;
  configPath: string;
  version: string;
  onBack: () => void;
  onChange: (settings: Settings) => Promise<void>;
  onImport: (mode: "overwrite" | "merge") => Promise<void>;
  notify: (message: string, type?: ToastMessage["type"]) => void;
}) {
  const [recording, setRecording] = useState(false);
  const [hint, setHint] = useState<string | null>(null);
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<InstallProgress | null>(null);

  const apply = useCallback(
    async (next: Settings, success?: string) => {
      try {
        await onChange(next);
        if (success) notify(success, "success");
      } catch (error) {
        notify(errorMessage(error), "error");
      }
    },
    [notify, onChange],
  );

  useEffect(() => {
    if (!recording) return;
    document.body.dataset.recording = "1";
    const handler = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopPropagation();
      if (event.key === "Escape") {
        setRecording(false);
        setHint(null);
        return;
      }
      if (!event.ctrlKey && !event.altKey && !event.shiftKey && !event.metaKey) {
        setHint("请至少使用一个修饰键：Ctrl / Alt / Shift / Win");
        return;
      }
      const hotkey = eventToHotkey(event);
      if (!hotkey) {
        setHint("继续按下主键，例如 Space 或 K");
        return;
      }
      setRecording(false);
      setHint(null);
      void apply(
        { ...settings, hotkey },
        `快捷键已更新为 ${hotkeyLabel(hotkey)}`,
      );
    };
    window.addEventListener("keydown", handler, true);
    return () => {
      window.removeEventListener("keydown", handler, true);
      delete document.body.dataset.recording;
    };
  }, [apply, recording, settings]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void onEvent<InstallProgress>("install-progress", (payload) => {
      if (payload.appId !== "keydock-update") return;
      setUpdateProgress(payload);
      if (payload.status === "error" || payload.status === "cancelled") {
        setInstallingUpdate(false);
      }
    }).then((dispose) => {
      if (disposed) dispose();
      else unlisten = dispose;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const checkUpdate = useCallback(async () => {
    setCheckingUpdate(true);
    setUpdateProgress(null);
    try {
      const info = await call<UpdateInfo>("check_update");
      setUpdateInfo(info);
      if (!info.hasUpdate) notify("当前已是最新版本", "success");
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setCheckingUpdate(false);
    }
  }, [notify]);

  const installUpdate = useCallback(async () => {
    if (!updateInfo?.hasUpdate) return;
    let allowUnverified = false;
    if (!updateInfo.sha256Available) {
      allowUnverified = window.confirm(
        "该 Release 未提供 SHA-256 校验文件，无法验证安装包完整性。确定仍要下载并安装吗？",
      );
      if (!allowUnverified) return;
    }

    setInstallingUpdate(true);
    setUpdateProgress({
      appId: "keydock-update",
      phase: "download",
      percent: 0,
      received: 0,
      total: updateInfo.size,
      detail: "正在解析更新下载地址…",
      status: "running",
    });
    try {
      await call("install_update", { allowUnverified });
      setInstallingUpdate(false);
    } catch (error) {
      notify(errorMessage(error), "error");
      setInstallingUpdate(false);
    }
  }, [notify, updateInfo]);

  const tokens = hotkeyTokens(activeHotkey ?? settings.hotkey);

  return (
    <>
      <header className="panel-header detail-header">
        <button className="icon-btn" onClick={onBack} title="返回启动器" aria-label="返回启动器">
          <Icon name="back" size={18} />
        </button>
        <div className="header-title">
          <h1>设置</h1>
          <span>快捷键、外观与运行方式</span>
        </div>
        <span className="version-pill mono">v{version}</span>
      </header>

      <div className="settings-body">
        <section className="settings-section">
          <div className="section-head">
            <h2>全局快捷键</h2>
            <span className="section-note">默认 Win + Space</span>
          </div>
          <div className={`hotkey-card ${recording ? "is-recording" : ""}`}>
            <div className="hotkey-keys">
              {recording ? (
                <span className="hotkey-placeholder">请按下新的快捷键…</span>
              ) : tokens.length ? (
                tokens.map((token, index) => (
                  <kbd key={`${token}-${index}`} className="keycap">
                    {token}
                  </kbd>
                ))
              ) : (
                <span className="hotkey-placeholder">未注册快捷键</span>
              )}
            </div>
            <button
              className="btn btn-ghost"
              onClick={() => {
                setRecording((value) => !value);
                setHint(null);
              }}
            >
              {recording ? "取消录制" : "修改快捷键"}
            </button>
          </div>
          <p className="settings-hint">
            {hint ??
              "Win + Space 可能被 Windows 输入法占用；注册失败时会自动回退到 Ctrl + Alt + Space。"}
          </p>
          {hotkeyWarning && (
            <div className="warning-banner">
              <Icon name="alert" size={15} />
              <span>{hotkeyWarning}</span>
              <button
                className="notice-dismiss"
                onClick={() =>
                  void apply(
                    { ...settings, hotkeyNoticeDismissed: true },
                    "已关闭快捷键回退提示",
                  )
                }
                title="不再提示"
                aria-label="不再提示快捷键回退警告"
              >
                <Icon name="close" size={14} />
              </button>
            </div>
          )}
        </section>

        <section className="settings-section">
          <div className="section-head">
            <h2>外观</h2>
          </div>
          <div className="segmented" role="tablist" aria-label="主题">
            {THEMES.map((theme) => (
              <button
                key={theme.value}
                role="tab"
                aria-selected={settings.theme === theme.value}
                className={`segment ${settings.theme === theme.value ? "is-active" : ""}`}
                onClick={() =>
                  void apply({ ...settings, theme: theme.value }, `外观已切换为${theme.label}`)
                }
              >
                {theme.label}
              </button>
            ))}
          </div>
        </section>

        <section className="settings-section">
          <div className="section-head">
            <h2>行为</h2>
          </div>
          <div className="setting-row">
            <div>
              <div className="setting-title">失焦自动隐藏</div>
              <p className="settings-hint">点击面板以外的区域时自动收起，符合启动器习惯。</p>
            </div>
            <button
              role="switch"
              aria-checked={settings.hideOnBlur}
              className={`switch ${settings.hideOnBlur ? "is-on" : ""}`}
              onClick={() =>
                void apply({
                  ...settings,
                  hideOnBlur: !settings.hideOnBlur,
                })
              }
            >
              <span className="switch-thumb" />
            </button>
          </div>
          <div className="setting-row">
            <div>
              <div className="setting-title">开机自动启动</div>
              <p className="settings-hint">登录 Windows 后自动运行 KeyDock，并驻留系统托盘。</p>
            </div>
            <button
              role="switch"
              aria-checked={settings.autoStart}
              className={`switch ${settings.autoStart ? "is-on" : ""}`}
              onClick={() =>
                void apply(
                  { ...settings, autoStart: !settings.autoStart },
                  settings.autoStart ? "已关闭开机自启动" : "已开启开机自启动",
                )
              }
            >
              <span className="switch-thumb" />
            </button>
          </div>
        </section>

        <section className="settings-section">
          <div className="section-head">
            <h2>软件更新</h2>
            <span className="section-note mono">当前 v{version}</span>
          </div>
          <div className="field">
            <span className="field-label">GitHub 更新仓库</span>
            <input
              key={settings.updateRepo}
              className="mono"
              defaultValue={settings.updateRepo}
              placeholder="owner/repository"
              onBlur={(event) => {
                const updateRepo = event.target.value.trim();
                if (updateRepo !== settings.updateRepo) {
                  void apply({ ...settings, updateRepo }, "更新仓库已保存");
                }
              }}
            />
          </div>
          {updateInfo && (
            <p className="settings-hint">
              最新版本 v{updateInfo.latestVersion.replace(/^v/i, "")} · {updateInfo.assetName} ·{" "}
              {updateInfo.sha256Available ? "提供 SHA-256 校验" : "未提供 SHA-256 校验"}
            </p>
          )}
          <div className="about-actions">
            <button
              className="btn btn-ghost"
              disabled={checkingUpdate || installingUpdate}
              onClick={() => void checkUpdate()}
            >
              <Icon name="refresh" size={15} />
              {checkingUpdate ? "检查中…" : "检查更新"}
            </button>
            {updateInfo?.hasUpdate && !installingUpdate && (
              <button className="btn btn-primary" onClick={() => void installUpdate()}>
                <Icon name="download" size={15} />
                下载并安装
              </button>
            )}
            {installingUpdate && (
              <button
                className="btn btn-ghost"
                onClick={() =>
                  void call("cancel_install", { appId: "keydock-update" }).catch((error) =>
                    notify(errorMessage(error), "error"),
                  )
                }
              >
                <Icon name="close" size={15} />
                取消下载
              </button>
            )}
          </div>
          {updateProgress && (
            <div
              className={`progress-card ${
                installingUpdate && updateProgress.percent === 0 ? "is-indeterminate" : ""
              }`}
            >
              <div className="progress-head">
                <span className="progress-detail">{updateProgress.detail}</span>
                <span className="progress-percent">{Math.round(updateProgress.percent)}%</span>
              </div>
              <div className="progress-track">
                <div
                  className="progress-fill"
                  style={{ width: `${updateProgress.percent}%` }}
                />
              </div>
            </div>
          )}
        </section>

        <section className="settings-section">
          <div className="section-head">
            <h2>关于</h2>
          </div>
          <div className="about-card">
            <div className="about-row">
              <span className="field-label">版本</span>
              <span className="mono">KeyDock v{version}</span>
            </div>
            <div className="about-row">
              <span className="field-label">出品</span>
              <span className="mono">MaxxSpace</span>
            </div>
            <div className="about-row">
              <span className="field-label">配置文件</span>
              <span className="mono about-path" title={configPath}>
                {configPath}
              </span>
            </div>
            <div className="about-actions">
              <button
                className="btn btn-ghost"
                onClick={() =>
                  void call<string | null>("export_config")
                    .then((path) => {
                      if (path) notify(`配置已导出到 ${path}`, "success");
                    })
                    .catch((error) => notify(errorMessage(error), "error"))
                }
              >
                <Icon name="download" size={15} />
                导出配置
              </button>
              <button
                className="btn btn-ghost"
                onClick={() =>
                  void onImport("overwrite").catch((e) => notify(errorMessage(e), "error"))
                }
                title="替换全部应用和设置，并自动备份当前配置"
              >
                <Icon name="install" size={15} />
                覆盖导入
              </button>
              <button
                className="btn btn-ghost"
                onClick={() =>
                  void onImport("merge").catch((e) => notify(errorMessage(e), "error"))
                }
                title="按应用 ID 合并应用，保留当前设置"
              >
                <Icon name="plus" size={15} />
                合并导入
              </button>
              <button
                className="btn btn-ghost"
                onClick={() =>
                  call("open_config_folder").catch((e) => notify(errorMessage(e), "error"))
                }
              >
                <Icon name="folder" size={15} />
                打开配置目录
              </button>
              <button
                className="btn btn-ghost"
                onClick={() => call("open_logs").catch((e) => notify(errorMessage(e), "error"))}
              >
                <Icon name="folder" size={15} />
                打开日志目录
              </button>
              <button
                className="btn btn-ghost danger-text"
                onClick={() => void call("quit_app").catch(() => undefined)}
              >
                <Icon name="power" size={15} />
                退出 KeyDock
              </button>
            </div>
          </div>
        </section>
      </div>

      <footer className="panel-footer">
        <span className="footer-path mono">
          关闭面板不会退出，KeyDock 常驻系统托盘
        </span>
        <div className="footer-hints">
          <span>Esc 返回</span>
        </div>
      </footer>
    </>
  );
}
