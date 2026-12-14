import { useCallback, useEffect, useRef, useState } from "react";

import { call, errorMessage, onEvent } from "../lib/api";
import { Icon } from "./Icon";
import type {
  AppView,
  EnvCheck,
  InstallProgress,
  ReleaseInfo,
  StateView,
} from "../types";
import { formatBytes } from "../types";
import type { ToastMessage } from "./Toast";

const PHASE_LABELS: Record<InstallProgress["phase"], string> = {
  resolve: "解析安装来源",
  download: "下载安装包",
  install: "启动安装程序",
  detect: "自动检测安装位置",
  error: "安装失败",
  cancelled: "已取消",
};

export function InstallView({
  app,
  onBack,
  onStateChange,
  notify,
}: {
  app: AppView;
  onBack: () => void;
  onStateChange: (state: StateView) => void;
  notify: (message: string, type?: ToastMessage["type"]) => void;
}) {
  const [checks, setChecks] = useState<EnvCheck[] | null>(null);
  const [checking, setChecking] = useState(false);
  const [release, setRelease] = useState<ReleaseInfo | null>(null);
  const [resolveError, setResolveError] = useState<string | null>(null);
  const [resolving, setResolving] = useState(false);
  const [progress, setProgress] = useState<InstallProgress | null>(null);
  const [installing, setInstalling] = useState(false);
  const [launched, setLaunched] = useState(false);
  const [installed, setInstalled] = useState(app.installed);
  const [waiting, setWaiting] = useState(false);
  const [silent, setSilent] = useState(false);
  const pollTimer = useRef<number | null>(null);

  const stopPolling = useCallback(() => {
    if (pollTimer.current !== null) {
      window.clearInterval(pollTimer.current);
      pollTimer.current = null;
    }
    setWaiting(false);
  }, []);

  const startPolling = useCallback(() => {
    stopPolling();
    setWaiting(true);
    let attempts = 0;
    pollTimer.current = window.setInterval(async () => {
      attempts += 1;
      try {
        const next = await call<StateView>("get_state");
        onStateChange(next);
        const fresh = next.apps.find((item) => item.id === app.id);
        if (fresh?.installed) {
          setInstalled(true);
          setWaiting(false);
          stopPolling();
          notify(`「${app.name}」已安装完成`, "success");
        }
      } catch {
        // 轮询失败忽略，等待下一次
      }
      if (attempts >= 40) stopPolling();
    }, 2500);
  }, [app.id, app.name, notify, onStateChange, stopPolling]);

  const loadChecks = useCallback(async () => {
    setChecking(true);
    try {
      setChecks(await call<EnvCheck[]>("check_environment"));
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setChecking(false);
    }
  }, [notify]);

  const loadRelease = useCallback(async () => {
    setResolving(true);
    setResolveError(null);
    try {
      setRelease(await call<ReleaseInfo>("resolve_install", { appId: app.id }));
    } catch (error) {
      setRelease(null);
      setResolveError(errorMessage(error));
    } finally {
      setResolving(false);
    }
  }, [app.id]);

  useEffect(() => {
    void loadChecks();
    void loadRelease();
  }, [loadChecks, loadRelease]);

  const refreshAll = useCallback(async () => {
    await Promise.all([loadChecks(), loadRelease()]);
    try {
      const next = await call<StateView>("get_state");
      onStateChange(next);
      const fresh = next.apps.find((item) => item.id === app.id);
      if (fresh) setInstalled(fresh.installed);
    } catch {
      // 忽略刷新失败
    }
  }, [app.id, loadChecks, loadRelease, onStateChange]);

  useEffect(() => {
    let dispose: (() => void) | null = null;
    let cancelled = false;
    void onEvent<InstallProgress>("install-progress", (payload) => {
      if (payload.appId !== app.id) return;
      setProgress(payload);
      if (payload.phase === "error") {
        setInstalling(false);
        notify(payload.detail, "error");
      }
      if (payload.phase === "cancelled") {
        setInstalling(false);
        notify("已取消安装", "info");
      }
      if (payload.phase === "install" && payload.status === "done") {
        setInstalling(false);
        setLaunched(true);
        startPolling();
      }
      if (payload.phase === "detect" && payload.status === "done") {
        notify("已自动配置可执行文件路径", "success");
      }
    }).then((unlisten) => {
      if (cancelled) unlisten();
      else dispose = unlisten;
    });
    return () => {
      cancelled = true;
      dispose?.();
    };
  }, [app.id, notify, startPolling]);

  useEffect(() => stopPolling, [stopPolling]);

  const startInstall = async () => {
    setInstalling(true);
    setLaunched(false);
    setProgress(null);
    setResolveError(null);
    try {
      const result = await call<{ status: string; silent?: boolean }>("start_install", {
        appId: app.id,
        silent,
      });
      if (result.status === "cancelled") {
        setInstalling(false);
      } else if (result.silent) {
        notify("静默安装已启动", "success");
      }
    } catch (error) {
      setInstalling(false);
      setResolveError(errorMessage(error));
    }
  };

  const cancel = async () => {
    try {
      await call("cancel_install", { appId: app.id });
    } catch {
      // 忽略取消异常
    }
  };

  const percent = Math.round(progress?.percent ?? 0);
  const indeterminate =
    installing && (!progress || progress.phase === "resolve" || progress.phase === "install");

  return (
    <>
      <header className="panel-header detail-header">
        <button className="icon-btn" onClick={onBack} title="返回启动器" aria-label="返回启动器">
          <Icon name="back" size={18} />
        </button>
        <div className="install-brand">
          <div className={`app-icon small ${installed ? "" : "is-muted"}`}>
            {app.iconDataUrl ? (
              <img src={app.iconDataUrl} alt="" />
            ) : (
              <span>{app.name.slice(0, 1).toUpperCase()}</span>
            )}
          </div>
          <div className="header-title">
            <h1>{app.name}</h1>
            <span>{installed ? "已安装" : "安装应用"}</span>
          </div>
        </div>
        <button
          className="btn btn-ghost"
          onClick={() => void refreshAll()}
          disabled={checking || resolving}
        >
          <Icon name="refresh" size={15} />
          {checking || resolving ? "检测中…" : "重新检测"}
        </button>
      </header>

      <div className="install-body">
        <section className="install-section">
          <div className="section-head">
            <h2>环境检测</h2>
          </div>
          <div className="env-list">
            {(checks ?? []).map((check) => (
              <div className="env-row" key={check.id}>
                <span className={`env-status is-${check.status}`}>
                  <Icon
                    name={check.status === "ok" ? "check" : check.status === "warn" ? "info" : "alert"}
                    size={13}
                  />
                </span>
                <span className="env-label">{check.label}</span>
                <span className="env-detail mono" title={check.detail}>
                  {check.detail}
                </span>
                <span className={`badge env-badge is-${check.status}`}>
                  {check.status === "ok" ? "通过" : check.status === "warn" ? "注意" : "失败"}
                </span>
              </div>
            ))}
            {!checks && <div className="env-row skeleton-row">正在检测运行环境…</div>}
          </div>
        </section>

        <section className="install-section">
          <div className="section-head">
            <h2>安装包</h2>
            <span className="section-note mono">
              {release?.kind === "github" ? "GitHub Release" : release?.kind ?? ""}
            </span>
          </div>

          {resolving && !release ? (
            <div className="release-card skeleton">正在读取最新 Release…</div>
          ) : resolveError ? (
            <div className="release-card error">
              <div className="release-error">
                <Icon name="alert" size={16} />
                <span>{resolveError}</span>
              </div>
              <div className="release-actions">
                <button className="btn btn-ghost" onClick={() => void loadRelease()}>
                  重试
                </button>
                {app.installSource.value && (
                  <span className="release-url mono" title={app.installSource.value}>
                    {app.installSource.value}
                  </span>
                )}
              </div>
            </div>
          ) : release ? (
            <div className="release-card">
              <div className="release-grid">
                <div>
                  <span className="field-label">版本</span>
                  <span className="release-value mono">{release.version || "本地安装包"}</span>
                </div>
                <div>
                  <span className="field-label">安装包</span>
                  <span className="release-value mono" title={release.assetName}>
                    {release.assetName}
                  </span>
                </div>
                <div>
                  <span className="field-label">大小</span>
                  <span className="release-value mono">{formatBytes(release.size)}</span>
                </div>
              </div>
            </div>
          ) : null}
        </section>

        <section className="install-section">
          <div className="section-head">
            <h2>进度</h2>
            {progress && <span className="section-note">{PHASE_LABELS[progress.phase]}</span>}
          </div>
          <div className={`progress-card ${indeterminate ? "is-indeterminate" : ""}`}>
            <div className="progress-head">
              <span className="progress-detail">
                {progress?.detail ??
                  (installed
                    ? "应用已安装，可以直接从启动器启动"
                    : "准备就绪，点击「开始安装」下载并运行安装程序")}
              </span>
              <span className="progress-percent mono">
                {installing && !progress ? "" : `${percent}%`}
              </span>
            </div>
            <div className="progress-track" role="progressbar" aria-valuenow={percent} aria-valuemin={0} aria-valuemax={100}>
              <div className="progress-fill" style={{ width: `${installing ? Math.max(percent, 4) : 0}%` }} />
            </div>
            {(waiting || launched) && !installed && (
              <div className="progress-note">
                <span className="pulse-dot" />
                已启动安装程序，正在等待安装完成…
              </div>
            )}
            {installed && (
              <div className="progress-note is-success">
                <Icon name="check" size={14} />
                检测到可执行文件，安装已完成
              </div>
            )}
          </div>
        </section>
      </div>

      <footer className="panel-footer install-footer">
        <div className="footer-actions">
          <button
            className="link-btn"
            onClick={() => call("open_downloads").catch((e) => notify(errorMessage(e), "error"))}
          >
            <Icon name="folder" size={14} />
            下载目录
          </button>
          {release?.pageUrl && (
            <span className="footer-path mono" title={release.pageUrl}>
              {release.pageUrl}
            </span>
          )}
          <label className="silent-toggle">
            <input
              type="checkbox"
              checked={silent}
              onChange={(event) => setSilent(event.target.checked)}
              disabled={installing}
            />
            <span>静默安装（无界面）</span>
          </label>
        </div>
        <div className="footer-actions">
          {installing && progress?.phase === "download" && (
            <button className="btn btn-ghost" onClick={() => void cancel()}>
              取消下载
            </button>
          )}
          {installed ? (
            <button className="btn btn-primary" onClick={onBack}>
              <Icon name="play" size={14} filled />
              返回启动器
            </button>
          ) : (
            <button
              className="btn btn-primary"
              onClick={() => void startInstall()}
              disabled={installing || !release}
            >
              <Icon name="download" size={15} />
              {installing ? "安装中…" : launched ? "重新运行安装程序" : "开始安装"}
            </button>
          )}
        </div>
      </footer>
    </>
  );
}
