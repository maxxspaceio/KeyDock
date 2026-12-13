import { useEffect, useState } from "react";

import { Icon } from "./Icon";
import type { AppView } from "../types";
import { CATEGORY_LABELS } from "../types";

export function ConfigView({
  apps,
  configPath,
  onBack,
  onAdd,
  onEdit,
  onDelete,
  onReload,
  onImport,
  onOpenConfig,
  onOpenFolder,
}: {
  apps: AppView[];
  configPath: string;
  onBack: () => void;
  onAdd: () => void;
  onEdit: (app: AppView) => void;
  onDelete: (app: AppView) => void;
  onReload: () => void;
  onImport: () => void;
  onOpenConfig: () => void;
  onOpenFolder: () => void;
}) {
  const [confirm, setConfirm] = useState<AppView | null>(null);

  useEffect(() => {
    if (!confirm) {
      delete document.body.dataset.confirm;
      return;
    }
    document.body.dataset.confirm = "1";
    const handler = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopImmediatePropagation();
        setConfirm(null);
      }
    };
    window.addEventListener("keydown", handler, true);
    return () => {
      window.removeEventListener("keydown", handler, true);
      delete document.body.dataset.confirm;
    };
  }, [confirm]);

  const installedCount = apps.filter((app) => app.installed).length;

  return (
    <>
      <header className="panel-header detail-header">
        <button className="icon-btn" onClick={onBack} title="返回启动器" aria-label="返回启动器">
          <Icon name="back" size={18} />
        </button>
        <div className="header-title">
          <h1>应用配置</h1>
          <span>
            {apps.length} 个应用 · {installedCount} 个已安装
          </span>
        </div>
        <button className="btn btn-ghost" onClick={onImport}>
          <Icon name="download" size={16} />
          导入本机应用
        </button>
        <button className="btn btn-primary" onClick={onAdd}>
          <Icon name="plus" size={16} />
          新增应用
        </button>
      </header>

      <div className="config-body">
        {apps.length === 0 ? (
          <div className="empty-state compact">
            <div className="empty-icon">
              <Icon name="sliders" size={24} />
            </div>
            <div className="empty-title">配置列表是空的</div>
            <p className="empty-text">可以从本机已安装的应用中导入，也可以手动填写 exe 路径。</p>
            <div className="empty-actions">
              <button className="btn btn-primary" onClick={onImport}>
                <Icon name="download" size={16} />
                导入本机应用
              </button>
              <button className="btn btn-ghost" onClick={onAdd}>
                <Icon name="plus" size={16} />
                新增应用
              </button>
            </div>
          </div>
        ) : (
          <div className="config-list">
            <div className="config-head">
              <span>应用</span>
              <span>可执行文件</span>
              <span className="config-head-actions">操作</span>
            </div>
            {apps.map((app) => (
              <div className="config-row" key={app.id} onClick={() => onEdit(app)}>
                <div className="config-app">
                  <div className={`app-icon small ${app.installed ? "" : "is-muted"}`}>
                    {app.iconDataUrl ? (
                      <img src={app.iconDataUrl} alt="" />
                    ) : (
                      <span>{app.name.slice(0, 1).toUpperCase()}</span>
                    )}
                  </div>
                  <div className="config-app-text">
                    <div className="config-app-title">
                      <span className="app-name">{app.name}</span>
                      <span className="badge badge-category">
                        {CATEGORY_LABELS[app.category] ?? "其他"}
                      </span>
                      {app.installed ? (
                        <span className="badge badge-ok">
                          <span className="status-dot" />已安装
                        </span>
                      ) : (
                        <span className="badge badge-uninstalled">未安装</span>
                      )}
                    </div>
                    <span className="config-app-desc">
                      {app.description || "未填写描述"}
                      {app.installSource.kind === "none" && " · 未配置安装来源"}
                    </span>
                  </div>
                </div>
                <div className="config-path mono" title={app.exePath}>
                  {app.exePath || "未填写可执行文件路径"}
                </div>
                <div className="config-actions">
                  <button
                    className="icon-btn subtle"
                    title="编辑"
                    onClick={(event) => {
                      event.stopPropagation();
                      onEdit(app);
                    }}
                  >
                    <Icon name="pencil" size={16} />
                  </button>
                  <button
                    className="icon-btn subtle danger"
                    title="删除"
                    onClick={(event) => {
                      event.stopPropagation();
                      setConfirm(app);
                    }}
                  >
                    <Icon name="trash" size={16} />
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>

      <footer className="panel-footer config-footer">
        <span className="footer-path mono" title={configPath}>
          {configPath}
        </span>
        <div className="footer-actions">
          <button className="link-btn" onClick={onOpenFolder}>
            <Icon name="folder" size={14} />
            打开目录
          </button>
          <button className="link-btn" onClick={onOpenConfig}>
            <Icon name="external" size={14} />
            打开文件
          </button>
          <button className="link-btn" onClick={onReload}>
            <Icon name="refresh" size={14} />
            重新加载
          </button>
        </div>
      </footer>

      {confirm && (
        <div className="modal-backdrop" onMouseDown={() => setConfirm(null)}>
          <div className="modal confirm-modal" onMouseDown={(event) => event.stopPropagation()}>
            <div className="confirm-icon">
              <Icon name="trash" size={20} />
            </div>
            <h2>移除「{confirm.name}」？</h2>
            <p>只会从 KeyDock 配置里删除，不会卸载本机已安装的应用。</p>
            <div className="modal-footer">
              <button className="btn btn-ghost" onClick={() => setConfirm(null)}>
                取消
              </button>
              <button
                className="btn btn-danger"
                onClick={() => {
                  onDelete(confirm);
                  setConfirm(null);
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
}
