import { useEffect, useMemo, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { pinyin } from "pinyin-pro";

import { Icon } from "./Icon";
import type { AppView } from "../types";
import { CATEGORY_LABELS } from "../types";

type Filter = "all" | "installed" | "uninstalled" | "dev" | "util";

const FILTERS: Array<{ value: Filter; label: string }> = [
  { value: "all", label: "全部" },
  { value: "installed", label: "已安装" },
  { value: "uninstalled", label: "未安装" },
  { value: "dev", label: "开发工具" },
  { value: "util", label: "实用工具" },
];

function isSubsequence(keyword: string, value: string): boolean {
  let index = 0;
  for (const char of value) {
    if (char === keyword[index]) index += 1;
    if (index === keyword.length) return true;
  }
  return false;
}

function matchesKeyword(app: AppView, keyword: string): boolean {
  const fields = [app.name, app.description, app.exePath, CATEGORY_LABELS[app.category] ?? ""];
  return fields.some((field) => {
    const value = field.toLowerCase();
    if (value.includes(keyword) || isSubsequence(keyword, value)) return true;

    const options = { toneType: "none", separator: "", nonZh: "consecutive" } as const;
    const fullPinyin = pinyin(field, options).toLowerCase();
    const initials = pinyin(field, { ...options, pattern: "first" }).toLowerCase();
    return (
      fullPinyin.includes(keyword) ||
      initials.includes(keyword) ||
      isSubsequence(keyword, fullPinyin) ||
      isSubsequence(keyword, initials)
    );
  });
}

export function LauncherView({
  apps,
  configPath,
  hotkeyWarning,
  onDismissHotkeyWarning,
  resetToken,
  onLaunch,
  onInstall,
  onAdd,
  onOpenConfig,
  onOpenSettings,
}: {
  apps: AppView[];
  configPath: string;
  hotkeyWarning: string | null;
  onDismissHotkeyWarning: () => void;
  resetToken: number;
  onLaunch: (app: AppView) => void;
  onInstall: (app: AppView) => void;
  onAdd: () => void;
  onOpenConfig: () => void;
  onOpenSettings: () => void;
}) {
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<Filter>("all");
  const [selected, setSelected] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const filtered = useMemo(() => {
    const keyword = query.trim().toLowerCase();
    return apps
      .filter((app) => {
        if (filter === "installed" && !app.installed) return false;
        if (filter === "uninstalled" && app.installed) return false;
        if (filter === "dev" && app.category !== "dev") return false;
        if (filter === "util" && app.category !== "util") return false;
        if (!keyword) return true;
        return matchesKeyword(app, keyword);
      })
      .sort(
        (a, b) =>
          b.launchCount - a.launchCount ||
          b.lastLaunched - a.lastLaunched ||
          a.name.localeCompare(b.name, "zh-CN"),
      );
  }, [apps, filter, query]);

  useEffect(() => {
    setSelected(0);
  }, [query, filter]);

  useEffect(() => {
    setSelected((index) => Math.min(index, Math.max(filtered.length - 1, 0)));
  }, [filtered.length]);

  useEffect(() => {
    setQuery("");
    setFilter("all");
    setSelected(0);
    inputRef.current?.focus();
  }, [resetToken]);

  useEffect(() => {
    const row = listRef.current?.querySelector('[data-selected="true"]');
    row?.scrollIntoView({ block: "nearest" });
  }, [selected, filtered.length]);

  const activate = (app: AppView) => {
    if (app.installed) onLaunch(app);
    else onInstall(app);
  };

  const handleKeyDown = (event: ReactKeyboardEvent<HTMLInputElement>) => {
    if (event.nativeEvent.isComposing) return;
    if (event.key === "ArrowDown") {
      event.preventDefault();
      setSelected((index) => Math.min(index + 1, Math.max(filtered.length - 1, 0)));
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setSelected((index) => Math.max(index - 1, 0));
    } else if (event.key === "Enter") {
      event.preventDefault();
      const app = filtered[selected];
      if (app) activate(app);
    } else if (query === "" && /^[1-9]$/.test(event.key)) {
      const app = filtered[Number(event.key) - 1];
      if (app) {
        event.preventDefault();
        setSelected(Number(event.key) - 1);
        activate(app);
      }
    }
  };

  const uninstalledCount = apps.filter((app) => !app.installed).length;

  return (
    <>
      <header className="panel-header">
        <img src="/logo.png" alt="KeyDock" className="brand-logo" />
        <span className="brand-name">KeyDock</span>
        <div className="search-field">
          <Icon name="search" size={18} className="search-icon" />
          <input
            ref={inputRef}
            autoFocus
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={handleKeyDown}
            placeholder="输入名称、拼音或首字母…"
            aria-label="搜索应用"
            spellCheck={false}
          />
          {query && (
            <button
              className="search-clear"
              onClick={() => {
                setQuery("");
                inputRef.current?.focus();
              }}
              aria-label="清空搜索"
            >
              <Icon name="close" size={14} />
            </button>
          )}
        </div>
        <div className="header-actions">
          <button className="icon-btn accent" title="新增应用" onClick={onAdd}>
            <Icon name="plus" size={18} />
          </button>
          <button className="icon-btn" title="应用配置" onClick={onOpenConfig}>
            <Icon name="sliders" size={18} />
          </button>
          <button className="icon-btn" title="设置" onClick={onOpenSettings}>
            <Icon name="keyboard" size={18} />
          </button>
        </div>
      </header>

      <div className="filter-bar">
        <div className="chips" role="tablist" aria-label="筛选应用">
          {FILTERS.map((item) => {
            const count =
              item.value === "uninstalled"
                ? uninstalledCount
                : item.value === "installed"
                  ? apps.length - uninstalledCount
                  : null;
            return (
              <button
                key={item.value}
                role="tab"
                aria-selected={filter === item.value}
                className={`chip ${filter === item.value ? "is-active" : ""}`}
                onClick={() => setFilter(item.value)}
              >
                {item.label}
                {count !== null && <span className="chip-count">{count}</span>}
              </button>
            );
          })}
        </div>
        <span className="filter-count">
          {filtered.length} / {apps.length}
        </span>
      </div>

      {hotkeyWarning && (
        <div className="hotkey-notice" title={hotkeyWarning}>
          <Icon name="alert" size={13} />
          <span>{hotkeyWarning}</span>
          <button
            className="notice-dismiss"
            onClick={onDismissHotkeyWarning}
            title="不再提示"
            aria-label="不再提示快捷键回退警告"
          >
            <Icon name="close" size={13} />
          </button>
        </div>
      )}

      {apps.length === 0 ? (
        <div className="empty-state">
          <div className="empty-icon">
            <Icon name="install" size={26} />
          </div>
          <div className="empty-title">还没有配置应用</div>
          <p className="empty-text">
            把自研应用的 exe 路径和 GitHub Release 地址填进来，KeyDock 会负责启动与安装。
          </p>
          <div className="empty-actions">
            <button className="btn btn-primary" onClick={onAdd}>
              <Icon name="plus" size={16} />
              新增应用
            </button>
            <button className="btn btn-ghost" onClick={onOpenConfig}>
              打开应用配置
            </button>
          </div>
        </div>
      ) : filtered.length === 0 ? (
        <div className="empty-state compact">
          <div className="empty-title">没有匹配的应用</div>
          <p className="empty-text">换个关键词，或清除当前筛选条件。</p>
          <button
            className="btn btn-ghost"
            onClick={() => {
              setQuery("");
              setFilter("all");
              inputRef.current?.focus();
            }}
          >
            清除筛选
          </button>
        </div>
      ) : (
        <div className="app-list" role="listbox" aria-label="应用列表" ref={listRef}>
          {filtered.map((app, index) => (
            <div
              key={app.id}
              role="option"
              aria-selected={index === selected}
              data-selected={index === selected}
              className={`app-row ${index === selected ? "is-selected" : ""}`}
              onMouseEnter={() => setSelected(index)}
              onClick={() => setSelected(index)}
              onDoubleClick={() => activate(app)}
            >
              <div className={`app-icon ${app.installed ? "" : "is-muted"}`}>
                {app.iconDataUrl ? (
                  <img src={app.iconDataUrl} alt="" />
                ) : (
                  <span>{app.name.slice(0, 1).toUpperCase()}</span>
                )}
              </div>
              <div className="app-main">
                <div className="app-title-line">
                  <span className="app-name">{app.name}</span>
                  {app.installed ? (
                    <span className="status-dot" title="已安装" />
                  ) : (
                    <span className="badge badge-uninstalled">未安装</span>
                  )}
                </div>
                <div className="app-meta">
                  <span className="mono">{CATEGORY_LABELS[app.category] ?? "其他"}</span>
                  {app.description && <span className="dot-sep">·</span>}
                  {app.description}
                </div>
              </div>
              <div className="app-actions">
                {app.installed ? (
                  <button
                    className="btn btn-row"
                    onClick={(event) => {
                      event.stopPropagation();
                      onLaunch(app);
                    }}
                  >
                    启动
                    <Icon name="play" size={14} filled />
                  </button>
                ) : (
                  <button
                    className="btn btn-row btn-secondary"
                    onClick={(event) => {
                      event.stopPropagation();
                      onInstall(app);
                    }}
                  >
                    <Icon name="download" size={14} />
                    安装
                  </button>
                )}
                {app.installed && index < 9 && <kbd>{index + 1}</kbd>}
              </div>
            </div>
          ))}
        </div>
      )}

      <footer className="panel-footer">
        <span className="footer-path mono" title={configPath}>
          {configPath}
        </span>
        <div className="footer-hints">
          <span>↑↓ 选择</span>
          <span>Enter 启动 / 安装</span>
          <span>Esc 隐藏</span>
        </div>
      </footer>
    </>
  );
}
