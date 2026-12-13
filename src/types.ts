export type ThemeMode = "system" | "light" | "dark";
export type InstallKind = "none" | "github" | "file" | "url";

export interface InstallSource {
  kind: InstallKind;
  value: string;
}

export interface AppEntry {
  id: string;
  name: string;
  description: string;
  category: string;
  exePath: string;
  installSource: InstallSource;
  launchArgs: string;
  workingDir: string;
  iconPath: string;
  /** 置顶后始终排在启动器最前面。 */
  pinned: boolean;
}

export interface AppView extends AppEntry {
  installed: boolean;
  iconDataUrl: string | null;
  launchCount: number;
  lastLaunched: number;
}

export interface Settings {
  hotkey: string;
  theme: ThemeMode;
  hideOnBlur: boolean;
  hotkeyNoticeDismissed: boolean;
  autoStart: boolean;
  updateRepo: string;
}

export interface StateView {
  configPath: string;
  downloadsDir: string;
  settings: Settings;
  apps: AppView[];
  activeHotkey: string | null;
  hotkeyWarning: string | null;
  version: string;
}

export interface SettingsResult {
  settings: Settings;
  activeHotkey: string | null;
  hotkeyWarning: string | null;
}

/** 从注册表扫描到的本机已安装应用。 */
export interface InstalledApp {
  name: string;
  exePath: string;
  publisher: string;
  version: string;
  iconDataUrl: string | null;
}

export interface ReleaseInfo {
  kind: string;
  version: string;
  assetName: string;
  size: number;
  downloadUrl: string;
  pageUrl: string;
  isLocal: boolean;
  sha256Url: string | null;
}

export interface UpdateInfo {
  currentVersion: string;
  latestVersion: string;
  hasUpdate: boolean;
  assetName: string;
  size: number;
  pageUrl: string;
  sha256Available: boolean;
}

export interface EnvCheck {
  id: string;
  label: string;
  status: "ok" | "warn" | "error";
  detail: string;
}

export interface InstallProgress {
  appId: string;
  phase: "resolve" | "download" | "install" | "detect" | "error" | "cancelled";
  percent: number;
  received: number;
  total: number;
  detail: string;
  status: "running" | "done" | "error" | "cancelled";
}

export interface InstallResult {
  status: "launched" | "cancelled";
  installerPath: string;
  version: string;
}

export const CATEGORY_LABELS: Record<string, string> = {
  dev: "开发工具",
  util: "实用工具",
  other: "其他",
};

export const CATEGORY_OPTIONS = [
  { value: "dev", label: "开发工具" },
  { value: "util", label: "实用工具" },
  { value: "other", label: "其他" },
];

export function emptyApp(): AppEntry {
  return {
    id: "",
    name: "",
    description: "",
    category: "dev",
    exePath: "",
    installSource: { kind: "github", value: "" },
    launchArgs: "",
    workingDir: "",
    iconPath: "",
    pinned: false,
  };
}

export function formatBytes(bytes: number): string {
  if (!bytes) return "未知大小";
  const units = ["B", "KB", "MB", "GB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return unit === 0 ? `${bytes} B` : `${value.toFixed(1)} ${units[unit]}`;
}
