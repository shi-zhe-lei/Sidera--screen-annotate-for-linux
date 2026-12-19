# Sidera · Windows 版

[下载安装包](../README.md#安装与开始使用) · [WPS 联动](../wps-addin/README.md) · [测试环境](../docs/TEST_ENVIRONMENT.md)

Windows 版面向 Windows 10 / 11 x64，使用 Win32 覆盖层，与 Linux 版共用 Rust 的画笔、白板、分页缓存和设置面板。发布物为 ZIP，使用时无需安装 Rust 或 Wine。

## 当前状态

下载时请同时记录标签和 ZIP 的校验值。当前源码已修复 GPU 首帧提交崩溃、透明区域拦截点击的问题。复现时请注明使用发布包还是自行编译的程序。

<details>
<summary>在 PowerShell 中核对 3.3 stable.1 安装包</summary>

在 ZIP 所在目录运行以下命令。此处的校验值只适用于 [v3.3-Electro-stable.1](https://github.com/offduckling4825/Sidera-annotation/releases/tag/v3.3-Electro-stable.1) 的 Windows x64 附件。其他版本可能使用相同文件名。

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath .\sidera-windows-x64.zip
```

预期 SHA-256 为 `81e7e53eb0b911926574a2803f9e057d3d208bb6ee08e7e449b85aa1502c4d90`。如不匹配，先核对下载来源和标签。

</details>

1. 保存文档并退出 WPS。将 `sidera-windows-x64.zip` **完整解压**到固定目录，保留 `fonts/`、`wps-addin/` 和 `sidera.ico`。
2. 双击 `sidera.exe`。测试画笔书写、切回光标后点击底下的窗口。没有 WPS 也可以批注。
3. 需要联动时，再打开 WPS 演示，检查「批注联动 → 连接状态」。若更换解压位置，重新检查自启动路径。
4. 结束放映、退出白板或退出程序前，用截图保留所需笔迹。

| 操作 | 入口 |
| --- | --- |
| 切换画笔与光标 | `Ctrl+Shift+D`，或托盘右键菜单 |
| 放映时切到画笔 | 检测到放映后尝试接管 `Ctrl+P`，快捷键冲突时可点侧栏画笔 |
| 打开设置 | 双击托盘图标，或右键选「设置」 |
| 切换白板 | 侧栏或托盘右键菜单 |
| 退出 | 托盘右键菜单或 `Ctrl+Shift+Q` |

默认优先使用 D3D12 和 DirectComposition 合成透明画面。遇到黑屏或闪烁时，打开「设置 → 常规 → 渲染兼容模式」，重启星罗后改用 CPU 绘制。再次关闭该选项并重启即可恢复自动选择。

已实现鼠标、`WM_POINTER` 触摸、截图、系统主题、单实例、进程扫描与屏蔽、原生设置窗口、WPS 前台判断及显示几何变化后的覆盖层重建。以单屏为验收起点。**多屏与混合 DPI、真实触摸、部分输入法组合输入和 Windows 真机 WPS 联动仍需实测。** 历史 Wine 验证覆盖过字体、渲染与部分核心测试。使用方法与已知限制见[随包说明](assets/README.txt)。

## 环境

在 **Linux x86-64** 宿主上交叉编译。准备 Bash、curl、Python 3 和包含 `x86_64-w64-mingw32-gcc`、`x86_64-w64-mingw32-objdump` 的 MinGW-w64 工具链。以下命令从仓库根目录开始，后续各节均在 `windows/` 内执行。

```sh
cd windows
./setup-toolchain.sh
./check-env.sh
```

[安装脚本](setup-toolchain.sh)默认把 Rust 1.93.1 与 `x86_64-pc-windows-gnu` 标准库放到仓库的 `.toolchains/` 下。[检查脚本](check-env.sh)还会检查 KVM、Docker 和验收镜像，缺少这些组件也会返回非零。只交叉编译时先核对 MinGW、Rust、Cargo 和 Windows target。

## 编译

[构建脚本](build.sh)使用 `--locked`，默认离线读取 `~/.cargo`。首次构建若缺少依赖，在可联网的构建机上运行第一行。缓存齐备后直接用第二行即可。

```sh
CARGO_NET_OFFLINE=false ./build.sh
./build.sh
```

产物位于 `target/x86_64-pc-windows-gnu/release/sidera.exe`。可用 `SIDERA_CARGO_HOME` 指定 Cargo 缓存。核对脚本末尾的 DLL 列表，尤其留意目标系统未必提供的 MinGW 运行库。

## 打包

```sh
./package.sh
```

[打包脚本](package.sh)会先调用构建脚本，将 EXE、图标、说明、Noto Sans CJK 字体与许可、WPS 加载项一起打入 `dist/sidera-windows-x64.zip`。它会更新 `dist/fonts/` 和 `dist/wps-addin/`，不要在这两个目录存放手工修改。脚本不执行签名，也不生成安装向导。

## 调试渲染

在独立的 Wine 测试环境下运行，先退出已有实例。以下命令使用打包后的完整资源目录，每次启动只做一项检查。

```sh
SIDERA_RENDER_PNG='Z:\tmp\sidera-ui.png' wine dist/sidera.exe
SIDERA_RENDER=cpu SIDERA_DUMP_DIB='Z:\tmp\sidera-dib.png' wine dist/sidera.exe
SIDERA_SETTINGS_SMOKE=1 wine dist/sidera.exe
```

依次检查共享 UI 渲染、CPU 路径提交的 Windows 位图和设置窗口的一次绘制。DIB 导出无法验证 DirectComposition 的合成结果，GPU 画面请在 Windows 上单独核对。启动记录位于 `%TEMP%\sidera-win-startup.log`，运行日志位于 `%TEMP%\sidera-win.log`。反馈前先移除用户路径和课件信息。

## Windows 10 验收

可用现有测试机，也可在隔离的 Linux 验收环境使用 [run-win10.sh](run-win10.sh)。先打包，再确认 Docker、`/dev/kvm`、`/dev/net/tun` 和磁盘空间可用。**脚本会发布 8006 和 3389 端口，映射可写共享目录。** 请先限制访问范围，避免在开放网络上直接运行。

```sh
./run-win10.sh
```

首次启动可能下载系统镜像并自动安装。浏览器打开 <http://127.0.0.1:8006>，或使用测试机的 RDP。脚本将 `dist/` 共享给来宾系统，可从共享盘复制完整 ZIP，解压后按[启动步骤](#当前状态)验证。默认持久盘目录为 `$HOME/win10`，可用 `SIDERA_WIN10_STORAGE` 指定其他位置。

- 单屏先测透明叠加、穿透、画笔与白板，再切换分辨率和缩放。
- 分别检查默认渲染和兼容模式。首次启动后先点穿透明区域，再轮流切换画笔、橡皮和光标。移到工具栏时应显示箭头，退出白板后应能撤销原页最后一笔。记录显卡、驱动和实际后端，核对首次显示、透明区域、白板底色、添加及移除坐标系后的网格和圆锥曲线。
- 在测试课件中依次试放映、页内动画、跨页返回、预览跳页和结束放映。切到其他窗口后确认按钮不会误操作后台课件。
- 记录系统版本、屏幕布局、缩放、输入设备与 WPS 版本。虚拟机无法覆盖的触摸与混合 DPI 项单独记录。

## 托盘与自启动

左击托盘图标显示覆盖层，双击打开设置。自启动写入当前用户的 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下的 `Sidera` 值，`--autostart` 遵循启动延迟设置。

`SIDERA_AUTOSTART_TEST=1` 会实际写入随后清除自启动值，测试时只用一次性账户或独立 Wine 前缀。

## WPS 加载项注册

Windows 端使用 Rust 与 quick-xml 合并 `%APPDATA%\kingsoft\wps\jsaddons\publish.xml`。首次运行、资源更新或登记缺失时会检查并登记。若菜单未出现，保存并退出 WPS，在星罗的「设置 → 加载项」重新登记，再打开 WPS。保留同目录下的 `wps-addin/`，具体行为见[加载项说明](../wps-addin/README.md#windows-版登记)。

## Windows 设置窗口

托盘打开独立的可调整大小窗口，复用共享的设置面板和输入处理。打开时覆盖层让出输入，关闭后恢复。数值与 HEX 输入、颜色选择及进程屏蔽均走共享事件处理。

## Windows 覆盖层结构

- **GPU 显示窗口**同时设置 `WS_EX_NOREDIRECTIONBITMAP`、`WS_EX_LAYERED` 和 `WS_EX_TRANSPARENT`。D3D12 与 DirectComposition 负责合成，图形窗口允许点击穿透。设置分层属性失败时丢弃该窗口，首帧成功提交后才显示。
- **CPU 显示窗口**保留分层置顶窗口和 `WS_EX_TRANSPARENT`。启用兼容模式、GPU 初始化失败或合成表面失效时，使用 tiny-skia 绘制，通过 `UpdateLayeredWindowIndirect` 显示逐像素透明的位图。
- **输入窗口**由 `SetWindowRgn` 控制命中范围。光标模式只响应工具栏和弹窗，书写时接收画布输入。
- **显示变化**触发窗口与缓冲区重建。后端使用虚拟桌面边界和一套缩放系数，需单独验证不同 DPI 的显示器组合。

## 与共享核心的关系

[Cargo.toml](Cargo.toml) 通过 `sidera-core` 引用 [Rust 核心](../rust/src/lib.rs)。[入口](src/main.rs)负责单实例、启动和事件循环，[Win32 后端](src/win32.rs)实现窗口、输入、托盘、显示与平台能力。更改共享行为时，分别核对 Windows 和 Linux 的表现。
