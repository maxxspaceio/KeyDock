import type {
  AppEntry,
  AppView,
  EnvCheck,
  InstallProgress,
  InstalledApp,
  ReleaseInfo,
  Settings,
  StateView,
} from "../types";

type Listener = (payload: unknown) => void;

const listeners = new Map<string, Set<Listener>>();

function emitMock(event: string, payload: unknown) {
  listeners.get(event)?.forEach((listener) => listener(payload));
}

export function mockListen(event: string, handler: Listener): () => void {
  const set = listeners.get(event) ?? new Set<Listener>();
  set.add(handler);
  listeners.set(event, set);
  return () => {
    set.delete(handler);
  };
}

function letterIcon(letter: string, background: string): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" rx="14" fill="${background}"/><text x="32" y="42" font-family="Segoe UI, sans-serif" font-size="28" font-weight="600" text-anchor="middle" fill="#ffffff">${letter}</text></svg>`;
  return `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
}

function sample(
  id: string,
  name: string,
  description: string,
  category: string,
  installed: boolean,
  letter: string,
  color: string,
): AppView {
  return {
    id,
    name,
    description,
    category,
    exePath: installed
      ? `C:/Users/Administrator/Apps/${name.replace(/\s+/g, "")}/${name.replace(/\s+/g, "")}.exe`
      : "",
    installSource: {
      kind: "github",
      value: installed ? "" : `https://github.com/MaxxSpace/${name.replace(/\s+/g, "")}/releases`,
    },
    launchArgs: "",
    workingDir: "",
    iconPath: "",
    pinned: false,
    installed,
    iconDataUrl: letterIcon(letter, color),
    launchCount: 0,
    lastLaunched: 0,
  };
}

let apps: AppView[] = [
  sample("1", "HueCopy", "本地参考图追色工作室", "dev", true, "H", "#1D4ED8"),
  sample("2", "SQLite Studio Pro", "轻量数据库浏览器", "dev", true, "S", "#334155"),
  sample("3", "PortWatch 端口监控", "进程端口占用排查", "dev", false, "P", "#475569"),
  sample("4", "IconForge 图标工坊", "SVG 批量导出图标", "util", true, "I", "#1E40AF"),
  sample("5", "MarkdownDeck", "Markdown 幻灯片演示", "util", false, "M", "#0F172A"),
  sample("6", "ClipVault 剪贴板", "历史记录检索", "util", true, "C", "#16A34A"),
];

/** 模拟注册表扫描结果，其中 HueCopy 与 ClipVault 已存在配置里。 */
const installedSamples: InstalledApp[] = [
  {
    name: "Google Chrome",
    exePath: "C:/Program Files/Google/Chrome/Application/chrome.exe",
    publisher: "Google LLC",
    version: "139.0.7204",
    iconDataUrl: letterIcon("C", "#2563EB"),
  },
  {
    name: "Visual Studio Code",
    exePath: "C:/Users/Administrator/AppData/Local/Programs/Microsoft VS Code/Code.exe",
    publisher: "Microsoft Corporation",
    version: "1.104.0",
    iconDataUrl: letterIcon("V", "#0EA5E9"),
  },
  {
    name: "7-Zip",
    exePath: "C:/Program Files/7-Zip/7zFM.exe",
    publisher: "Igor Pavlov",
    version: "25.01",
    iconDataUrl: letterIcon("7", "#111827"),
  },
  {
    name: "PowerToys",
    exePath: "C:/Program Files/PowerToys/PowerToys.exe",
    publisher: "Microsoft Corporation",
    version: "0.95.0",
    iconDataUrl: letterIcon("P", "#7C3AED"),
  },
  {
    name: "Notepad++",
    exePath: "C:/Program Files/Notepad++/notepad++.exe",
    publisher: "Notepad++ Team",
    version: "8.8.1",
    iconDataUrl: letterIcon("N", "#16A34A"),
  },
  {
    name: "Figma",
    exePath: "C:/Users/Administrator/AppData/Local/Figma/Figma.exe",
    publisher: "Figma, Inc.",
    version: "125.6.0",
    iconDataUrl: letterIcon("F", "#F24E1E"),
  },
  {
    name: "HueCopy",
    exePath: "C:/Users/Administrator/Apps/HueCopy/HueCopy.exe",
    publisher: "MaxxSpace",
    version: "1.4.0",
    iconDataUrl: letterIcon("H", "#1D4ED8"),
  },
  {
    name: "ClipVault 剪贴板",
    exePath: "C:/Users/Administrator/Apps/ClipVault剪贴板/ClipVault剪贴板.exe",
    publisher: "MaxxSpace",
    version: "0.9.2",
    iconDataUrl: letterIcon("C", "#16A34A"),
  },
];

