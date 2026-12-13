import {
  forwardRef,
  Fragment,
  useCallback,
  useEffect,
  useImperativeHandle,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
} from "react";
import { Icon } from "./Icon";
import {
  buildSearchIndex,
  matchApp,
  type MatchKind,
  type SearchDocument,
} from "../lib/search";
import { CATEGORY_LABELS, type AppView } from "../types";

/** all/installed/uninstalled 为状态筛选，其余值视作应用分类。 */
type Filter = "all" | "installed" | "uninstalled" | string;
type SortMode = "usage" | "recent" | "name";

const SORT_STORAGE_KEY = "keydock.sort";
const SORT_OPTIONS: Array<{ value: SortMode; label: string }> = [
  { value: "usage", label: "启动次数" },
  { value: "recent", label: "最近使用" },
  { value: "name", label: "名称" },
];

/** 暴露给外层的 Esc 处理，先清搜索、再重置筛选，都为空时才隐藏窗口。 */
export interface LauncherHandle {
  handleEscape: () => boolean;
}

export interface LauncherViewProps {
  apps: AppView[];
  configPath: string;
  hotkeyWarning: string | null;
  onDismissHotkeyWarning: () => void;
  resetToken: number;
  launchingId: string | null;
  onLaunch: (app: AppView) => void;
  onLaunchElevated: (app: AppView) => void;
  onInstall: (app: AppView) => void;
  onAdd: () => void;
  onCreate: (name: string) => void;
  onEdit: (app: AppView) => void;
  onDelete: (app: AppView) => void;
  onTogglePin: (app: AppView) => void;
  onOpenFolder: (app: AppView) => void;
  onCopyPath: (app: AppView) => void;
  onOpenConfig: () => void;
  onOpenSettings: () => void;
  onImportApps: () => void;
}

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

function readSortMode(): SortMode {
  try {
    const saved = window.localStorage.getItem(SORT_STORAGE_KEY);
    if (saved === "usage" || saved === "recent" || saved === "name") return saved;
  } catch {
    // 隐私模式下 localStorage 可能不可用，退回默认排序。
  }
  return "usage";
}

function compareApps(a: AppView, b: AppView, mode: SortMode): number {
  const byName = a.name.localeCompare(b.name, "zh-CN");
  if (mode === "name") return byName;
  if (mode === "recent") {
    return b.lastLaunched - a.lastLaunched || b.launchCount - a.launchCount || byName;
  }
  return b.launchCount - a.launchCount || b.lastLaunched - a.lastLaunched || byName;
}

/** 把名称中与关键词重合的部分包成高亮，便于确认命中原因。 */
function highlightName(name: string, keyword: string) {
  if (!keyword) return name;
  const index = name.toLowerCase().indexOf(keyword);
  if (index < 0) return name;
  return (
    <>
      {name.slice(0, index)}
      <mark className="match-hit">{name.slice(index, index + keyword.length)}</mark>
      {name.slice(index + keyword.length)}
    </>
  );
}

