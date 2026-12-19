# 浅色、深色与跟随系统

[设置说明](SETTINGS_DESIGN.md) · [课堂界面预览](../README.md#界面预览) · [历史图库](assets/screenshots/README.md)

## 使用

从托盘打开「设置 → 外观」，选择 **浅色、深色或跟随系统**。显示模式立即切换，正常保存后重启仍会生效。首次使用且没有旧偏好时默认浅色。此功能适用于 Linux 和 Windows 共享的 Rust 界面。

| 浅色 · 外观 | 深色 · 常规 |
| :---: | :---: |
| ![浅色外观设置，包括模式、主题色和侧栏大小](assets/readme/3.3-stable/appearance.png) | ![深色常规设置，展示面板、文字和开关的对比](assets/readme/3.3-stable/general.png) |

两图均由 3.3 Electro 正式版的 Rust 绘制代码离线生成。完整界面还包括侧栏、工具面板、选页拨轮、启动画面、确认弹窗、日志和诊断。界面明暗、工具栏透明度和白板背景可以分别调整。

## 主题强调色

点「主题色」打开调色盘。可以拖动色相和颜色区域，也可输入六位 HEX（如 `#287A70`）或修改 HSV。点「应用」保存，点「取消」放弃本次选色。

空间足够时提供 8 个预设色块，最近颜色最多保留 8 个。较矮的窗口会先隐藏最近颜色，再隐藏预设色块。旧版的六种颜色名称仍能读取。

按钮、选中态和文字会按背景生成易读的配色。**自定义颜色显示得更亮或更暗时，保存的原始色值仍保持不变。** 如需改变笔迹颜色，请使用画笔面板。

## 白板与内容

白板初始为白色。点侧栏的「背景色」可切换到绿板，3.3 首个正式版中这个按钮叫「背景颜色」。早期 `.32` 版的实验性背景配置会被忽略。系统明暗变化不会翻转课件图像或笔迹，也不会更改白板底色、页码和撤销记录。白笔写在白底上仍然不易辨认，可切换绿板或改用深色画笔。

白板里，两侧工具栏上下两端的拖动条按板色和工具栏不透明度计算对比度。原有颜色太接近底色时，拖动条改用黑色或白色。按住任一端，两端一起高亮。可在浅色与深色主题中分别切换白板、绿板检查。

切回普通批注时，本次白板的笔迹和图形都会清除。需要保留的板书请在退出白板前截图。

## 跟随系统

| 平台 | 如何取得偏好 | 没有读到明确偏好时 |
| --- | --- | --- |
| Linux | [system_theme.rs](../rust/src/system_theme.rs) 通过 XDG Settings Portal 的 `ReadAll` 读取 `org.freedesktop.appearance` 下的 `color-scheme`。 | 初始使用浅色。读取失败时保留上次有效状态，稍后重试。 |
| Windows | [Win32 后端](../windows/src/win32.rs)读取当前用户的 `AppsUseLightTheme`，[消息循环](../windows/src/main.rs)在主题通知后刷新。 | 读取失败时使用浅色。 |

Linux 正常约每 2 秒读取一次，单次最多等 750 毫秒，失败后约 10 秒再试。主题读取只访问桌面外观设置，无需屏幕共享。若跟随系统没有变化，先确认桌面已提供明暗偏好，或者直接选择浅色或深色。

## 实现与验证

- [ui_theme.rs](../rust/src/ui_theme.rs)负责界面调色和对比度。[app.rs](../rust/src/app.rs)切换主题时更新界面缓存，保留画布与页面状态。
- [settings_state.rs](../rust/src/settings_state.rs)从 `appearance-v1.json` 读取模式、主题色和最近颜色，兼容旧主配置。外观文件损坏或版本无法识别时，保存操作会保留原文件并提示失败。详见[配置兼容](SETTINGS_DESIGN.md#配置兼容)。
- [render_themes.rs](../rust/examples/render_themes.rs) 可分别输出紧凑设置页与多种窗口尺寸的预览，命令见[预览与验证](SETTINGS_DESIGN.md#预览与验证)。

在具备[隔离测试环境](TEST_ENVIRONMENT.md)的 Linux 主机上，从仓库根目录运行以下命令，分别筛选主题逻辑和设置布局测试。

```sh
python3 tools/test_rust.py theme
python3 tools/test_rust.py settings_panel
```

自动化测试覆盖颜色转换、配置、模拟 Portal、布局与画布状态。实机验证应分别检查重启、系统明暗切换、多显示器、触屏和放映。Windows 还需验证原生窗口收到主题通知后的重绘。

## 公开包与本地测试包

现行安装包、架构和依赖见[安装指南](../README.md#安装与开始使用)。以下为 **2026 年 10 月的历史记录**，供追溯主题功能和早期安装环境使用。后续版本请查所选发布包的元数据。

[custom.34](releases/2026-10-25-custom34.md) 引入主题功能，[custom.35](releases/2026-10-25-custom35.md) 补充小屏设置修复。早期界面截图见[历史主题预览](assets/preview/README.md)。

<details>
<summary>查看 2026-10-25 的 custom.33 虚拟机安装记录与校验值</summary>

2026-10-25 曾从源码 `31ef325a473c46bbe379b404efc7ce43f181ff6a` 编译并覆盖安装 **3.0-Electro-testing+custom20261025.33** 到 VMware Ubuntu 26.04.1 amd64。此版保留原来的白板底色。包要求 libc6 ≥ 2.43，不能作为 Ubuntu 24.04 或麒麟 ARM64 的安装包。

- 安装状态为 `install ok installed`，37 个安装文件的 SHA-256 与包内容一致。
- 原有用户配置校验一致，当时 GNOME 扩展文件未变化，因此未重新登录桌面。
- 安装保留旧 Sidera 进程，退出并重开 Sidera 后使用新版。未操作真实桌面或 WPS。
- 当时将旧包与二进制留在虚拟机的 `/var/backups/sidera-compat-20261025/`。

当时的包 SHA-256 为 `e23a89cd7fe485fea137cff250b18ed0db1ebdac65762cda2579fbf6927814d7`。

当时的程序 SHA-256 为 `7b1f27763f45967bf863cadd327e2c2a4fb9c6ef11baba89fe24ca12cb50e0cc`。

</details>
