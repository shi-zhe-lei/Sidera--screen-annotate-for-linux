# Sidera WPS 加载项

[课堂界面预览](../README.md#界面预览) · [教室部署](../README.classroom.md) · [Windows 版](../windows/README.md)

WPS 演示把放映位置、页码和可用操作传给星罗。页内动画保持原有批注，切换到另一张幻灯片时才切换对应笔迹。**请在结束放映前截图保存需要的批注**，放映结束会清除本次放映页缓存。

## 部署与使用

1. 保存课件，退出 WPS。先以日常使用的桌面账户启动星罗，再打开 WPS 演示。
2. 在 WPS 功能区打开「批注联动 → 连接状态」。这项检查确认本地服务是否响应。把课件切到前台，再核对侧栏页码、开始放映、翻页和结束放映。
3. 若未出现该选项卡，关闭 WPS，在星罗「设置 → 加载项」选择「重新登记加载项」，重新打开 WPS。确认该 WPS 版本支持并允许 JS 加载项。
4. 仍无响应时，确认只有预期版本的星罗在运行，本地端口 `127.0.0.1:16666` 可用，加载项资源与程序来自同一版本。可查看「设置 → 关于」中的诊断与运行日志，反馈前移除个人路径和课件信息。

Linux 上可用普通用户执行 `sidera-wps-addin-install` 手动登记。源码测试请在仓库根目录执行 `bash wps-addin/install.sh`。Windows 请参阅[原生登记流程](#windows-版登记)。

Rust 版在首次运行、资源指纹改变或登记缺失时尝试自动登记。Linux [安装器](install.sh)需要 Bash 和 Python 3，在文件锁内合并项目条目，保留其他有效登记，修改前备份并在同一目录替换。手工运行默认会拒绝无法解析的 XML。Rust 自动登记和设置中的重新登记使用 `--repair`，损坏文件可能按**可恢复的条目**重建。遇到此情况，请保留 `publish.xml.sidera-backup-*` 并检查其他加载项。文件锁无法协调 WPS 或其他写入程序，请先关闭 WPS。

## 按钮与页码状态

Rust 版默认启用完整联动。是否连接、WPS 是否在前台、是否正在放映以及能否跳页分别判断。支持前台检测的后端在 WPS 退到后台时会隐藏课件页码，避免对后台文档发出命令。

| 场景 | 侧栏和操作 |
| --- | --- |
| 前台课件可从当前页开始 | 绿色「开始放映」调用 WPS 的当页放映命令 |
| 联动放映中 | 用加载项翻页，「结束放映」发给放映窗口。API 失败不会重复模拟翻页键 |
| 未联动或断线 | 隐藏课件页码，显示普通 Esc。后端能直接模拟按键时，上下键和 Esc 仍可用 |
| 非白板模式下翻页不可用 | 上下键使用主题提示色。Esc 的样式不代表连接状态 |
| 已知页码并且可跳页 | 点页码打开拨轮，拨动或输入页码，点「跳转」。放映中还可点缩略图确认 |
| 仅有部分页码信息 | 缺项显示「—」，两项都未知时隐藏。无法跳页时不打开拨轮 |
| 白板 | 10 页本地画布，外部放映状态继续跟踪。切回课件会清除白板笔迹与图形 |

### 返回上一步

放映中的上箭头按动画步数判断。当前源码仅在联动状态确认已经没有上一步时禁用它。即使页码仍是 1，播放一段动画后也可以退回。缺少可靠的步数信息时，按钮保持可用。自定义放映请同时记录放映顺序和文稿页码。见[放映起点与播放一步动画后的对照图](../docs/assets/preview/classroom-previous-step.png)。

用侧栏连续翻页时，页码和笔迹立即切换。光标模式下，绘图组会等到停止点按后再展开或收起。键盘、翻页笔和 WPS 内部翻页不等待。Plasma Wayland 下还需核对 WPS 窗口是否在前台。

### 预览与缓存

放映中打开选页框，拨轮停稳后，星罗优先请求选中页的缩略图，再预取附近页面。课件预览依赖 WPS 的 `Slide.Export` 接口。无法导出缩略图时，仍可输入页码并点「跳转」。白板预览使用本地笔迹。按住缩略图时会出现主题色边框，在图内松手确认跳转，移到图外松手取消。

3.3 正式版将「页面预览缓存」移到「设置 → 常规」，默认开启。升级自旧版的用户请重新核对开关。

- **开启时**，默认预取选中页前后各 3 页，可调为 1–5 页。课件与白板的[笔迹缓存](../rust/src/page_cache.rs)也按此范围保留当前页附近的原图，较远页面可写到系统缓存目录下的 `sidera/pages/`。
- **关闭时**，选页框只请求选中页的缩略图，笔迹缓存按内存预算压缩或写入临时文件。

缩略图在系统临时目录的 `sidera-thumbs/` 中转，读取或超时后尝试删除。缓存不能用于课后恢复，排障时请勿公开上传这些文件。

## 状态与命令

以 [JS 加载项](js/bridge.js)、[Rust 联动桥](../rust/src/wps.rs)和 [HTTP 处理](../rust/src/bridge_http.rs)为准。星罗在本机提供静态资源、状态与命令接口。

| 接口 | 用途 |
| --- | --- |
| `/hello` | 健康检查，仅表示服务可达 |
| `/ws` | 首选 WebSocket 双向通道，交换模式、状态、命令与回执 |
| `/events`、`/push` | WebSocket 不可用、关闭或 5 秒内未建立时，改用 SSE 下发命令、HTTP 上报状态。SSE 约每 5 秒请求一次状态快照 |
| `/poll`、`/config` | 兼容旧客户端和特定回退路径。若 WebSocket 和 SSE 均不受支持，不能假定会自动改用轮询 |
| `/`、`/manifest.xml`、`/index.html`、`/main.js`、`/js/bridge.js`、`/ribbon.xml` | 静态资源，未知资源返回 404 |

- `EVENT` 中的 `pos` 是放映位置，决定笔迹分页。`page` 是 `Slide.SlideIndex`，`total` 是 `Slides.Count`。自定义放映中，显示页码与放映位置可能不同。
- `ready` 表示可从当前页开始。`START` 使用 `ExecuteMso("SlideShowFromCurrent")`，可检查时先核对 `GetEnabledMso`。不可用时不会改为从头放映。
- 桥接层从当前放映窗口读取 `pos` 和 `click`。只有状态仍有效、`pos=1` 且 `click=0` 时才判定已在起点。缺失或无效的 `click` 不能作为起点依据。
- `NEXT`、`PREV` 和 `EXIT` 操作放映窗口。`GOTO` 同时核对目标页与文稿标记 `deck`，切换文稿后旧的选页请求会失效。
- `CURSOR` 请求将 WPS 指针恢复为箭头。`THUMB` 请求导出 320 × 180 PNG。加载项通过 `COMMAND_OK` 或 `COMMAND_FAILED` 报告调用结果。

C++ 旧版的 [HTTP 桥](../cpp/src/wps_bridge.cpp)使用 `/push` 与 `/poll`，侧重翻页与退出。其端点和界面与 Rust 版有差异，使用前需单独核对加载项通道和真实放映行为。

## 重试与边界

`/push`、`/poll` 携带 `sid` 与递增的 `seq` 时，服务端过滤同一流中的乱序或重复请求。事件接口对象被替换并重新登记后，旧对象的回调停止发布。多窗口环境中，桥会跟踪报告放映的窗口并尝试定向退出。

普通命令与跳页请求有 8 项入队限制，取出时丢弃超过 1.5 秒的请求。连续选择不同页时只保留最后一次绝对跳转。开始或结束指令收到失败回执后最多重试两次。不要把命令已入队视为放映已完成。

HTTP 请求头上限 8 KiB，请求行上限 4 KiB，限制读取时间、Host、Origin 和方法。回环地址与请求序号不提供身份认证。请勿将 16666 端口转发到外网。更多边界见[问题清单](../docs/ISSUES.md)。

## Windows 版登记

Windows 由 Rust 和 quick-xml 读取 ZIP 中的 `wps-addin/publish.xml` 模板，合并到 `%APPDATA%\kingsoft\wps\jsaddons\publish.xml`。修改前备份现有文件，保留其他加载项并迁移旧名称和旧地址。无需 Python、Bash 或 PowerShell，也不修改 `oem.ini`。保留与 `sidera.exe` 同目录的完整 `wps-addin/` 文件夹。

## 文件与卸载

Linux 的登记文件位于 `~/.local/share/Kingsoft/wps/jsaddons/publish.xml`。完整安装包的资源位于 `/usr/share/sidera/wps-addin/`。开发时可用 `WPS_ADDIN_DIR` 指向同一版本的完整目录。

先保存并退出 WPS，再选「设置 → 加载项 → 清除加载项登记」。Linux 也可以普通用户执行 `sidera-wps-addin-cleanup --remove-current`。**不要删除整个 `publish.xml`。** 重新启动星罗时若检测到登记缺失，可能再次自动登记。普通安装无需修改 WPS 的 OEM 配置。

## 验证

在具备 [Linux 隔离测试环境](../docs/TEST_ENVIRONMENT.md)的仓库根目录运行以下命令。Node 测试使用模拟的 WPS 对象、网络与定时器，安装器和后端测试另需对应的系统依赖。

```sh
node --test wps-addin/tests/bridge.test.cjs wps-addin/tests/state-sync.test.cjs
python3 wps-addin/tests/test_install.py
python3 tools/test_rust.py wps::
python3 cpp/tests/test_bridge_api.py
```

实机还需验证当页开始、页内动画、跨页返回、跳页预览、同一文稿多窗口、前后台切换和结束放映。早期 VMware 验证记录见 [2026-10-24 联动审计](../docs/audit/WPS_INTEGRATION_2026-10-24.md)，其结论只适用于当时版本与环境。
