> 我想做一个Windows APP启动器，主要是根据config配置要显示的app（安装、也可能未安装）,可以通过启动器来进行安装和启动，只需要这个启动器在桌面即可，不需要太多桌面图标，可以通过快捷键来启动启动器，主要是作为自己开发的一些应用的入口启动器，如何实现最佳，看重性能和UI



你这个场景（**Windows 常驻托盘 + 全局快捷键唤起 + 读 config 显示自研 App 卡片 + 未安装可一键安装 + 已安装直接启动 + 桌面不放图标 + 看重冷启/内存/UI**），**最佳方案不是 Electron**，而是下面两条路线二选一。先给结论，再给落地。

## 选型结论（按你的权重排）

1. 首选：Tauri 2 + Vue/React + Rust
   - 安装包 **3–10 MB**，空闲内存 **30–100 MB**，冷启 **0.2–0.5s**（复用系统 WebView2，Win11 自带）
   - 官方插件直接覆盖：`global-shortcut`、`tray-icon`、`autostart`、`shell`（启动 exe / 静默跑安装包）
   - UI 用 Vue 写，和你之前问的「Electron+Vue」心智几乎一样，只是壳换成 Tauri
   - 常驻托盘隐藏窗口，热键一按 **ShowWindow + SetForegroundWindow** 近乎瞬时
2. 次选（纯 Windows、要最原生手感）：C# WPF 或 WinUI 3
   - 内存 50–150MB，自包含发布 56–60MB，框架依赖极小但需 .NET 运行时
   - `RegisterHotKey` + `WndProc(WM_HOTKEY)` + `NotifyIcon` 是 Windows 启动器最稳写法
   - 缺点：UI 想做毛玻璃/圆角动画比 Web 累一点；不跨平台
3. 不推荐 Electron
   - 常驻托盘场景空闲 150–300MB、冷启 1–2s、安装包 80–200MB，对一个“启动器”是纯浪费

> 如果你前端熟 Vue、不想碰 C#/XAML → **Tauri 2 + Vue3 + Vite** 是最优解。
>
> 如果你只想 Windows 原生、以后不跨平台 → **WPF + 自绘卡片列表** 也完全够用。

------

## 推荐架构（Tauri 版，直接照着做）

```
launcher/
├─ src/                  # Vue3 前端（卡片列表、搜索、状态徽标）
├─ src-tauri/
│  ├─ src/main.rs        # 托盘、全局热键、窗口显隐
│  ├─ src/config.rs      # 读 apps.json
│  ├─ src/launch.rs      # 检测安装 → 启动 or 跑 installer
│  └─ tauri.conf.json
└─ apps.json             # 用户可改的配置
```

### 核心行为

- 开机自启（`autostart` 插件）→ 主窗口 **创建后隐藏**，只留托盘
- 全局热键（默认 `Alt+Q` 或 `Ctrl+Shift+Space`）→ 切显示/隐藏
- 显示时：`window.show()` + `set_focus()` + 前端自动 focus 搜索框
- 点卡片：
  - 已安装 → `shell.open(path)` 或 `Command::new(exe).spawn()`
  - 未安装 → `Command::new(installer).args(["/S"]).spawn()`（静默参数按你自研安装包来）
- 安装完回写 `installed: true` 到本地缓存（不一定要改 apps.json，可存 `%APPDATA%/launcher/state.json`）

### apps.json 示例

```
{
  "hotkey": "Alt+Q",
  "apps": [
    {
      "id": "pilot",
      "name": "PilotDeck",
      "icon": "./icons/pilot.png",
      "exe": "C:/Tools/PilotDeck/PilotDeck.exe",
      "detect": "C:/Tools/PilotDeck/PilotDeck.exe",
      "installer": "./offline/pilot-setup.exe",
      "installArgs": ["/S"],
      "desc": "桌面工具"
    }
  ]
}
```

### Rust 侧关键片段（Tauri 2）

```
app.global_shortcut().register("Alt+Q")?;

app.global_shortcut().on_shortcut("Alt+Q", move |app, _s, e| {
    if e.state == ShortcutState::Pressed {
        if let Some(w) = app.get_webview_window("main") {
            if w.is_visible().unwrap_or(false) {
                w.hide().unwrap();
            } else {
                w.show().unwrap();
                w.set_focus().unwrap();
            }
        }
    }
});
```

托盘点击走同一套 show/hide 逻辑。

------

## 性能与体验细节（启动器类应用必做）

- **常驻而非冷启**：登录自启 + 隐藏窗口，热键永远“瞬时出框”
- **图标缓存**：首次从 exe 抽 Icon 存 png 到 `%APPDATA%`，之后不重复 `ExtractIcon`
- **安装检测别每次 stat 全盘**：启动时并发 `Path::exists` 一次，之后用 `ReadDirectoryChangesW` 或定时 5s 轮询只盯 detect 路径
- **窗口无边框 + 居中 + always-on-top**：Tauri 设 `decorations:false, always_on_top:true`，前端自己做圆角阴影，像 PowerToys Run
- **搜索用 fuse.js 前端模糊匹配**，别把过滤放 Rust
- **ESC 隐藏、Enter 启动、失焦自动隐藏**（启动器标配）

------

## 如果你选 WPF 的等价写法

- `RegisterHotKey(hwnd, 1, MOD_ALT, VK_Q)` + `HwndSource.AddHook` 收 `WM_HOTKEY`
- `NotifyIcon` 托盘，关闭按钮走 `Hide()` 不走 `Close()`
- 卡片用 `ItemsControl` + `WrapPanel`，图标 `ImageSource` 从 `Icon.ExtractAssociatedIcon` 拿
- 安装检测 `File.Exists(detect)`，启动 `Process.Start(exe)`，安装 `Process.Start(installer, "/S").WaitForExit()`

------

## 一句话定案

> **前端 Vue 手感 + 启动器级性能/体积 → Tauri 2 + Vue3 + 常驻托盘隐藏窗 + 全局热键**
>
> **纯 Windows 原生极简 → WPF + RegisterHotKey + NotifyIcon**
>
> **别用 Electron 做常驻启动器，内存和冷启都亏。**

