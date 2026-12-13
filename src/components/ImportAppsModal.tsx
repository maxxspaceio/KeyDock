import { useEffect, useMemo, useRef, useState } from "react";

import { call, errorMessage } from "../lib/api";
import type { AppEntry, AppView, InstalledApp } from "../types";
import { emptyApp } from "../types";
import { Icon } from "./Icon";
import type { ToastMessage } from "./Toast";

function exeKey(path: string): string {
  return path.trim().toLowerCase();
}

/** 把扫描结果转换成待保存的应用条目，描述里保留发布者与版本便于识别。 */
function toEntry(item: InstalledApp): AppEntry {
  const meta = [item.publisher, item.version ? `v${item.version}` : ""]
    .filter(Boolean)
    .join(" · ");
  return {
    ...emptyApp(),
    name: item.name,
    description: meta,
    exePath: item.exePath,
  };
}

export function ImportAppsModal({
  existingApps,
  onClose,
  onImport,
  notify,
}: {
  existingApps: AppView[];
  onClose: () => void;
  onImport: (entries: AppEntry[]) => Promise<void>;
  notify: (message: string, type?: ToastMessage["type"]) => void;
}) {
  const [items, setItems] = useState<InstalledApp[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [keyword, setKeyword] = useState("");
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [saving, setSaving] = useState(false);
  const loadingRef = useRef(false);

  const existingKeys = useMemo(
    () => new Set(existingApps.map((app) => exeKey(app.exePath)).filter(Boolean)),
    [existingApps],
  );

  const load = () => {
    if (loadingRef.current) return;
    loadingRef.current = true;
    setLoading(true);
    setError(null);
    void call<InstalledApp[]>("scan_installed_apps")
      .then((list) => {
        setItems(list);
        setSelected(new Set());
      })
      .catch((err) => setError(errorMessage(err)))
      .finally(() => {
        loadingRef.current = false;
        setLoading(false);
      });
  };

  useEffect(() => {
    load();
    // 只在打开时扫描一次，重试由按钮触发。
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // 弹窗期间拦截 Esc，避免外层把启动器窗口一起隐藏。
  useEffect(() => {
    document.body.dataset.confirm = "1";
    const handler = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopImmediatePropagation();
      onClose();
    };
    window.addEventListener("keydown", handler, true);
    return () => {
      window.removeEventListener("keydown", handler, true);
      delete document.body.dataset.confirm;
    };
  }, [onClose]);

  const lower = keyword.trim().toLowerCase();
  const visible = useMemo(
    () =>
      items.filter((item) => {
        if (!lower) return true;
        return (
          item.name.toLowerCase().includes(lower) ||
          item.publisher.toLowerCase().includes(lower) ||
          item.exePath.toLowerCase().includes(lower)
        );
      }),
    [items, lower],
  );

  const selectable = visible.filter((item) => !existingKeys.has(exeKey(item.exePath)));
  const allSelected = selectable.length > 0 && selectable.every((item) => selected.has(exeKey(item.exePath)));

  const toggle = (key: string) => {
    setSelected((current) => {
      const next = new Set(current);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  };

  const toggleAll = () => {
    setSelected((current) => {
      const next = new Set(current);
      if (allSelected) selectable.forEach((item) => next.delete(exeKey(item.exePath)));
      else selectable.forEach((item) => next.add(exeKey(item.exePath)));
      return next;
    });
  };

  const submit = async () => {
    const entries = items.filter((item) => selected.has(exeKey(item.exePath))).map(toEntry);
    if (entries.length === 0) return;
    setSaving(true);
    try {
      await onImport(entries);
      onClose();
    } catch (err) {
      notify(errorMessage(err), "error");
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="modal-backdrop" onMouseDown={onClose}>
      <div
        className="modal import-modal"
        onMouseDown={(event) => event.stopPropagation()}
        role="dialog"
        aria-modal="true"
        aria-label="导入本机应用"
      >
        <header className="modal-header">
          <div>
            <h2>导入本机应用</h2>
            <p>扫描已安装程序，勾选后一键加入 KeyDock，无需手动填写路径。</p>
          </div>
          <button className="icon-btn subtle" onClick={onClose} aria-label="关闭">
            <Icon name="close" size={16} />
          </button>
        </header>

        <div className="import-toolbar">
          <div className="search-field import-search">
            <Icon name="search" size={16} className="search-icon" />
            <input
              autoFocus
              value={keyword}
              onChange={(event) => setKeyword(event.target.value)}
              placeholder="搜索应用名、发布者或路径…"
              spellCheck={false}
              aria-label="搜索本机应用"
            />
          </div>
          <button className="btn btn-ghost btn-compact" onClick={toggleAll} disabled={selectable.length === 0}>
            {allSelected ? "取消全选" : "全选"}
          </button>
          <span className="filter-count">{selected.size} 已选</span>
        </div>

        {loading ? (
          <div className="import-empty">正在扫描本机应用…</div>
        ) : error ? (
          <div className="import-empty">
            <p>{error}</p>
            <button className="btn btn-ghost" onClick={load}>
              重新扫描
            </button>
          </div>
        ) : visible.length === 0 ? (
          <div className="import-empty">
            {items.length === 0 ? "没有扫描到可导入的应用" : "没有匹配的应用"}
          </div>
        ) : (
          <div className="import-list">
            {visible.map((item) => {
              const key = exeKey(item.exePath);
              const added = existingKeys.has(key);
              return (
                <label key={key} className={`import-row ${added ? "is-added" : ""}`}>
                  <input
                    type="checkbox"
                    checked={added || selected.has(key)}
                    disabled={added}
                    onChange={() => toggle(key)}
                  />
                  <div className="app-icon small">
                    {item.iconDataUrl ? (
                      <img src={item.iconDataUrl} alt="" />
                    ) : (
                      <span>{item.name.slice(0, 1).toUpperCase()}</span>
                    )}
                  </div>
                  <div className="import-main">
                    <div className="import-title">
                      <span>{item.name}</span>
                      {item.version && <span className="import-version">v{item.version}</span>}
                      {added && <span className="badge badge-uninstalled">已添加</span>}
                    </div>
                    <div className="import-meta mono" title={item.exePath}>
                      {item.publisher && `${item.publisher} · `}
                      {item.exePath}
                    </div>
                  </div>
                </label>
              );
            })}
          </div>
        )}

        <footer className="modal-footer">
          <span className="import-summary">{items.length} 个已安装应用</span>
          <button className="btn btn-ghost" onClick={onClose} disabled={saving}>
            取消
          </button>
          <button
            className="btn btn-primary"
            onClick={submit}
            disabled={saving || selected.size === 0}
          >
            {saving ? "导入中…" : `导入 ${selected.size} 个应用`}
          </button>
        </footer>
      </div>
    </div>
  );
}
