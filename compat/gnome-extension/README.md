# Sidera GNOME 原生扩展

[教室部署](../../README.classroom.md) · [WPS 联动](../../wps-addin/README.md) · [测试环境](../../docs/TEST_ENVIRONMENT.md)

在 GNOME Wayland 中，扩展使用 GNOME Shell 的 Clutter actor 显示笔迹和处理输入。选择原生入口后，星罗无需创建 X11 覆盖窗口。[元数据](metadata.json)列出的扩展版本为 **10**，声明支持 GNOME Shell **46–50**。请在实际使用的桌面上逐项验收，尤其是触摸、多屏和分数缩放。

## 安装与切换

在当前源码生成的系统包中，桌面只放一个自动选择后端的 **Sidera** 入口。手动选择 GNOME 原生或兼容模式时请打开应用菜单。安装包与旧版 U 盘工具的差异见[教室部署指南](../../README.classroom.md#桌面配置)。

先安装完整的 [Rust 版星罗](../../README.md#安装与开始使用)。在登录 GNOME 的**普通用户**终端运行下面的命令，不要使用 `sudo`。

```sh
sidera-gnome-install
```

从源码安装扩展时，可在仓库根目录运行 `python3 compat/gnome-extension/install.py`。[安装器](install.py)需要 Python 3.9 或更高版本及 `glib-compile-schemas`、`gsettings`、`gnome-extensions`。它将扩展复制到当前用户的 `gnome-shell/extensions/`，编译设置 schema，保留其他扩展并登记启用。旧版本备份在 `${XDG_DATA_HOME:-$HOME/.local/share}/sidera/extension-backups/`。

首次安装或更新扩展后，**保存工作，注销并重新登录**。仅重启星罗，GNOME Shell 仍可能使用上次登录时加载的代码。每次切换入口前，请先保存需要的批注并退出正在运行的实例。不同入口共用设置、WPS 联动和单实例锁。

更新 DEB、RPM 或 Arch 软件包时，安装脚本会为识别到的桌面用户检查已有扩展。即使版本号相同，只要脚本或设置文件有变化，也会先备份再更新，保留原有的启用状态。未安装扩展的账户不会自动安装。共用电脑上的其他账户可分别运行 `sidera-gnome-install --update-existing`。

| 应用菜单 | 启动行为 |
| --- | --- |
| **Sidera（GNOME 原生）** | `SIDERA_BACKEND=gnome`，扩展未加载时报告启动失败 |
| **Sidera** | GNOME Wayland 中先尝试扩展。没有可用扩展时尝试 layer-shell，自动模式在缺少此协议且存在 `DISPLAY` 时可回退到 XWayland |
| **Sidera（兼容模式）** | `SIDERA_BACKEND=x11`，走 X11 或 XWayland 路径，参见[兼容性记录](../../docs/audit/COMPATIBILITY_2026-10-24.md) |

- `Ctrl+Shift+D` 切换画笔和光标。日常退出可用托盘菜单或星罗设置中的退出按钮。
- 在白板上按 `Alt+F4` 退出白板。画笔和橡皮擦在画布上各有自己的光标，移到工具栏上恢复箭头。
- `Ctrl+Shift+Escape` 紧急断开原生客户端、释放输入区域，未保存的批注会丢失。
- `sidera-gnome-install --disable` 禁用扩展。可随后从菜单选择兼容模式。

应用菜单中的「兼容模式」改变桌面入口。「设置 → 常规 → 渲染兼容模式」控制 GPU 与 CPU 的选择，需要重启星罗。GNOME 原生扩展接收 Rust 生成的像素块，切换渲染设置不会替代扩展安装。

## 实现与边界

| 功能 | 路径与限制 |
| --- | --- |
| 绘图与穿透 | Rust 软件绘制 256px 脏块，Shell 更新可见 actor；透明输入 actor 独立，按下期间保留到释放，切模式不重映射显示层 |
| 多屏 | 每个逻辑屏独立画布、页缓存；共享工具、白板页码和单个 WPS 桥；最多 16 屏，暂存最近 2 个断开屏幕 |
| 缩放/分辨率 | 按相对位置重采样笔迹；返回旧页时适配当前尺寸；显示几何改变会清空基于旧物理像素的撤销记录 |
| 触摸 | Begin/Update/End/Cancel；GNOME 不提供本桥所需的接触直径，不能保证基于物理面积的掌擦，保留多指识别 |
| 截图 | 用户点击后调用 Shell Screenshot，PNG 写到图片目录，并由 Shell 持有原生剪贴板；不申请 RemoteDesktop |
| 锁屏/概览 | 覆盖层隐藏并取消当前输入；锁屏期间不接受绘图、截图或按键，解锁后恢复现有画布 |
| 翻页与右键 | 联动放映时用 WPS API。未联动时可用 Shell 虚拟键盘发送 Up、Down 和 Escape，无需共享桌面授权。右键仅在物理释放、更新输入区后转发 |
| 原位输入 | 支持数字、小数点、十六进制字符和小键盘。扩展只在输入开启时将按键交给星罗 |
| 故障恢复 | 连接关闭、扩展停用或 5 秒没有客户端消息时移除全部覆盖 actor；不尝试自动重启桌面 |

3.3 正式版已移除侧栏连续滚动。阅读网页或 PDF 时，切回光标，在原窗口滚动。设置面板和选页拨轮仍能接收滚轮输入。

其他支持 layer-shell 的桌面可按合成器能力使用虚拟键盘、虚拟指针、截图与剪贴板。全局切换可由桌面快捷键绑定 `sidera --toggle`，[独立 Sway 测试桌面](../wayland-lab/README.md)已附此绑定。

## 本地协议 v1

[扩展桥](bridge.js)与 [Rust 原生后端](../../rust/src/gnome.rs)通过 Unix 套接字 `$XDG_RUNTIME_DIR/sidera-gnome/bridge.sock` 传输画面与输入。每次服务一个原生客户端。目录权限为 `0700`，套接字权限为 `0600`，两端核对 UID。

每包由 4 字节大端长度（包括类型字节）、1 字节类型和负载组成。控制消息类型 1 为 UTF-8 JSON，最多 64 KiB。类型 2 为像素块，单包最多 1 MiB。像素块头包含 8 个大端 u32（`generation, output index, full width, full height, x, y, width, height`），随后为预乘 RGBA8888。块起点按 256 对齐，边界块按剩余尺寸截断。

扩展在 `hello` 中声明 `toolCursor` 后，星罗才会发送类型 3 的光标图像。头部包含 5 个大端 u32（`generation, output index, size, hotspot x, hotspot y`），随后为正方形预乘 RGBA8888 图像。尺寸为 0 时恢复系统光标。白板通过 `input.whiteboard` 请求按键焦点，扩展收到 `Alt+F4` 后发送 `close_whiteboard`。

扩展先发送 `hello(protocol=1, generation, monitors, capabilities)`。Rust 每屏发送 `begin`、像素块、`end`，再提交 `input` 点击矩形；扩展只在完整帧结束时更新图像。显示配置改变会增加 generation；两端丢弃旧版本的输入/渲染命令。`ping/state` 维持连接并更新当前全屏输出。其他控制包括截图、按键、右键和文本输入。兼容的 `StartShow` 按键请求需要 WPS 演示位于前台。输入事件包含逻辑屏 ID 和局部逻辑坐标。

## 故障排查

在桌面终端核对扩展状态与错误日志。

```sh
gnome-extensions info sidera-native@sidera.local
journalctl --user -b -g Sidera
```

启动错误写入 `${XDG_STATE_HOME:-$HOME/.local/state}/sidera/startup-error.log`。状态为 `ACTIVE` 只说明扩展已加载。打开星罗的系统诊断，核对实际后端和按键、右键、快捷键能力，再测试操作。

仓库根目录可运行以下模块测试，检查 GNOME 版本参数、原位字符转换和放映前台判断。通过测试后仍需在 GNOME 中操作验证。

```sh
node --test compat/gnome-extension/tests/chrome.test.mjs \
  compat/gnome-extension/tests/keyboard.test.mjs \
  compat/gnome-extension/tests/presentation.test.mjs
```

## 用户验收

1. 画线 → 点击箭头 → 操作桌面/WPS；确认不闪、笔迹保留、按下和松开都能传递。
2. 前台 WPS 课件支持当页开始时显示绿色「开始放映」，放映中显示「结束放映」。未联动时测试模拟翻页和 Esc，不应弹出共享桌面授权。
3. 截图后粘贴到 WPS 和图片应用，确认包含原生 Wayland 窗口。
4. 分数缩放、改变分辨率、返回有笔迹的旧页；多屏拖动工具栏、拔插投影仪后恢复。
5. 长按 3 秒、双指/手掌、设备移除；锁屏/解锁与概览后恢复穿透。
6. 在选页框中用滚轮换页，再切回光标，检查原文档能否正常滚动。
7. 在课件先写一笔，进入白板后分别用退出按钮和 `Alt+F4` 返回，确认可以继续撤销课件笔迹。画笔和橡皮移到侧栏时应显示箭头。
8. 保存需要的批注，最后验证紧急快捷键和扩展停用。

<details>
<summary>早期扩展版本的兼容性修复与依据</summary>

扩展版本 2 修复 GNOME 50 移除 `Meta.is_wayland_compositor()` 后的加载错误；46–49 保留原生会话检查。升级已加载或已报错的扩展后，需要注销并重新登录才能加载新模块。

扩展版本 3 修复 GNOME 50 创建覆盖层时拒绝已移除的 `affectsInputRegion` 参数的问题；46–49 仍传入该参数，所有版本均由 actor 的 `reactive` 属性控制原生 Wayland 点击。创建失败会清理已添加的 actor，并将具体错误回传给应用。`ACTIVE` 和桥 socket 存在仅代表扩展已加载，不能替代应用启动与操作验收。详细证据见 [启动修复记录](../../docs/audit/GNOME_STARTUP_2026-10-24.md)。

扩展版本 4 根据真实鼠标移动事件携带的按键状态，清除已经松开却残留的按下记录，并取消对应客户端拖动/点击；不根据闲置时间猜测松手，不触发补偿点击。Rust 同时限制只有左键能开始工具栏拖动，正在拖动时其他按下不能覆盖其归属。详见 [拖动释放记录](../../docs/audit/DRAG_RELEASE_2026-10-24.md)。

扩展版本 6 在鼠标按住输入控件时使用 Clutter stage grab，持续接收工具栏外及屏幕顶部的移动和松开。正常释放、真实按键状态恢复、其他 Shell 抓取打断、锁屏、连接断开和扩展停用均释放抓取；不使用等待超时来判断松手，不改变键盘焦点或桌面的模态计数。扩展本身不限制坐标，屏幕边界由 Rust 的工具栏布局与拖动共同处理。依据：[Stage.grab](https://mutter.gnome.org/clutter/method.Stage.grab.html)、[Mutter 50.1 grab 生命周期](https://github.com/GNOME/mutter/blob/50.1/clutter/clutter/clutter-stage.c)、[Mutter 46 grab 撤销状态](https://github.com/GNOME/mutter/blob/46.0/clutter/clutter/clutter-grab.c)。隔离模块检查没有覆盖这项抓取交互，实际交互仍需在目标桌面验证。

扩展版本 8 修复原位输入的字符转换：GJS 的 `get_key_unicode()` 返回单字符字符串，旧逻辑错误地把数字字符再次当作编码转换，导致 `0`、小数点和 HEX 字母丢失，其余数字变成控制字符。现在保留字符本身，兼容数值码点返回值，并为缺少 Unicode 值的小键盘数字和小数点补充映射。界面继续使用原位输入，不增加输入框或弹窗。同一版本还跟踪焦点窗口与标题变化，把 `wpsPresentation` 状态回传 Rust，并在注入按键时按放映前台条件门控。

`get_key_unicode()` 的返回类型为 [`gunichar`](https://gnome.pages.gitlab.gnome.org/mutter/clutter/method.Event.get_key_unicode.html)。当时在虚拟机中仅查询同类型的 `GLib.utf8_get_char('1')`，结果为字符串 `"1"`，未操作桌面或安装更新。字符转换的 5 项隔离回归检查通过；可在仓库根目录使用 `node --test compat/gnome-extension/tests/keyboard.test.mjs` 运行。实际界面输入仍需在目标桌面确认。

</details>

参考：[GNOME session modes](https://gjs.guide/extensions/topics/session-modes.html)、[GNOME 46 Screenshot 实现](https://github.com/GNOME/gnome-shell/blob/gnome-46/js/ui/screenshot.js)、[GNOME 48 Screenshot 实现](https://github.com/GNOME/gnome-shell/blob/gnome-48/js/ui/screenshot.js)、[Shell Screenshot API](https://gnome.pages.gitlab.gnome.org/gnome-shell/shell/method.Screenshot.screenshot.html)。
