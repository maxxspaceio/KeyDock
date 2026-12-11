import { useCallback, useEffect, useRef, useState } from "react";

import { call, errorMessage, onEvent } from "./lib/api";
import type { AppEntry, AppView, Settings, SettingsResult, StateView } from "./types";
import { emptyApp } from "./types";
import { LauncherView } from "./components/LauncherView";
import { ConfigView } from "./components/ConfigView";
import { AppForm } from "./components/AppForm";
import { InstallView } from "./components/InstallView";
import { SettingsView } from "./components/SettingsView";
import { Toast, type ToastMessage } from "./components/Toast";

type View =
  | { kind: "launcher" }
  | { kind: "config" }
  | { kind: "settings" }
  | { kind: "install"; appId: string };

/** 所有视图共用同一面板宽度，切换菜单时窗口不横向跳动。 */
const PANEL_WIDTH = 800;

export default function App() {
  const [state, setState] = useState<StateView | null>(null);
  const [view, setView] = useState<View>({ kind: "launcher" });
  const [formApp, setFormApp] = useState<AppEntry | null>(null);
  const [toast, setToast] = useState<ToastMessage | null>(null);
  const [showToken, setShowToken] = useState(0);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [launchingId, setLaunchingId] = useState<string | null>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const launchingRef = useRef(false);

  const notify = useCallback(
    (message: string, type: ToastMessage["type"] = "info") => {
      setToast({ id: Date.now(), message, type });
    },
    [],
  );

  const refresh = useCallback(async () => {
    const next = await call<StateView>("get_state");
    setState(next);
    // 图标在首屏渲染后再补齐，避免应用较多时卡在启动阶段。
    void call<Record<string, string>>("load_icons")
      .then((icons) => {
        setState((prev) =>
          prev
            ? {
                ...prev,
                apps: prev.apps.map((app) =>
                  icons[app.id] ? { ...app, iconDataUrl: icons[app.id] } : app,
                ),
              }
            : prev,
        );
      })
      .catch(() => undefined);
    return next;
  }, []);

  useEffect(() => {
    refresh().catch((error) => setLoadError(errorMessage(error)));
  }, [refresh]);

  useEffect(() => {
    const disposers: Array<() => void> = [];
    let disposed = false;

    void onEvent("launcher-shown", () => {
      setFormApp(null);
      setView({ kind: "launcher" });
      setShowToken((token) => token + 1);
      refresh().catch(() => undefined);
    }).then((unlisten) => {
      if (disposed) unlisten();
      else disposers.push(unlisten);
    });

    void onEvent("config-changed", () => {
      refresh().catch(() => undefined);
    }).then((unlisten) => {
      if (disposed) unlisten();
      else disposers.push(unlisten);
    });

    void onEvent<string>("navigate", (target) => {
      if (target === "config") setView({ kind: "config" });
      else if (target === "settings") setView({ kind: "settings" });
      else setView({ kind: "launcher" });
    }).then((unlisten) => {
      if (disposed) unlisten();
      else disposers.push(unlisten);
    });

    return () => {
      disposed = true;
      disposers.forEach((dispose) => dispose());
    };
  }, [refresh]);

  const theme = state?.settings.theme ?? "system";
  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const resolved =
        theme === "system" ? (media.matches ? "dark" : "light") : theme;
      document.documentElement.dataset.theme = resolved;
      document.documentElement.style.colorScheme = resolved;
    };
    apply();
    media.addEventListener("change", apply);
    return () => media.removeEventListener("change", apply);
  }, [theme]);

  useEffect(() => {
    const element = panelRef.current;
    if (!element) return;
    let frame = 0;
    const apply = () => {
      const height = Math.ceil(element.getBoundingClientRect().height);
      void call("fit_window", {
        width: PANEL_WIDTH + 48,
        height: height + 48,
      }).catch(() => undefined);
    };
    const schedule = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(apply);
    };
    const observer = new ResizeObserver(schedule);
    observer.observe(element);
    schedule();
    return () => {
      observer.disconnect();
      cancelAnimationFrame(frame);
    };
  }, [view.kind, state?.apps.length, formApp !== null, toast !== null]);

  useEffect(() => {
    const handler = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      if (document.body.dataset.recording === "1") return;
      if (document.body.dataset.confirm === "1") return;
      if (formApp) {
        setFormApp(null);
        return;
      }
      if (view.kind !== "launcher") {
        setView({ kind: "launcher" });
        return;
      }
      void call("hide_launcher").catch(() => undefined);
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [formApp, view]);

  const handleLaunch = useCallback(
    async (app: AppView) => {
      // 连按 Enter 或快速双击时只放行一次，避免重复拉起实例。
      if (launchingRef.current) return;
      launchingRef.current = true;
      setLaunchingId(app.id);
      try {
        await call("launch_app", { id: app.id });
      } catch (error) {
        notify(errorMessage(error), "error");
      } finally {
        launchingRef.current = false;
        setLaunchingId(null);
      }
    },
    [notify],
  );

  const handleSaveApp = useCallback(
    async (app: AppEntry) => {
      const next = await call<StateView>("save_app", { app });
      setState(next);
      setFormApp(null);
      notify(app.id ? "应用配置已更新" : "应用已添加", "success");
    },
    [notify],
  );

  const handleDeleteApp = useCallback(
    async (app: AppView) => {
      try {
        const next = await call<StateView>("delete_app", { id: app.id });
        setState(next);
        notify(`已移除「${app.name}」`, "success");
      } catch (error) {
        notify(errorMessage(error), "error");
      }
    },
    [notify],
  );

  const handleSettings = useCallback(
    async (settings: Settings) => {
      const result = await call<SettingsResult>("update_settings", { settings });
      setState((prev) =>
        prev
          ? {
              ...prev,
              settings: result.settings,
              activeHotkey: result.activeHotkey,
              hotkeyWarning: result.hotkeyWarning,
            }
          : prev,
      );
    },
    [],
  );

  const handleImport = useCallback(
    async (mode: "overwrite" | "merge") => {
      const next = await call<StateView | null>("import_config", { mode });
      if (next) {
        setState(next);
        notify(
          mode === "merge"
            ? "应用已合并，原配置已自动备份"
            : "配置已覆盖导入，原配置已自动备份",
          "success",
        );
      }
    },
    [notify],
  );

  const handleReload = useCallback(async () => {
    try {
      const next = await call<StateView>("reload_config");
      setState(next);
      notify("已重新读取配置文件", "success");
    } catch (error) {
      notify(errorMessage(error), "error");
    }
  }, [notify]);

  if (loadError) {
    return (
      <div className="window-root">
        <div className="panel error-panel">
          <div className="error-title">KeyDock 启动失败</div>
          <p className="error-body">{loadError}</p>
          <button className="btn btn-primary" onClick={() => window.location.reload()}>
            重新加载
          </button>
        </div>
      </div>
    );
  }

  if (!state) {
    return (
      <div className="window-root">
        <div className="panel loading-panel">
          <img src="/logo.png" alt="" className="loading-logo" />
          <span>正在加载配置…</span>
        </div>
      </div>
    );
  }

  const installApp =
    view.kind === "install" ? state.apps.find((app) => app.id === view.appId) : undefined;

  return (
    <div className="window-root" data-view={view.kind} data-modal={formApp ? "form" : undefined}>
      <div className="panel" ref={panelRef}>
        {view.kind === "launcher" && (
          <LauncherView
            apps={state.apps}
            configPath={state.configPath}
            hotkeyWarning={state.hotkeyWarning}
            onDismissHotkeyWarning={() =>
              void handleSettings({
                ...state.settings,
                hotkeyNoticeDismissed: true,
              }).catch((error) => notify(errorMessage(error), "error"))
            }
            resetToken={showToken}
            launchingId={launchingId}
            onLaunch={handleLaunch}
            onInstall={(app) => setView({ kind: "install", appId: app.id })}
            onAdd={() => setFormApp({ ...emptyApp() })}
            onOpenConfig={() => setView({ kind: "config" })}
            onOpenSettings={() => setView({ kind: "settings" })}
          />
        )}

        {view.kind === "config" && (
          <ConfigView
            apps={state.apps}
            configPath={state.configPath}
            onBack={() => setView({ kind: "launcher" })}
            onAdd={() => setFormApp({ ...emptyApp() })}
            onEdit={(app) => setFormApp({ ...app })}
            onDelete={handleDeleteApp}
            onReload={handleReload}
            onOpenConfig={() => call("open_config").catch((e) => notify(errorMessage(e), "error"))}
            onOpenFolder={() =>
              call("open_config_folder").catch((e) => notify(errorMessage(e), "error"))
            }
          />
        )}

        {view.kind === "settings" && (
          <SettingsView
            settings={state.settings}
            activeHotkey={state.activeHotkey}
            hotkeyWarning={state.hotkeyWarning}
            configPath={state.configPath}
            version={state.version}
            onBack={() => setView({ kind: "launcher" })}
            onChange={handleSettings}
            onImport={handleImport}
            notify={notify}
          />
        )}

        {view.kind === "install" && installApp && (
          <InstallView
            app={installApp}
            onBack={() => setView({ kind: "launcher" })}
            onStateChange={setState}
            notify={notify}
          />
        )}

        {formApp && (
          <AppForm
            initial={formApp}
            onCancel={() => setFormApp(null)}
            onSave={handleSaveApp}
            notify={notify}
          />
        )}

        {toast && <Toast toast={toast} onDismiss={() => setToast(null)} />}
      </div>
    </div>
  );
}
