import {
  Fragment,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
} from "react";
import { Icon } from "./Icon";
import { buildSearchIndex, scoreApp, type SearchDocument } from "../lib/search";
import { CATEGORY_LABELS, type AppView } from "../types";

/** all/installed/uninstalled 为状态筛选，其余值视作应用分类。 */
type Filter = "all" | "installed" | "uninstalled" | string;

/** 把毫秒时间戳格式化成简短的中文相对时间，0 表示从未启动。 */
function formatRelative(timestamp: number): string | null {
  if (!timestamp) return null;
  const diff = Date.now() - timestamp;
  const minute = 60_000;
  const hour = 60 * minute;
  const day = 24 * hour;
  if (diff < minute) return "刚刚";
  if (diff < hour) return `${Math.floor(diff / minute)} 分钟前`;
  if (diff < day) return `${Math.floor(diff / hour)} 小时前`;
  if (diff < 30 * day) return `${Math.floor(diff / day)} 天前`;
  return `${Math.floor(diff / (30 * day))} 个月前`;
}

export function LauncherView({
  apps,
  configPath,
  hotkeyWarning,
  onDismissHotkeyWarning,
  resetToken,
  launchingId,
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
  launchingId: string | null;
  onLaunch: (app: AppView) => void;
  onInstall: (app: AppView) => void;
  onAdd: () => void;
  onOpenConfig: () => void;
  onOpenSettings: () => void;
}) {
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<Filter>("all");
  const [selected, setSelected] = useState(0);
  const [searchIndex, setSearchIndex] = useState<Map<string, SearchDocument>>(new Map());
  const [indexReady, setIndexReady] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  // 索引在应用列表变化时预热，不跟随每次输入重建；
  // 否则首次输入时拼音索引尚未就绪，会出现「没有匹配的应用」的闪烁。
  useEffect(() => {
    let cancelled = false;
    setIndexReady(false);
    void buildSearchIndex(apps)
      .then((index) => {
        if (cancelled) return;
        setSearchIndex(index);
        setIndexReady(true);
      })
      .catch(() => {
        if (cancelled) return;
        setSearchIndex(new Map());
        setIndexReady(true);
      });
    return () => {
      cancelled = true;
    };
  }, [apps]);

  const filtered = useMemo(() => {
    const keyword = query.trim().toLowerCase();
    return apps
      .filter((app) => {
        if (filter === "all") return true;
        if (filter === "installed") return app.installed;
        if (filter === "uninstalled") return !app.installed;
        return (app.category || "other") === filter;
      })
      .map((app) => ({ app, score: scoreApp(app, searchIndex.get(app.id), keyword) }))
      // 索引就绪前先不过滤，避免拼音关键词被误判为无结果。
      .filter(({ score }) => !keyword || score !== null || !indexReady)
      .sort(
        (a, b) =>
          (keyword ? (b.score ?? 0) - (a.score ?? 0) : 0) ||
          b.app.launchCount - a.app.launchCount ||
          b.app.lastLaunched - a.app.lastLaunched ||
          a.app.name.localeCompare(b.app.name, "zh-CN"),
      )
      .map(({ app }) => app);
  }, [apps, filter, query, searchIndex, indexReady]);

  useEffect(() => {
    setSelected(0);
  }, [query, filter, searchIndex]);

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

  // Ctrl+K / Cmd+K 随时把焦点交回搜索框，与常见启动器一致。
  useEffect(() => {
    const handler = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== "k") return;
      event.preventDefault();
      inputRef.current?.focus();
      inputRef.current?.select();
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, []);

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
    } else if (event.key === "Home") {
      event.preventDefault();
      setSelected(0);
    } else if (event.key === "End") {
      event.preventDefault();
      setSelected(Math.max(filtered.length - 1, 0));
    } else if (event.key === "PageDown") {
      event.preventDefault();
      setSelected((index) => Math.min(index + 8, Math.max(filtered.length - 1, 0)));
    } else if (event.key === "PageUp") {
      event.preventDefault();
      setSelected((index) => Math.max(index - 8, 0));
    } else if (query === "" && /^[1-9]$/.test(event.key)) {
      const app = filtered[Number(event.key) - 1];
      if (app) {
        event.preventDefault();
        setSelected(Number(event.key) - 1);
        activate(app);
      }
    }
  };

  // 空搜索时把最近使用过的应用提到最前，其余归入「全部应用」。
  // 生成的是扁平数组，键盘选中索引仍然连续。
  const rows = useMemo(() => {
    const plain = filtered.map((app) => ({ app, group: null as string | null }));
    if (query.trim() || filter !== "all") return plain;

    const recent = filtered
      .filter((app) => app.lastLaunched > 0)
      .sort((a, b) => b.lastLaunched - a.lastLaunched)
      .slice(0, 5);
    if (recent.length === 0) return plain;

    const recentIds = new Set(recent.map((app) => app.id));
    const rest = filtered.filter((app) => !recentIds.has(app.id));
    return [
      ...recent.map((app, index) => ({ app, group: index === 0 ? "最近使用" : null })),
      ...rest.map((app, index) => ({ app, group: index === 0 ? "全部应用" : null })),
    ];
  }, [filtered, filter, query]);

  const uninstalledCount = apps.filter((app) => !app.installed).length;

  // 分类筛选依据现有数据生成，避免新增分类后没有筛选入口。
  const filters = useMemo(() => {
    const categories = new Map<string, number>();
    for (const app of apps) {
      const key = app.category || "other";
      categories.set(key, (categories.get(key) ?? 0) + 1);
    }
    return [
      { value: "all" as Filter, label: "全部", count: null as number | null },
      { value: "installed" as Filter, label: "已安装", count: apps.length - uninstalledCount },
      { value: "uninstalled" as Filter, label: "未安装", count: uninstalledCount },
      ...Array.from(categories, ([value, count]) => ({
        value: value as Filter,
        label: CATEGORY_LABELS[value] ?? value,
        count,
      })),
    ];
  }, [apps, uninstalledCount]);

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
          {filters.map((item) => {
            const count = item.count;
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
          {rows.map(({ app, group }, index) => {
            const usage = formatRelative(app.lastLaunched);
            return (
            <Fragment key={app.id}>
            {group && <div className="app-group-label">{group}</div>}
            <div
              role="option"
              aria-selected={index === selected}
              data-selected={index === selected}
              className={`app-row ${index === selected ? "is-selected" : ""}`}
              onMouseEnter={() => setSelected(index)}
              onClick={() => {
                setSelected(index);
                activate(app);
              }}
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
                  {app.launchCount > 0 && (
                    <>
                      <span className="dot-sep">·</span>
                      <span className="app-usage">
                        启动 {app.launchCount} 次{usage && `，${usage}`}
                      </span>
                    </>
                  )}
                </div>
              </div>
              <div className="app-actions">
                {app.installed ? (
                  <button
                    className="btn btn-row"
                    disabled={launchingId === app.id}
                    onClick={(event) => {
                      event.stopPropagation();
                      onLaunch(app);
                    }}
                  >
                    {launchingId === app.id ? (
                      "启动中…"
                    ) : (
                      <>
                        启动
                        <Icon name="play" size={14} filled />
                      </>
                    )}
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
            </Fragment>
            );
          })}
        </div>
      )}

      <footer className="panel-footer">
        <span className="footer-path mono" title={configPath}>
          {configPath}
        </span>
        <div className="footer-hints">
          <span>↑↓ 选择</span>
          <span>Enter 启动 / 安装</span>
          <span>Ctrl+K 搜索</span>
          <span>Esc 隐藏</span>
        </div>
      </footer>
    </>
  );
}