let settings: Settings = {
  hotkey: "Super+Space",
  theme: "light",
  hideOnBlur: true,
  hotkeyNoticeDismissed: false,
  autoStart: false,
  updateRepo: "maxxspace/keydock",
};

const configPath = "C:/Users/Administrator/.keydock/apps.config.json";

function stateView(): StateView {
  return {
    configPath,
    downloadsDir: "C:/Users/Administrator/AppData/Local/com.maxxspace.keydock/downloads",
    settings: { ...settings },
    apps: apps.map((app) => ({ ...app })),
    activeHotkey: "Ctrl+Alt+Space",
    hotkeyWarning: settings.hotkeyNoticeDismissed
      ? null
      : "Win+Space 已被系统占用，已临时回退到 Ctrl+Alt+Space，可在设置中更换",
    version: "0.1.0",
  };
}

const cancels = new Set<string>();
const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

function progress(payload: InstallProgress) {
  emitMock("install-progress", payload);
}

export async function mockInvoke<T>(
  command: string,
  args?: Record<string, unknown>,
): Promise<T> {
  switch (command) {
    case "get_state":
    case "reload_config":
      return stateView() as T;

    case "load_icons": {
      const icons: Record<string, string> = {};
      for (const app of apps) {
        if (app.iconDataUrl) icons[app.id] = app.iconDataUrl;
      }
      return icons as T;
    }

    case "save_app": {
      const input = args?.app as AppEntry;
      const existing = apps.find((app) => app.id === input.id);
      const next: AppView = {
        ...input,
        id: input.id || `mock-${Date.now()}`,
        installed: Boolean(input.exePath && input.exePath.length > 0),
        iconDataUrl:
          existing?.iconDataUrl ?? letterIcon(input.name.slice(0, 1) || "?", "#1D4ED8"),
        launchCount: existing?.launchCount ?? 0,
        lastLaunched: existing?.lastLaunched ?? 0,
      };
      const index = apps.findIndex((app) => app.id === next.id);
      if (index >= 0) {
        apps = apps.map((app) => (app.id === next.id ? next : app));
      } else {
        apps = [...apps, next];
      }
      return stateView() as T;
    }

    case "delete_app": {
      const id = args?.id as string;
      apps = apps.filter((app) => app.id !== id);
      return stateView() as T;
    }

    case "toggle_pin": {
      const id = args?.id as string;
      apps = apps.map((app) => (app.id === id ? { ...app, pinned: !app.pinned } : app));
      return stateView() as T;
    }

    case "open_app_folder":
      return undefined as T;

    case "scan_installed_apps": {
      await sleep(240);
      return installedSamples.map((item) => ({ ...item })) as T;
    }

    case "import_apps": {
      const input = (args?.apps as AppEntry[]) ?? [];
      const existing = new Set(
        apps.map((app) => app.exePath.toLowerCase()).filter(Boolean),
      );
      const added: AppView[] = [];
      for (const entry of input) {
        const key = entry.exePath.trim().toLowerCase();
        if (!key || existing.has(key)) continue;
        existing.add(key);
        const sample = installedSamples.find(
          (item) => item.exePath.toLowerCase() === key,
        );
        added.push({
          ...entry,
          id: entry.id || `mock-${Date.now()}-${added.length}`,
          installed: true,
          iconDataUrl:
            sample?.iconDataUrl ?? letterIcon(entry.name.slice(0, 1) || "?", "#1D4ED8"),
          launchCount: 0,
          lastLaunched: 0,
        });
      }
      if (added.length === 0) throw new Error("选中的应用都已在列表中");
      apps = [...apps, ...added];
      return stateView() as T;
    }

    case "update_settings": {
      const next = { ...(args?.settings as Settings) };
      if (next.hotkey !== settings.hotkey) next.hotkeyNoticeDismissed = false;
      settings = next;
      return {
        settings: { ...settings },
        activeHotkey: "Ctrl+Alt+Space",
        hotkeyWarning: stateView().hotkeyWarning,
      } as T;
    }

    case "launch_app":
    case "launch_app_elevated": {
      const id = args?.id as string;
      const app = apps.find((item) => item.id === id);
      if (!app) throw new Error("找不到该应用");
      if (!app.installed) throw new Error("应用尚未安装");
      apps = apps.map((item) =>
        item.id === id
          ? { ...item, launchCount: item.launchCount + 1, lastLaunched: Date.now() }
          : item,
      );
      return undefined as T;
    }

    case "resolve_install": {
      const id = args?.appId as string;
      const app = apps.find((item) => item.id === id);
      return {
        kind: "github",
        version: "v1.4.0",
        assetName: `${(app?.name ?? "KeyApp").replace(/\s+/g, "")}-1.4.0-x64-setup.exe`,
        size: 22_843_392,
        downloadUrl: "https://github.com/MaxxSpace/app/releases/download/v1.4.0/app-setup.exe",
        pageUrl: "https://github.com/MaxxSpace/app/releases/tag/v1.4.0",
        isLocal: false,
        sha256Url: null,
      } satisfies ReleaseInfo as T;
    }

    case "check_update":
      return {
        currentVersion: "0.0.2",
        latestVersion: "0.0.2",
        hasUpdate: false,
        assetName: "KeyDock_0.0.2_x64-setup.exe",
        size: 0,
        pageUrl: "https://github.com/MaxxSpace/KeyDock/releases/latest",
        sha256Available: true,
      } as T;

    case "check_environment": {
      return [
        {
          id: "github",
          label: "GitHub 连通性",
          status: "ok",
          detail: "api.github.com 响应 HTTP 200",
        },
        {
          id: "download",
          label: "下载目录可写",
          status: "ok",
          detail: "C:/Users/Administrator/AppData/Local/com.maxxspace.keydock/downloads",
        },
        {
          id: "hotkey",
          label: "全局快捷键",
          status: "warn",
          detail: "Ctrl+Alt+Space（Win+Space 被系统占用，已回退）",
        },
      ] satisfies EnvCheck[] as T;
    }

    case "start_install": {
      const appId = args?.appId as string;
      cancels.delete(appId);
      progress({
        appId,
        phase: "resolve",
        percent: 0,
        received: 0,
        total: 0,
        detail: "正在解析安装来源…",
        status: "running",
      });
      await sleep(400);
      const total = 22_843_392;
      for (const percent of [12, 28, 47, 66, 84, 100]) {
        if (cancels.has(appId)) {
          progress({
            appId,
            phase: "cancelled",
            percent: 0,
            received: 0,
            total: 0,
            detail: "已取消下载",
            status: "cancelled",
          });
          return { status: "cancelled", installerPath: "", version: "" } as T;
        }
        await sleep(320);
        progress({
          appId,
          phase: "download",
          percent,
          received: Math.round((total * percent) / 100),
          total,
          detail:
            percent === 100
              ? "下载完成（21.8 MB）"
              : `下载中 ${((total * percent) / 100 / 1024 / 1024).toFixed(1)} MB / 21.8 MB`,
          status: percent === 100 ? "done" : "running",
        });
      }
      progress({
        appId,
        phase: "install",
        percent: 100,
        received: total,
        total,
        detail: "安装程序已启动，完成安装后点击「重新检测」",
        status: "done",
      });
      apps = apps.map((app) =>
        app.id === appId
          ? {
              ...app,
              installed: true,
              exePath: app.exePath || `C:/Users/Administrator/Apps/${app.name}/app.exe`,
            }
          : app,
      );
      return {
        status: "launched",
        installerPath: "C:/Users/Administrator/AppData/Local/com.maxxspace.keydock/downloads/app-setup.exe",
        version: "v1.4.0",
      } as T;
    }

    case "cancel_install": {
      cancels.add(args?.appId as string);
      return undefined as T;
    }

    case "preview_icon":
      return null as T;

    case "pick_file":
      return null as T;

    case "export_config":
      return configPath as T;

    case "import_config":
      return stateView() as T;

    case "fit_window":
    case "install_update":
    case "hide_launcher":
    case "quit_app":
    case "open_config":
    case "open_config_folder":
    case "open_downloads":
    case "open_logs":
      return undefined as T;

    default:
      throw new Error(`未知命令：${command}`);
  }
}