export const LauncherView = forwardRef<LauncherHandle, LauncherViewProps>(
  function LauncherView(
    {
      apps,
      configPath,
      hotkeyWarning,
      onDismissHotkeyWarning,
      resetToken,
      launchingId,
      onLaunch,
      onLaunchElevated,
      onInstall,
      onAdd,
      onCreate,
      onEdit,
      onDelete,
      onTogglePin,
      onOpenFolder,
      onCopyPath,
      onOpenConfig,
      onOpenSettings,
      onImportApps,
    },
    ref,
  ) {
    const [query, setQuery] = useState("");
    const [filter, setFilter] = useState<Filter>("all");
    const [selected, setSelected] = useState(0);
    const [sort, setSort] = useState<SortMode>(readSortMode);
    const [searchIndex, setSearchIndex] = useState<Map<string, SearchDocument>>(new Map());
    const [menu, setMenu] = useState<{ app: AppView; x: number; y: number } | null>(null);
    const [confirmDelete, setConfirmDelete] = useState<AppView | null>(null);
    const inputRef = useRef<HTMLInputElement>(null);
    const listRef = useRef<HTMLDivElement>(null);
    // 点击菜单外关闭菜单时，同一次点击不应顺带启动被点中的行。
    const suppressClickRef = useRef(false);

    const keyword = query.trim().toLowerCase();

    // 索引随应用列表变化异步重建；重建期间保留旧索引继续工作，
    // 原始文本匹配始终同步可用，拼音匹配在新索引就绪后自动补全。
    useEffect(() => {
      let cancelled = false;
      void buildSearchIndex(apps)
        .then((index) => {
          if (!cancelled) setSearchIndex(index);
        })
        .catch(() => undefined);
      return () => {
        cancelled = true;
      };
    }, [apps]);

    useEffect(() => {
      try {
        window.localStorage.setItem(SORT_STORAGE_KEY, sort);
      } catch {
        // 排序偏好保存失败不影响使用。
      }
    }, [sort]);

    const filtered = useMemo(() => {
      return apps
        .filter((app) => {
          if (filter === "all") return true;
          if (filter === "installed") return app.installed;
          if (filter === "uninstalled") return !app.installed;
          return (app.category || "other") === filter;
        })
        .map((app) => ({ app, match: matchApp(app, searchIndex.get(app.id), keyword) }))
        .filter(({ match }) => !keyword || match !== null)
        .sort(
          (a, b) =>
            Number(b.app.pinned) - Number(a.app.pinned) ||
            (keyword ? (b.match?.score ?? 0) - (a.match?.score ?? 0) : 0) ||
            compareApps(a.app, b.app, sort),
        )
        .map(({ app, match }) => ({ app, kind: (match?.kind ?? "raw") as MatchKind }));
    }, [apps, filter, keyword, searchIndex, sort]);

    useEffect(() => {
      setSelected(0);
    }, [query, filter, sort, searchIndex]);

    useEffect(() => {
      setSelected((index) => Math.min(index, Math.max(filtered.length - 1, 0)));
    }, [filtered.length]);

    useEffect(() => {
      setQuery("");
      setFilter("all");
      setSelected(0);
      setMenu(null);
      inputRef.current?.focus();
    }, [resetToken]);

    useEffect(() => {
      const row = listRef.current?.querySelector('[data-selected="true"]');
      row?.scrollIntoView({ block: "nearest" });
    }, [selected, filtered.length]);

    const handleEscape = useCallback(() => {
      if (menu) {
        setMenu(null);
        return true;
      }
      if (confirmDelete) {
        setConfirmDelete(null);
        return true;
      }
      if (query) {
        setQuery("");
        return true;
      }
      if (filter !== "all") {
        setFilter("all");
        return true;
      }
      return false;
    }, [menu, confirmDelete, query, filter]);

    useImperativeHandle(ref, () => ({ handleEscape }), [handleEscape]);

    // 右键菜单：点击别处、滚动或按 Esc 都关闭。
    useEffect(() => {
      if (!menu) return;
      const close = () => setMenu(null);
      const closeFromPointer = () => {
        suppressClickRef.current = true;
        setMenu(null);
      };
      const onKey = (event: KeyboardEvent) => {
        if (event.key !== "Escape") return;
        event.stopImmediatePropagation();
        setMenu(null);
      };
      window.addEventListener("pointerdown", closeFromPointer);
      window.addEventListener("keydown", onKey, true);
      window.addEventListener("scroll", close, true);
      window.addEventListener("blur", close);
      return () => {
        window.removeEventListener("pointerdown", closeFromPointer);
        window.removeEventListener("keydown", onKey, true);
        window.removeEventListener("scroll", close, true);
        window.removeEventListener("blur", close);
      };
    }, [menu]);

    // 删除确认期间标记 body，让外层的 Esc 逻辑先处理确认框。
    useEffect(() => {
      if (!confirmDelete) {
        delete document.body.dataset.confirm;
        return;
      }
      document.body.dataset.confirm = "1";
      const handler = (event: KeyboardEvent) => {
        if (event.key !== "Escape") return;
        event.stopImmediatePropagation();
        setConfirmDelete(null);
      };
      window.addEventListener("keydown", handler, true);
      return () => {
        window.removeEventListener("keydown", handler, true);
        delete document.body.dataset.confirm;
      };
    }, [confirmDelete]);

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
        const app = filtered[selected]?.app;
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
        const app = filtered[Number(event.key) - 1]?.app;
        if (app) {
          event.preventDefault();
          setSelected(Number(event.key) - 1);
          activate(app);
        }
      }
    };

    // 空搜索时把置顶与最近使用过的应用提到最前，其余归入「全部应用」。
    // 生成的是扁平数组，键盘选中索引仍然连续。
    const rows = useMemo(() => {
      const plain = filtered.map(({ app, kind }) => ({
        app,
        kind,
        group: null as string | null,
      }));
      if (query.trim() || filter !== "all" || sort !== "usage") return plain;

      const pinned = filtered.filter(({ app }) => app.pinned);
      const rest = filtered.filter(({ app }) => !app.pinned);
      const recent = rest
        .slice()
        .sort((a, b) => b.app.lastLaunched - a.app.lastLaunched)
        .filter(({ app }) => app.lastLaunched > 0)
        .slice(0, 5);
      const recentIds = new Set(recent.map(({ app }) => app.id));
      const remaining = rest.filter(({ app }) => !recentIds.has(app.id));

      return [
        ...pinned.map((item, index) => ({ ...item, group: index === 0 ? "置顶" : null })),
        ...recent.map((item, index) => ({ ...item, group: index === 0 ? "最近使用" : null })),
        ...remaining.map((item, index) => ({
          ...item,
          group: index === 0 ? "全部应用" : null,
        })),
      ];
    }, [filtered, filter, query, sort]);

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

    const openMenu = (event: React.MouseEvent, app: AppView, index: number) => {
      event.preventDefault();
      suppressClickRef.current = false;
      setSelected(index);
      const width = 200;
      const height = 264;
      setMenu({
        app,
        x: Math.max(8, Math.min(event.clientX, window.innerWidth - width - 8)),
        y: Math.max(8, Math.min(event.clientY, window.innerHeight - height - 8)),
      });
    };

    const clearAll = () => {
      setQuery("");
      setFilter("all");
      inputRef.current?.focus();
    };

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
                  onClick={() => {
                    setFilter(item.value);
                    inputRef.current?.focus();
                  }}
                >
                  {item.label}
                  {count !== null && <span className="chip-count">{count}</span>}
                </button>
              );
            })}
          </div>
          <div className="list-tools">
            <label className="sort-field">
              <Icon name="chevron" size={12} className="sort-chevron" />
              <select
                value={sort}
                onChange={(event) => setSort(event.target.value as SortMode)}
                aria-label="排序方式"
              >
                {SORT_OPTIONS.map((option) => (
                  <option key={option.value} value={option.value}>
                    {option.label}
                  </option>
                ))}
              </select>
            </label>
            <span className="filter-count">
              {filtered.length} / {apps.length}
            </span>
          </div>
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
              可以扫描本机已安装的应用一键导入，也可以手动填写 exe 路径与安装来源。
            </p>
            <div className="empty-actions">
              <button className="btn btn-primary" onClick={onImportApps}>
                <Icon name="download" size={16} />
                导入本机应用
              </button>
              <button className="btn btn-ghost" onClick={onAdd}>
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
            <p className="empty-text">
              {keyword
                ? `没有找到「${query.trim()}」，可以直接把它登记成新应用。`
                : "换个关键词，或清除当前筛选条件。"}
            </p>
            <div className="empty-actions">
              {keyword && (
                <button className="btn btn-primary" onClick={() => onCreate(query.trim())}>
                  <Icon name="plus" size={16} />
                  新建「{query.trim()}」
                </button>
              )}
              <button className="btn btn-ghost" onClick={clearAll}>
                清除筛选
              </button>
            </div>
          </div>
        ) : (
          <div className="app-list" role="listbox" aria-label="应用列表" ref={listRef}>
            {rows.map(({ app, kind, group }, index) => {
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
                      if (suppressClickRef.current) {
                        suppressClickRef.current = false;
                        return;
                      }
                      setSelected(index);
                      activate(app);
                    }}
                    onContextMenu={(event) => openMenu(event, app, index)}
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
                        <span className="app-name">{highlightName(app.name, keyword)}</span>
                        {kind === "pinyin" && keyword && (
                          <span className="match-hint" title="由拼音或首字母命中">
                            拼音
                          </span>
                        )}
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
                      {app.pinned && (
                        <span className="pin-mark" title="已置顶">
                          <Icon name="pin" size={13} />
                        </span>
                      )}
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
            <span>右键 更多</span>
            <span>Ctrl+K 搜索</span>
            <span>Esc 隐藏</span>
          </div>
        </footer>

        {menu && (
          <div
            className="context-menu"
            style={{ left: menu.x, top: menu.y }}
            role="menu"
            onPointerDown={(event) => event.stopPropagation()}
          >
            <button
              role="menuitem"
              onClick={() => {
                const app = menu.app;
                setMenu(null);
                activate(app);
              }}
            >
              <Icon name={menu.app.installed ? "play" : "download"} size={15} />
              {menu.app.installed ? "启动" : "安装"}
            </button>
            {menu.app.installed && (
              <>
                <button
                  role="menuitem"
                  onClick={() => {
                    const app = menu.app;
                    setMenu(null);
                    onLaunchElevated(app);
                  }}
                >
                  <Icon name="shield" size={15} />
                  以管理员身份运行
                </button>
                <button
                  role="menuitem"
                  onClick={() => {
                    const app = menu.app;
                    setMenu(null);
                    onOpenFolder(app);
                  }}
                >
                  <Icon name="folder" size={15} />
                  打开所在文件夹
                </button>
              </>
            )}
            <button
              role="menuitem"
              disabled={!menu.app.exePath.trim()}
              onClick={() => {
                const app = menu.app;
                setMenu(null);
                onCopyPath(app);
              }}
            >
              <Icon name="copy" size={15} />
              复制 exe 路径
            </button>
            <div className="context-sep" />
            <button
              role="menuitem"
              onClick={() => {
                const app = menu.app;
                setMenu(null);
                onTogglePin(app);
              }}
            >
              <Icon name="pin" size={15} />
              {menu.app.pinned ? "取消置顶" : "置顶"}
            </button>
            <button
              role="menuitem"
              onClick={() => {
                const app = menu.app;
                setMenu(null);
                onEdit(app);
              }}
            >
              <Icon name="pencil" size={15} />
              编辑
            </button>
            <button
              role="menuitem"
              className="danger"
              onClick={() => {
                setConfirmDelete(menu.app);
                setMenu(null);
              }}
            >
              <Icon name="trash" size={15} />
              删除
            </button>
          </div>
        )}

        {confirmDelete && (
          <div className="modal-backdrop" onMouseDown={() => setConfirmDelete(null)}>
            <div className="modal confirm-modal" onMouseDown={(event) => event.stopPropagation()}>
              <div className="confirm-icon">
                <Icon name="trash" size={20} />
              </div>
              <h2>移除「{confirmDelete.name}」？</h2>
              <p>只会从 KeyDock 配置里删除，不会卸载本机已安装的应用。</p>
              <div className="modal-footer">
                <button className="btn btn-ghost" onClick={() => setConfirmDelete(null)}>
                  取消
                </button>
                <button
                  className="btn btn-danger"
                  onClick={() => {
                    onDelete(confirmDelete);
                    setConfirmDelete(null);
                  }}
                >
                  删除应用
                </button>
              </div>
            </div>
          </div>
        )}
      </>
    );
  },
);
