<div align="center">
  <img src="docs/logo.png" alt="KeyDock Logo" width="96" height="96" />

  # KeyDock

  **Windows 自研应用启动器 —— 全局快捷键呼出，统一启动与安装你的应用**

  [![Version](https://img.shields.io/badge/version-0.0.2-blue.svg)](https://github.com/)
  [![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11-0078D6.svg?logo=windows&logoColor=white)](https://github.com/)
  [![Tauri](https://img.shields.io/badge/Tauri-2.x-24C8D8.svg?logo=tauri&logoColor=white)](https://tauri.app/)
  [![React](https://img.shields.io/badge/React-19-61DAFB.svg?logo=react&logoColor=black)](https://react.dev/)
  [![Rust](https://img.shields.io/badge/Rust-2021-DEA584.svg?logo=rust&logoColor=black)](https://www.rust-lang.org/)
  [![License](https://img.shields.io/badge/license-MIT-green.svg)](#license)

  <p>居中悬浮面板（类 Spotlight / Raycast） · 托盘常驻 · 可视化配置 · GitHub Release 一键安装</p>
  <p>由 <b>MaxxSpace</b> 出品</p>
</div>

---

## 简介

KeyDock 是一个轻量的 Windows 应用启动器，把自己开发的应用集中收进一个悬浮面板：

- 桌面不再需要一堆快捷方式，只保留一个 KeyDock
- 已安装的应用一键启动，未安装的应用一键下载安装
- 应用列表在界面内直接增删改，无需手动编辑配置文件
- 基于 **Tauri 2 + Rust**，复用系统 WebView2，体积小、冷启快、内存占用低

## 功能特性

| 功能 | 说明 |
| --- | --- |
| 全局快捷键 | 默认 `Win + Space` 呼出/隐藏面板，被系统占用时自动回退 |
| 悬浮面板 | 无边框透明窗口，居中置顶，按内容自适应尺寸，不遮挡桌面点击 |
| 应用管理 | 面板内可视化新增、编辑、删除应用，无需手写 JSON |
| 状态识别 | 按 exe 路径自动识别「已安装 / 未安装」，已安装显示绿点 |
| 一键安装 | 配置 GitHub Release 地址，自动挑选安装包、下载并运行安装程序；安装完成后自动检测安装位置并回填可执行文件路径 |
| 图标提取 | 自动从 exe 提取图标并缓存，也支持自定义 PNG / ICO / JPG / SVG |
| 键盘导航 | 方向键选择、Enter 启动、数字键快速启动、Esc 隐藏 |
| 主题 | 浅色 / 深色 / 跟随系统 |
| 托盘常驻 | 仅托盘常驻，单实例运行，关闭面板即缩回托盘 |

## 快速开始

### 环境要求

- Windows 10 / 11（64 位）
- 系统自带或已安装 [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)（安装包会按需引导安装）

### 安装

1. 运行安装包 `KeyDock_0.0.2_x64-setup.exe`（NSIS，当前用户安装，无需管理员权限）
2. 首次启动会直接弹出启动面板，同时常驻系统托盘
3. 点击面板右上角 **+** 新增应用，或进入「应用配置」批量管理

### 日常使用

- 按 `Win + Space` 呼出面板，输入名称筛选，回车启动
- 未安装的应用会显示「安装」按钮，点击进入安装视图
- 托盘图标左键切换面板显隐，右键打开菜单（打开 / 配置 / 退出）

> **快捷键回退**：`Win + Space` 在部分系统上被输入法切换占用，KeyDock 会依次尝试
> `Win+Space` → `Ctrl+Alt+Space` → `Ctrl+Shift+Space` → `Alt+Space`。
> 发生回退时面板会显示提示条，可在「设置」中改为其他组合。

## 应用配置

配置默认保存在 `%USERPROFILE%\.keydock\apps.config.json`，界面内修改会原子写入该文件。

### 字段说明

| 字段 | 说明 |
| --- | --- |
| `name` | 应用名称 |
| `description` | 描述，展示在列表中 |
| `category` | 分类：`dev`（开发工具）/ `util`（实用工具）/ `other` |
| `exePath` | 可执行文件路径，用于判断是否已安装及启动 |
| `installSource` | 安装来源，见下节 |
| `launchArgs` | 启动参数，支持双引号 |
| `workingDir` | 工作目录，留空则取 exe 所在目录 |
| `iconPath` | 自定义图标路径，留空则从 exe 提取 |

### 安装来源（installSource）

| kind | 说明 | value 示例 |
| --- | --- | --- |
| `github` | 自动解析 GitHub Release，挑选 exe/msi（x64 优先），下载后运行 | 见下方支持的地址格式 |
| `file` | 本地安装包，直接运行 | `D:\setups\myapp-setup.exe` |
| `url` | 直链安装包，下载后运行 | `https://example.com/myapp-setup.exe` |
| `none` | 无安装来源，仅启动已安装应用 | 空 |

支持的 GitHub 地址格式：

```text
https://github.com/owner/repo
https://github.com/owner/repo/releases/tag/v1.0.0
https://api.github.com/repos/owner/repo/releases/latest
https://api.github.com/repos/owner/repo/releases/tags/v1.0.0
https://github.com/owner/repo/releases/download/v1.0.0/app-setup.exe
owner/repo
```

### 配置示例

```json
{
  "version": 1,
  "settings": {
    "hotkey": "Super+Space",
    "theme": "system",
    "hideOnBlur": true
  },
  "apps": [
    {
      "id": "9b1d2f6e-0000-4000-8000-000000000001",
      "name": "PortWatch",
      "description": "端口占用查看工具",
      "category": "dev",
      "exePath": "C:\\Tools\\PortWatch\\PortWatch.exe",
      "installSource": {
        "kind": "github",
        "value": "https://github.com/maxxspace/portwatch"
      },
      "launchArgs": "",
      "workingDir": "",
      "iconPath": ""
    }
  ]
}
```

## 键盘操作

| 按键 | 行为 |
| --- | --- |
| `↑` / `↓` | 移动选中项 |
| `Enter` | 启动选中应用，或进入安装视图 |
| `1` - `9` | 快速启动对应序号的应用 |
| `Esc` | 关闭弹窗 / 返回上级 / 隐藏面板 |
| 点击面板外 | 自动隐藏（可在设置中关闭） |

## 技术栈

- **外壳**：Tauri 2（Rust），系统 WebView2 渲染
- **前端**：React 19 + TypeScript + Vite 7
- **后端能力**：全局快捷键、托盘、单实例、ShellExecute 启动、exe 图标提取（Win32 GDI）、GitHub Release 解析与流式下载（reqwest + rustls）

## 项目结构

```text
KeyDock/
├─ src/                      # React 前端
│  ├─ components/            # 启动器 / 配置 / 表单 / 安装 / 设置视图
│  ├─ lib/                   # IPC 封装、快捷键工具、浏览器预览 mock
│  ├─ App.tsx
│  └─ styles.css
├─ src-tauri/                # Rust 后端
│  ├─ src/
│  │  ├─ lib.rs              # 插件、托盘、窗口事件
│  │  ├─ config.rs           # 配置读写（原子写入）
│  │  ├─ hotkey.rs           # 全局快捷键与回退
│  │  ├─ window.rs           # 居中、显隐、尺寸自适应
│  │  ├─ apps.rs             # 安装检测、启动、ShellExecute
│  │  ├─ icon.rs             # exe 图标提取与缓存
│  │  ├─ release.rs          # GitHub Release 解析与资产筛选
│  │  └─ commands.rs         # 前端可调用的命令
│  └─ tauri.conf.json
├─ docs/                     # 设计稿、调研与 Logo
└─ package.json
```

## 本地开发

环境：Node.js 18+、Rust（stable）、Windows。

```bash
# 安装依赖
npm install

# 仅前端预览（浏览器内使用 mock 后端）
npm run dev

# 启动桌面应用（前后端联调）
npm run tauri dev

# 类型检查 + 前端构建
npm run build

# 运行 Rust 测试
cd src-tauri && cargo test
```

## 构建发布

```bash
npm run tauri build
```

产物路径：

```text
src-tauri/target/release/keydock.exe
src-tauri/target/release/bundle/nsis/KeyDock_0.0.2_x64-setup.exe
```

## License

MIT © 2026 MaxxSpace
