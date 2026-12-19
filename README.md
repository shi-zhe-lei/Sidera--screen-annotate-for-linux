<div align="center">

<img src="sidera.png" width="64" alt="星罗标志">

# Sidera · 星罗

[![CI](https://github.com/offduckling4825/Sidera-annotation/actions/workflows/ci.yml/badge.svg)](https://github.com/offduckling4825/Sidera-annotation/actions/workflows/ci.yml)
[![版本 3.3 Electro-stable.1](https://img.shields.io/badge/3.3-Electro--stable.1-b98237?style=flat-square)](https://github.com/offduckling4825/Sidera-annotation/releases/tag/v3.3-Electro-stable.1)
[![发行包下载次数](https://img.shields.io/github/downloads/offduckling4825/Sidera-annotation/total?style=flat-square&color=277965)](https://github.com/offduckling4825/Sidera-annotation/releases)
[![Rust 1.93.1](https://img.shields.io/badge/Rust-1.93.1-966044?style=flat-square)](#从源码构建)
[![许可 GPL v3](https://img.shields.io/badge/license-GPL_v3-5a6f69?style=flat-square)](LICENSE)

[![平台 Linux](https://img.shields.io/badge/platform-Linux-5a6f69?style=flat-square)](#桌面与安装包兼容性)
[![X11 与 Wayland](https://img.shields.io/badge/display-X11_%2F_Wayland-476980?style=flat-square)](#桌面与安装包兼容性)
[![Windows 10 和 11](https://img.shields.io/badge/Windows-10_%2F_11-286dad?style=flat-square)](windows/README.md)
[![架构 x86-64 和 ARM64](https://img.shields.io/badge/arch-x86--64_%2F_ARM64-5a6f69?style=flat-square)](#安装与开始使用)
[![WPS 演示联动](https://img.shields.io/badge/WPS-%E6%BC%94%E7%A4%BA%E8%81%94%E5%8A%A8-b54c46?style=flat-square)](wps-addin/README.md)

[下载安装](#安装与开始使用) · [画笔与白板](#界面预览) · [WPS 演示](#在课件上批注与翻页) · [教室部署](README.classroom.md) · [更新记录](CHANGELOG.md) · [文档目录](docs/README.md)

</div>

星罗是一款为 Linux 教室触摸屏开发的屏幕批注工具，也有 [Windows 版](windows/README.md)。打开课件、网页或 PDF，点屏幕左边或右边的画笔就能写。点回光标，可以继续操作下面的窗口。笔迹留在屏幕上，不会写进原文件。

![例题放映到第 2 页，在题目下方画出梯子靠墙的示意图，列式求出高度为 4 米](docs/assets/readme/3.3-stable/ladder.png)

上图中，题干是课件原文，红色下划线、三角形和算式都是放映时加的批注。连上 WPS 演示后，翻到下一页就能接着讲新题，翻回来还能看到这道题的解法。[查看放映原图](docs/assets/readme/3.3-stable/ladder.png)

## 安装与开始使用

下表列出 [3.3 Electro stable.1](https://github.com/offduckling4825/Sidera-annotation/releases/tag/v3.3-Electro-stable.1)的安装包。Linux 上用 `uname -m` 查看架构。`x86_64` 选 x86-64，`aarch64` 选 ARM64。[查看其他版本](https://github.com/offduckling4825/Sidera-annotation/releases)

| 系统 | x86-64 | ARM64 |
| --- | :---: | :---: |
| Debian / Ubuntu | [DEB](https://github.com/offduckling4825/Sidera-annotation/releases/download/v3.3-Electro-stable.1/sidera_3.3-Electro-stable.1_amd64.deb) | [DEB](https://github.com/offduckling4825/Sidera-annotation/releases/download/v3.3-Electro-stable.1/sidera_3.3-Electro-stable.1_arm64.deb) |
| Fedora | [RPM](https://github.com/offduckling4825/Sidera-annotation/releases/download/v3.3-Electro-stable.1/sidera-3.3-Electro.stable.1.x86_64.rpm) | [RPM](https://github.com/offduckling4825/Sidera-annotation/releases/download/v3.3-Electro-stable.1/sidera-3.3-Electro.stable.1.aarch64.rpm) |
| Arch Linux | [pkg.tar.zst](https://github.com/offduckling4825/Sidera-annotation/releases/download/v3.3-Electro-stable.1/sidera-3.3_electro_stable.1-1-x86_64.pkg.tar.zst) | [pkg.tar.zst](https://github.com/offduckling4825/Sidera-annotation/releases/download/v3.3-Electro-stable.1/sidera-3.3_electro_stable.1-1-aarch64.pkg.tar.zst) |
| [Windows 10 / 11](windows/README.md) | [ZIP](https://github.com/offduckling4825/Sidera-annotation/releases/download/v3.3-Electro-stable.1/sidera-windows-x64.zip) | — |

### Debian / Ubuntu

下载对应的 DEB，在文件所在目录打开终端。以下命令会根据本机架构选择文件。

```sh
arch=$(dpkg --print-architecture)
pkg="sidera_3.3-Electro-stable.1_${arch}.deb"
sha256sum "$pkg"
```

<details>
<summary>核对 DEB 的 SHA-256 和依赖</summary>

```text
eafafb6143ce0a342f220a7942e97e2c4ae86349570fb1b02052503e98f45606  sidera_3.3-Electro-stable.1_amd64.deb
e024126f34f8c5bc704fdb2e36e87972530f70662240fbe5f9d199a50d6f6bd6  sidera_3.3-Electro-stable.1_arm64.deb
```

这两个 DEB 都依赖 `libc6 (>= 2.30)` 和 `libgcc-s1`。推荐安装 `fonts-noto-cjk`、`python3`、`libvulkan1`、`libegl1` 和 `libgles2`。如果系统禁用了推荐依赖，登记 WPS 加载项或安装 GNOME 扩展前请先确认能运行 `python3`。其他版本可用 `dpkg-deb -f "$pkg" Architecture Depends Recommends` 查看。

</details>

核对无误后，在同一个终端安装。

```sh
sudo apt install "./$pkg"
```

<details>
<summary>Fedora、Arch Linux 和 Windows 的安装方法</summary>

在下载目录中运行与发行版对应的命令。下面以 x86-64 为例，ARM64 请把文件名里的 `x86_64` 换成 `aarch64`。

**Fedora**

```sh
sudo dnf install ./sidera-3.3-Electro.stable.1.x86_64.rpm
```

**Arch Linux**

```sh
sudo pacman -U ./sidera-3.3_electro_stable.1-1-x86_64.pkg.tar.zst
```

**Windows 10 / 11 x64**

把 ZIP 完整解压到固定目录，保留 `fonts/`、`wps-addin/` 和 `sidera.ico`，双击 `sidera.exe`。校验值、自启动和多屏测试情况见 [Windows 版说明](windows/README.md#当前状态)。

</details>

### 第一次启动

1. 要用 WPS 联动，先保存课件并退出 WPS。只用屏幕批注和白板可以跳过这一步。
2. 在应用菜单打开 **Sidera**。GNOME Wayland 用户请先按[桌面说明](#桌面与安装包兼容性)安装扩展。
3. 打开一份文档，点侧栏的画笔写几个字，再点光标试着滚动文档。普通网页和 PDF 滚动时，笔迹仍在原来的屏幕位置，往下讲之前可以先清空。
4. 需要联动时，重新打开 WPS 演示，在「批注联动 → 连接状态」中检查连接。把课件切到前台，看看两侧显示的页码是否和课件一致。

给多间教室装机时，建议先用授课账号在一台机器上做一次[试讲验收](README.classroom.md#试讲验收)。[旧版 U 盘工具](tools/usb-kit/README.md)只适用于指定的 ARM64 / X11 环境，不能直接换入这里的正式版安装包。

## 界面预览

> 本页按当前源码介绍操作。上面的 stable.1 安装包已支持课堂计时器、连续翻页和缩略图按压反馈。画笔面板防误触、彻底清除、工具栏启动位置、开发者选项和桌面快捷方式等改动见[未发布记录](CHANGELOG.md#未发布)。

### 换笔、擦除和撤销

点一下画笔开始写，再点一次选颜色和粗细。橡皮也一样，再点一次就能调大小。左右两侧都能操作。要给题目腾出位置，按住工具栏顶端或底端的短横条，上下拖动即可。

用鼠标写字时，指针会随画笔和橡皮切换，移到工具栏上变回箭头。从画布起笔，写到哪一侧的工具栏，那一侧就暂时隐藏。移开或抬笔后，工具栏在原位出现。擦除时也一样。

![左右工具栏的上下两端都有拖拽条。左图用 5 px 红笔圈出斜边长，右图用 60 px 橡皮擦去答案](docs/assets/readme/3.3-stable/tools.png)

| 想做什么 | 操作 |
| --- | --- |
| 写细字或圈出重点 | 画笔有 10 种颜色，笔宽可选 2、3、5、10 px。 |
| 擦掉一个字或一行算式 | 橡皮可选 20、30、60、80 px。触摸屏能上报接触面积时，也可以用手掌擦。 |
| 刚写错了一笔 | 点「撤销」。当前页最多可回退 12 步，切页后撤销记录重置。没有可撤销的操作时，按钮会变灰。 |
| 擦掉整页笔迹 | 点「清空」或橡皮面板里的「清空当前页」。白板上的坐标系和曲线会保留。 |
| 不小心点了清空 | 点「恢复」。星罗只保留最近一次清掉的非空笔迹。回到原来的模式和页面，页面仍为空时才能恢复。 |
| 不再保留已清空的笔迹 | 工具栏显示「恢复」时，打开橡皮面板，点「彻底清除」。当前页的恢复记录会立即删除，无法撤销。 |

光标模式下点「恢复」，找回笔迹后会自动切到画笔，可以接着写。画笔和橡皮擦共用两格高的「恢复」按钮，上下都能点，切换工具时按钮大小不变。恢复笔迹或重新落笔后，这两格会重新分成「清空」和「撤销」。

画笔面板打开时，轻点画布可以关掉面板，抬手后不会留下小点。直接写字也可以，第一笔会从落笔处开始。要在选完颜色后立即点一个点，按住稍久一点再松开。

在支持多点触摸的屏幕上，可以几个人同时写。手指写字时容易误擦，可以在「设置 → [开发者选项](docs/SETTINGS_DESIGN.md#开发者选项)」里调高手掌识别阈值。手掌放上去却画出线条时，可以适当调低。设备无法上报触点大小时，建议直接选橡皮。

### 在课件上批注与翻页

在 WPS 演示中选好起始页。侧栏出现绿色的「开始放映」时，点它就能从当前页开始。放映中，这个位置会换成红色的「结束放映」。

<details>
<summary>查看放映前的工具栏和当前页码</summary>

![放映前停在勾股定理第 1 页，左右两侧显示 1/3 和绿色的开始放映按钮](docs/assets/readme/3.3-stable/before-show.png)

</details>

用上下箭头翻页。播放同一页里的动画时，已写的内容留在原处。换到另一张幻灯片时，星罗才会切换这一页的笔迹。

讲到第 3 页，学生问「梯子原来搭了多高？」这时可以点侧栏的「3 / 3」，把拨轮拨到第 2 页，或直接输入页码。点一下缩略图，就能回看第 2 页算出的 4 米。

![当前讲到第 3 页，右侧选页框正在预览第 2 页的梯子例题](docs/assets/readme/3.3-stable/page-preview.png)

**连续翻页和返回上一步**

- 当前源码中，WPS 确认已到放映起点时，两侧的上箭头会变灰，点按无效。第一页播出一步动画后，就能点上箭头退回上一步。如果 WPS 没有上报动画步数，上箭头仍可用。
- 光标模式下连续点侧栏箭头，页面和笔迹立即切换，翻页键留在原位。停止点按后，有笔迹的页面等 600 毫秒展开画笔组，空白页等 900 毫秒收起。用键盘、翻页笔或 WPS 自身翻页时，画笔组立即跟随页面变化。
- 在白板或 WPS 选页框里按住缩略图，会看到主题色边框。松手即可跳转。想取消时，把手指移到图外再松开。

只有 WPS 能提供完整页码并且支持跳页时，才能打开选页框。看不到缩略图时，可以直接点「跳转」。如果只看到 Esc，找不到课件页码，请看[联动状态说明](wps-addin/README.md#按钮与页码状态)。

> [!IMPORTANT]
> **要把解题过程留给学生，请在结束放映前点「截图」。** 看到「已保存」后，检查图片目录中的 PNG，或试着粘贴到文档里。开始和结束联动放映时，星罗都会清空课件批注。退出程序也不会自动保存笔迹。

### 切到白板，展开推导

题目下面写不下了，点侧栏的「白板」。课件上的批注会暂时收起。白板有 10 页，用上下箭头翻页，点页码可以直接选页。点「背景色」可换成绿板，适合用白笔写算式，再用黄笔标出结果。

![绿板上画出三条边分别为 3、4、5 的直角三角形，用黄色标出 9 加 16 等于 25](docs/assets/readme/3.3-main/green-board.png)

要给下一行腾地方，点底部的「框选」，框住一组笔迹后拖动，点「完成」放下。想保留原来的位置就点「取消」。

底部还可以插入坐标系、椭圆、双曲线或抛物线，每页放一个。拖中心点移动图形，拖旁边的圆柄旋转。点参数值可以直接输入数值。调整好后点「完成」回到画笔。

只有当前页有坐标系或曲线时，左右侧栏才会显示光标。点光标可以继续编辑图形。删掉图形或翻到没有图形的页，侧栏就只在画笔和橡皮之间切换。

![白板上正在调整半长轴为 5、半短轴为 3 的椭圆，可见焦点、旋转柄和底部参数栏](docs/assets/readme/3.3-main/ellipse.png)

点「归位」让图形回到屏幕中央并转正，格距和大小保持不变。「移除」只去掉图形，写在旁边的算式还在。

**退出白板会清掉全部 10 页的笔迹和图形。** 要保留几页板书，就先逐页截图。回到原来的课件页后，批注会重新显示，还能继续撤销打开白板前的操作。白板里的操作单独撤销，不占用课件的撤销次数。

### 给课堂练习计时

在「设置 → 常规」打开「课堂计时器」，两侧工具栏底部都会出现计时按钮。点任意一侧，选 1、3、5 分钟，或按练习时长调到 1–60 分钟。点「开始」后，倒计时显示在屏幕右上角。翻页和写字都不用停表。要中途讲解，再点计时按钮即可暂停、继续或重置。

### 调整工具栏与阅读方式

从托盘打开设置。设置已经打开时，再点托盘会用主题色波纹提示当前位置，保留所在页面和正在输入的内容。再次启动星罗会提示两侧工具栏，打开的设置页也会一起提示。首次启动没有波纹。

在「设置 → 外观」里调节「工具栏启动位置」，左右两侧会同步预览。0% 靠顶，50% 居中，100% 靠底。也可以点百分比直接输入数值，按 Enter 保存。

上课时想临时挪一下，按住工具栏的任一拖拽条，[上下两端会一起高亮](docs/assets/readme/3.3-stable/drag-feedback.png)。松手后工具栏停在新位置，下次启动仍按设置放置。点顶部的箭头可以收起工具栏。

「工具栏大小」默认是 100%，可调范围为 50%–140%。画笔和橡皮面板随工具栏一起缩放，白板底部工具栏保持原来的大小。

<details>
<summary>外观设置 · 主题、透明度、工具栏大小与启动位置</summary>

![工具栏启动位置设为 75% 时，左右两侧工具栏都靠近屏幕下方](docs/assets/readme/3.3-main/toolbar-startup-position.png)

工具栏可以选浅色、深色或跟随系统。切换主题不会改变白板底色和笔迹颜色。开启「放映时淡化工具栏」后，闲置 6 秒会变淡，轻点即可恢复。

</details>

### 调整页面缓存与渲染方式

在「设置 → 常规」里可以调整**页面预览缓存**。3.3 正式版默认开启，当前页前后各保留 3 页原图，可改为 1–5 页。找不到页数设置时，点面板底部的右箭头。关闭缓存后仍可预览选中页。旧版 v3 配置升级时会重新开启缓存，升级后可以手动关闭。

<details>
<summary>查看「常规」里的页面预览缓存和渲染兼容模式</summary>

![深色常规设置，页面预览缓存开启，渲染兼容模式关闭](docs/assets/readme/3.3-stable/general.png)

X11 默认先试 OpenGL，再试 Vulkan。原生 Wayland 的 layer-shell 路径默认由 CPU 上屏，Windows 优先使用 D3D12 和 DirectComposition。遇到黑屏或显示异常时，可打开「渲染兼容模式」并重启星罗。详见[各后端的渲染设置](docs/SETTINGS_DESIGN.md#页面预览缓存与渲染)。

</details>

3.3 正式版移除了侧栏的连续滚动功能。阅读长网页或 PDF 时，点光标，再在浏览器或阅读器里滚动。批注会留在屏幕原来的位置。

*预览中的课件由 PowerPoint 导出。工具栏、笔迹和白板用星罗 3.3 的 Rust 绘制代码离线生成，其中课件图和部分设置图沿用 3.3 首个正式版的布局。白板图和启动位置示例使用后续源码，WPS 联动状态为模拟。全屏图按 2240 × 1260 桌面、100% 工具栏大小绘制，原图为 4480 × 2520。课件图中的工具栏不透明度为 80%。画笔和橡皮图展示两侧工具栏的全貌。[上一版课件示例](docs/assets/readme/3.3-rc1/lesson.png) · [历史截图](docs/assets/screenshots/README.md)*

## 桌面与安装包兼容性

Linux 下可以用 `echo "$XDG_SESSION_TYPE"` 查看当前会话类型。切换启动方式前，请先从托盘退出已经运行的星罗。

| 桌面 | 启动方式 | 注意事项 |
| --- | --- | --- |
| X11 | 打开 **Sidera** | 透明显示需要桌面合成器。触摸优先使用 XInput 2.2。 |
| GNOME Wayland | 普通用户运行 `sidera-gnome-install`，保存工作并注销重登，再打开 **Sidera（GNOME 原生）** | [扩展](compat/gnome-extension/README.md)声明支持 GNOME 46–50，各版本的验证情况见[测试记录](docs/TEST_ENVIRONMENT.md)。 |
| 支持 layer-shell 的 Wayland 桌面 | 打开 **Sidera** | 翻页、截图和剪贴板功能取决于合成器提供的协议。 |
| 需要 XWayland 的桌面 | 打开 **Sidera（兼容模式）** | 部分 Mutter / XWayland 组合有[兼容性限制](docs/audit/COMPATIBILITY_2026-10-24.md)。 |

### 常见问题

**打开其他白板软件后，星罗的工具栏怎么不见了？**

在 X11 上，星罗检测到希沃白板 5 或 Sapientia 窗口可见时会自动收起工具栏，暂时禁止展开。切回课件后若仍无法展开，请查看「设置 → 关于 → 系统诊断」里的「白板避让」状态。

**怎样用键盘切换画笔和光标？**

X11、GNOME 原生模式和 Windows 默认使用 `Ctrl+Shift+D`。其他 Wayland 桌面可在系统快捷键里绑定 `sidera --toggle`。放映时星罗会尝试接管 `Ctrl+P`，与其他程序冲突时可直接点侧栏画笔。

**WPS 里找不到「批注联动」怎么办？**

保存课件并退出 WPS。在星罗的「设置 → 加载项」中点「重新登记加载项」，再打开 WPS 演示。Linux 也可用普通用户运行 `sidera-wps-addin-install`。仍然看不到选项卡时，请确认 WPS 允许使用 JS 加载项，参见[加载项排查步骤](wps-addin/README.md#部署与使用)。

**星罗没有启动，去哪里找日志？**

Linux 启动错误记录在 `${XDG_STATE_HOME:-$HOME/.local/state}/sidera/startup-error.log`。如果能打开设置，在「关于」里查看「系统诊断」和「运行日志」。发日志前请去掉个人路径和课件信息。

## 从源码构建

Linux 主版本使用 Rust 1.93.1。界面和笔迹由 tiny-skia 绘制，wgpu 可用于白板图形和画面合成。构建 Rust 版无需 Qt。在仓库根目录执行以下命令，生成的程序位于 `rust/target/release/sidera`。

```sh
cd rust
cargo build --release --locked
cargo test --locked
```

<details>
<summary>Linux 打包、C++ 旧版与 Windows 构建</summary>

- **Linux 打包。** 在 `rust/` 下按目标架构运行 [build_amd64.sh](rust/build_amd64.sh) 或 [build_aarch64.sh](rust/build_aarch64.sh)，产物位于 `rust/dist/`。容器构建需自行准备 sysroot。ARM64 交叉编译还需 `rustup target add --toolchain 1.93.1 aarch64-unknown-linux-gnu`。详见[构建脚本](rust/build_container.sh)和 [Arch 配方](rust/arch/PKGBUILD)。
- **C++ / Qt5 旧版（3.3 RC1）。** 安装 Qt5、X11、XCB、Xext 和 Xtst 开发包后，在仓库根目录执行 `make -C cpp -j"$(nproc)"`。两版共用 [WPS 加载项](wps-addin/README.md)和 `sidera` 包名，安装时会互相替换。
- **Windows x64。** 共享 Rust 核心，覆盖层、触摸和打包使用 Windows 实现。构建步骤与验证范围见 [Windows 工作区](windows/README.md)。

</details>

## 参与项目

在 [Issues](https://github.com/offduckling4825/Sidera-annotation/issues) 反馈问题时，请写明星罗版本、系统、桌面会话、输入设备和[复现步骤](CONTRIBUTING.md#有用的问题反馈)。涉及安全的问题请按[安全政策](SECURITY.md)私密报告。提交改动前请阅读[贡献指南](CONTRIBUTING.md)和[协作约定](AGENTS.md)，从 `main` 创建短分支，向 `main` 提交 PR。

[文档目录](docs/README.md) · [项目结构](docs/PROJECT_ANALYSIS.md) · [测试环境](docs/TEST_ENVIRONMENT.md) · [问题清单](docs/ISSUES.md) · [重构计划](docs/REFACTOR_PLAN.md) · [开发计划](TODO.md)

项目作者 **Carl_Jin**，贡献者 **Gary_6Stones**，教程与体验顾问 **ofkuyu**。

项目采用 [GNU GPL v3](LICENSE)。[第三方许可](LICENSES.md) · [作者与致谢](NOTICE.md)
