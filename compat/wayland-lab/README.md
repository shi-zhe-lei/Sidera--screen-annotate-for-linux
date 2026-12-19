# 可开关的 Wayland 测试桌面

在现有 Ubuntu Wayland 桌面中打开一个独立的 Sway 窗口，用同一份星罗程序对照 layer-shell 与 XWayland 两条路径。无需切换默认桌面。[历史验证](../../docs/audit/NATIVE_WAYLAND_2026-10-24.md)使用 VMware Ubuntu 26.04.1、Sway 1.11 和 wlroots 0.19.2。若只想在 GNOME 中正常使用星罗，请看 [GNOME 原生扩展](../gnome-extension/README.md)。

首次使用先完成[安装与日志](#安装与日志)中的准备。

## 使用

1. 先保存并退出原桌面的 Sidera，避免同时显示两套工具栏。
2. 在应用菜单搜索 **Wayland 测试桌面**。默认启动原生 Wayland；该按钮启动的 Sidera 明确设置 `SIDERA_BACKEND=wayland`，并移除 `DISPLAY`，不能静默回退到 X11。
3. 选画笔画线，点箭头，再点击中间的穿透测试区域。正常情况下“按下”和“松开”计数同时增加。
4. 用 **XWayland 对照** 切换同一程序的 X11 后端；用 100% / 125% / 150% / 200% 调整缩放。切换后端会退出测试中的 Sidera 并重新启动，当前批注随退出丢失。只调整缩放时，程序会重采样现有画布并清除旧尺寸的撤销记录。
5. 点击 **结束测试，返回 Ubuntu**。也可在原桌面应用菜单选择 **关闭 Wayland 测试桌面**；测试窗口内的 `Ctrl+Shift+Escape` 同样退出。

测试窗口内可按 `Ctrl+Shift+D` 切换画笔与光标，或点「关闭 Sidera」只关闭测试实例。200% 下可向下滚动面板。XWayland 对照仍运行在 Wayland 桌面中，不能代替原生 X11 会话验收。GNOME 本身仍不提供 layer-shell；安装测试桌面不会使 GNOME 获得该协议。

## 对照两种显示路径

从 stable.1 起，layer-shell 默认用 CPU 上屏。记录实际渲染后端、缩放和显示输出。若要测试实验性 GPU，再按[渲染设置](../../docs/SETTINGS_DESIGN.md#页面预览缓存与渲染)单独启动一次。GNOME 原生入口使用[独立扩展](../gnome-extension/README.md)。

在两条路径各写一笔，进入白板，检查上下拖动条、画笔和橡皮光标。按 `Alt+F4` 后应回到原页，并可撤销先前的笔迹。XWayland 下另记桌面环境是否截获快捷键。

## 安装与日志

[测试面板](panel.py)直接运行 `/usr/bin/sidera`。请先安装要测试的 Rust 版星罗，单独编译出的 `rust/target/release/sidera` 不会自动被选中。目标会话需要有效的 `WAYLAND_DISPLAY`。以下命令从仓库根目录运行。

```sh
test -x /usr/bin/sidera
sudo apt install --no-install-recommends sway swaybg xwayland grim bubblewrap \
  dbus-daemon python3-gi gir1.2-gtk-4.0 desktop-file-utils
sudo bash compat/wayland-lab/install.sh
sidera-wayland-lab
```

只有依赖和测试工具安装需要管理员权限。以普通用户运行[启动器](launcher.py) `/usr/local/bin/sidera-wayland-lab`，面板与配置在 `/usr/local/share/sidera-wayland-lab/`。命令行 `sidera-wayland-lab --stop` 只访问这个测试环境自己的 Sway 通信文件。

每次启动创建新的测试家目录、运行目录、进程/网络空间和 D-Bus。测试中的单实例锁、设置、WPS 登记和本地服务与正常桌面隔离；不会导入或修改正常桌面的 Sway 配置，也不向用户的 systemd 环境写变量。窗口使用软件渲染，日志里的 GPU 加速回退提示不等于启动失败。

日志保存在 `~/.local/state/sidera-wayland-lab/<日期时间-进程号>/`：

- `desktop.log`：测试桌面与面板输出。
- `sidera-wayland-*.log` / `sidera-x11-*.log`：每次启动的 Sidera 后端与绘图日志。
- `home/`：本次测试的独立配置；关闭后保留以便排查，下次创建新目录。

本工具用于覆盖层、鼠标穿透和缩放测试。物理触摸、多屏、截图与剪贴板、全局热键和 WPS 联动仍要在目标桌面分别验收。

## 自动回归

先在仓库根目录执行 `python3 tools/test_rust.py --wayland`，它会在独立的 headless Sway 中运行默认跳过的 [Rust 共享内存测试](../../rust/src/wayland_tests.rs)。检查 C++ 旧版时另用 `python3 cpp/tests/test_core_state.py`。依赖和隔离条件见[测试环境](../../docs/TEST_ENVIRONMENT.md)。

如要测试实际画线、切换和穿透，运行[完整交互脚本](../../rust/tests/test_wayland_native.py)。它在独立临时用户目录启动无头 Sway，使用显式传入的二进制，不依赖上述菜单入口。

```sh
sudo apt install --no-install-recommends build-essential libwayland-dev libwayland-bin gir1.2-gdkpixbuf-2.0
(cd rust && cargo build --locked)
python3 rust/tests/test_wayland_native.py rust/target/debug/sidera
```

可选参数 `--unit-binary` 接受由 `(cd rust && cargo test --locked --lib --no-run)` 输出的 **sidera_core 测试可执行文件**，可在交互前补跑两个 `wl_shm` 延迟 release 测试。请核对实际执行项数，传入主程序的测试文件可能筛不到目标用例。指定过 `CARGO_TARGET_DIR` 时按实际输出路径调整。鼠标辅助程序从 `wayland_pointer.c` 和仓库协议 XML 编译，使用持续存在的 Wayland 虚拟鼠标；不使用 XTest。也可通过 `--pointer-helper` 指定在同架构环境编译好的辅助程序。

自动场景关闭 XWayland，并覆盖首次 1920×1080 configure、连续画线、完整 press/release 穿透、切换前后笔迹像素比较、分辨率变化及 100% / 125% / 150% / 200% 缩放。脚本使用固定工具栏点击坐标，界面布局更新后若出现回归，请结合日志与截图核对命中位置，再判断后端是否异常。

实现所依据的接口：[Wayland 共享缓冲规范](https://wayland.freedesktop.org/docs/html/apa.html)、[Sway 1.11 配置参考](https://github.com/swaywm/sway/blob/1.11/sway/sway.5.scd)。
