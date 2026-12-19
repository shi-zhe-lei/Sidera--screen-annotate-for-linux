# Sidera 项目分析

[课堂演示](../README.md#界面预览) · [问题与验收](ISSUES.md) · [重构计划](REFACTOR_PLAN.md) · [测试环境](TEST_ENVIRONMENT.md) · [历史审查](audit/README.md)

## 当前结论

星罗的 Linux 与 Windows 版本共用 Rust 库 `sidera_core`。画笔、白板、翻页、设置和 WPS 桥在共享库中实现。窗口、输入和桌面服务由各平台接入。排查问题时，先检查同一操作在不同平台上的结果，再决定从共享状态还是具体后端入手。

以下说明以仓库 **3.3 stable.1** 和[未发布改动](../CHANGELOG.md#未发布)为准。旧版 C++ / Qt5 继续保留独立的 X11 和 Wayland 实现。历史版本的测试结果及适用环境见[审查索引](audit/README.md)。

## 结构与职责

| 要查的问题 | 从这里读起 | 重点 |
| --- | --- | --- |
| 笔迹、手势与撤销 | [app.rs](../rust/src/app.rs)、[paint.rs](../rust/src/paint.rs)、[gesture.rs](../rust/src/gesture.rs) | 逻辑坐标与设备像素转换、画布尺寸、撤销范围 |
| 白板图形与框选 | [conic.rs](../rust/src/conic.rs)、[selection.rs](../rust/src/selection.rs)、[白板底栏](../rust/src/ui/whiteboard.rs) | 逐页保存图形，提交或取消悬浮选区 |
| 光标与界面提示 | [光标图像](../rust/src/cursor.rs)、[波纹](../rust/src/ui/ripple.rs)、[单实例](../rust/src/instance.rs) | 画布与工具栏的指针切换，重复启动与设置唤起分开处理 |
| 桌面入口 | [快捷方式](../rust/src/desktop_shortcut.rs)、[安装与升级](../README.classroom.md#桌面配置) | 按启动命令识别旧桌面入口，保留应用菜单与自启动配置 |
| 课堂计时器 | [classroom_timer.rs](../rust/src/classroom_timer.rs) | 倒计时状态、暂停与提示音 |
| 侧栏与选页 | [toolbar.rs](../rust/src/toolbar.rs)、[page_picker.rs](../rust/src/page_picker.rs) | 一次触摸由一个控件处理，选页预览与实际跳转分开 |
| 白板渲染与合成 | [gpu.rs](../rust/src/gpu.rs)、[ui.rs](../rust/src/ui.rs)、[backend.rs](../rust/src/backend.rs) | 核对实际后端、更新区域和 GPU 初始化失败后的 CPU 绘制 |
| 按钮动作与定时更新 | [lib.rs](../rust/src/lib.rs)、[导航测试](../rust/src/navigation_tests.rs) | `Rt` 调用后端，`tick_shared` 协调放映状态、缩略图和动画 |
| 设置、配置与外观 | [设置界面](SETTINGS_DESIGN.md)、[主题](DARK_MODE.md)、[persistence.rs](../rust/src/persistence.rs) | 临时编辑值、主题文件、主配置和原子写入 |
| 放映状态与命令 | [wps.rs](../rust/src/wps.rs)、[加载项](../wps-addin/README.md) | 判断前台窗口、文稿、放映位置和跳页能力 |

```mermaid
flowchart LR
    INPUT[鼠标、触摸与键盘] --> ROUTE[共享事件处理]
    ADDIN[WPS 加载项] <--> BRIDGE[本地 WPS 桥]
    BRIDGE <--> ROUTE
    ROUTE --> APP[画布、工具与页状态]
    APP <--> CACHE[批注与白板缓存]
    APP --> DRAW[tiny-skia 绘制笔迹和界面]
    APP --> BOARD[白板背景与图形]
    BOARD --> DRAW
    BOARD --> GPU[可选 wgpu 合成]
    DRAW --> GPU
    DRAW --> BACKEND[平台后端]
    GPU --> BACKEND
    BACKEND --> X11[X11 / XWayland]
    BACKEND --> LAYER[layer-shell]
    BACKEND --> GNOME[GNOME 扩展]
    BACKEND --> WIN[Win32]
```

- **Linux** 从 [main.rs](../rust/src/main.rs) 进入。[X11](../rust/src/x11.rs) 同时处理原生 X11 和 XWayland 的差异。[原生 Wayland](../rust/src/wayland.rs) 与 [GNOME 扩展](../compat/gnome-extension/README.md) 使用 [Desktop](../rust/src/desktop.rs) 管理多个输出，每个输出有自己的画布、页缓存和输入状态，共享工具设置与 WPS 事件。
- **Windows** 由 [main.rs](../windows/src/main.rs) 驱动 Win32 消息循环，[win32.rs](../windows/src/win32.rs) 负责覆盖层、触摸、托盘和设置窗口。多屏和实机验证范围单列在 [Windows 工作区](../windows/README.md)。
- **旧版 C++** 的 [Widget](../cpp/src/widget.cpp) 与 [WlBackend](../cpp/src/backend_wayland.cpp) 共用 [WpsBridge](../cpp/src/wps_bridge.cpp) 和 [PageCache](../cpp/src/page_cache.h)。Wayland 只处理单个输出，没有 Rust 的 GNOME 扩展路径。

### 绘制路径

[共享绘制逻辑](../rust/src/lib.rs)用 tiny-skia 将更新区域内的笔迹和界面绘成一张位图。启用 GPU 时，wgpu 合成该位图并绘制白板背景、网格和圆锥曲线。X11 自动选择时先尝试 OpenGL，再尝试 Vulkan。[layer-shell](../rust/src/wayland_session.rs) 默认使用 CPU 上屏，实验性 GPU 需显式启用。Windows 使用 D3D12 和 DirectComposition。GNOME 扩展有单独的显示路径。GPU 初始化失败时使用 CPU，开启「渲染兼容模式」并重启也能切换到 CPU。

从 stable.1 开始，空白白板没有网格。添加坐标系或曲线后，GPU 路径由着色器绘制网格和曲线。拖动图形时仅更新受影响的界面区域。复核时请记录具体构建和图形后端。

## 数据与生命周期

| 动作 | 结果 |
| --- | --- |
| 切到另一页 | `App::switch_page` 移交当前有笔迹的画布，接管目标页快照。换页会清空当前撤销栈。 |
| 清空白板当前页 | 清除笔迹，保留该页坐标系或曲线。[清空恢复记录](../rust/src/clear_history.rs)只有一份，按页和模式匹配。 |
| 打开白板 | 暂存透明批注的页码、工具和撤销记录。白板有 10 页，每页独立保存笔迹和一个图形。放映事件可更新后台课件状态。 |
| 切回课件 | 清除本次白板的全部笔迹、图形和白板恢复记录，下次从第 1 页开始。按最新有效课件页码恢复批注，仍在原页时可继续撤销之前的操作。 |
| 退出程序 | 批注和白板都没有跨启动恢复功能。重要内容请提前截图。 |

**「页面预览缓存」默认开启。** [页缓存](../rust/src/page_cache.rs)在内存里保留当前页前后各 3 页的原始位图，范围可在「设置 → 常规」调至每侧 1–5 页。移出范围的原始位图会尝试写入本次会话的缓存目录，失败时改在内存中压缩。已压缩和已落盘的页保留索引，见 [S05](ISSUES.md#s05--页缓存静默丢失与容量差异)。打开 WPS 选页框时，星罗还会按所选页预取相邻缩略图。

关闭该选项后，仍可查看白板和所选放映页的预览。缓存按画布大小保留最多两张未压缩位图，其余页面无损压缩。单份缓存超过 32 MiB 或进程内所有页缓存合计超过 64 MiB 时，会尝试把压缩快照写入临时目录。触发落盘的阈值不能用来估算进程占用上限，画布、撤销记录、预览和显示缓冲也需要内存。

## WPS 协议现状

[加载项脚本](../wps-addin/js/bridge.js)优先使用 WebSocket，依次可回退到 SSE 配合 HTTP 上报、HTTP 长轮询。Rust 桥通过 [HTTP 请求解析](../rust/src/bridge_http.rs)与 [WebSocket 帧处理](../rust/src/bridge_ws.rs)接入。加载静态文件或收到问候只表明服务可达。

1. **确定放映来源。** 桥按 `sid` 跟踪窗口，参考有效页码和放映事件选择活动来源，忽略其他窗口的冲突快照。HTTP 上报的 `seq` 用于同一请求流去重。
2. **选择动作。** 已联动放映通过 WPS API 翻页，等待真实页号变化后再切换批注。同页动画不换页。没有联动放映时，能否模拟按键取决于后端。
3. **防止串页。** 绝对跳页校验文稿标记和页码范围。缩略图按文稿和页号区分。退出放映优先定向发送给放映窗口。命令反馈和重试仍缺少逐条唯一标识，详见 [S12](ISSUES.md#s12--http-会话与资源边界不足)。

## 构建与证据边界

Rust 版本由 [工具链文件](../rust/rust-toolchain.toml)固定，构建使用 `--locked`。Linux 与 Windows 各有锁文件。常规 [CI](../.github/workflows/ci.yml) 针对推送到 `main` 和以 `main` 为目标的 PR，包含 Linux Rust、旧版 C++、加载项、扩展模块与文档检查。Windows 构建及真实课堂桌面需另行验证。

[双架构 DEB 工作流](../.github/workflows/release.yml)在两种原生架构的运行器上测试，在 Ubuntu 20.04 容器内编译。跨标签补建时，容器内的版本来源仍需[单独核对](ISSUES.md#s27--ci文档与元数据)。安装时以[所选发行包](../README.md#安装与开始使用)的实际架构和依赖为准，部署前按[教室指南](../README.classroom.md)核对触控、投影、放映与桌面权限。
