# 历史审查与验证记录

[当前问题](../ISSUES.md) · [测试环境与验收矩阵](../TEST_ENVIRONMENT.md) · [发行记录](../releases/README.md) · [教室部署](../../README.classroom.md)

这里保留 2026 年 10 月的诊断、安装哈希和人工反馈。文中的“当前”“尚未提交”仅描述记录当日的状态。历史路径中的 `<预览目录>`、`%TEMP%` 和 `~` 表示测试机上的本地目录。临时日志和回退路径可能已失效，请勿把旧的安装命令直接用于今天的教室电脑。

> **白板内容的保留规则已变更。** 使用 Rust 版时，白板打开期间切换课件页不会擦掉板书。主动切回课件会清空本次白板。请先截图保存，详见[现行说明](../../README.md#切到白板展开推导)。

复测新版时，先记录[发行标签和构建来源](../releases/README.md#33-electro-stable1)。触控、快捷键或多屏问题还需记录实际后端。当前回归项目见[人工验收矩阵](../TEST_ENVIRONMENT.md#人工验收矩阵)。

## 按问题查记录

| 记录 | 当时核对的范围 | 后续查阅 |
| --- | --- | --- |
| [VMware 初查](VMWARE_COMPATIBILITY_2026-10-11.md) | 10 月 11 日启动失败与图形协议缺失 | [桌面选择](../../README.md#桌面与安装包兼容性) |
| [兼容修复](COMPATIBILITY_2026-10-24.md) | `custom.1–.2` 的 Xwayland 回补、穿透与人工确认 | [补丁适用范围](../../compat/xwayland-24.1.10/README.md) |
| [原生 Wayland](NATIVE_WAYLAND_2026-10-24.md) | `custom.3` 在 Sway 中的基础验证 | [独立测试桌面](../../compat/wayland-lab/README.md) |
| [GNOME 扩展](GNOME_NATIVE_2026-10-24.md)与[启动修正](GNOME_STARTUP_2026-10-24.md) | `custom.5` 的加载问题、`custom.7` 的 GNOME 50 参数调整 | [原生扩展说明](../../compat/gnome-extension/README.md) |
| [WPS 联动](WPS_INTEGRATION_2026-10-24.md)与[当页开始](WPS_CURRENT_SLIDE_2026-10-24.md) | `custom.4` 翻页、`custom.8` 从当前页放映 | [WPS 加载项](../../wps-addin/README.md) |
| [触摸界面](TOUCH_UI_2026-10-24.md)与[拖动释放](DRAG_RELEASE_2026-10-24.md) | `custom.6` 界面取舍、`custom.9` 鼠标释放及后续抓取 | [课堂操作](../../README.classroom.md) |
| [白板保留](WHITEBOARD_RETENTION_2026-10-24.md) | `custom.10` 和 `custom.12` 的旧版行为 | [白板验收](../TEST_ENVIRONMENT.md#人工验收矩阵) |
| [课堂界面迭代](CLASSROOM_UI_2026-10-24.md) | `custom.11–.30` 的工具栏、页码、设置与启动页 | [当前界面](../../README.md#界面预览) |
| [问题与文档复查](REVIEW_2026-10-24.md) | 10 月 24 日核对的 S01–S28、当时的测试结果与遗留工作 | [现行问题清单](../ISSUES.md)和[重构计划](../REFACTOR_PLAN.md) |

## 初评诊断材料

2026-09-30 的 `0642103` 基线曾出现 JS 重复监听、上报失败不重试、错误在线提示、缺失 manifest 时误报成功及登记覆盖等问题。查修复进度时，请结合[项目结构](../PROJECT_ANALYSIS.md)和[现行回归检查](../TEST_ENVIRONMENT.md#可重复执行的代码检查)。

目录中的 [check_addin.cjs](check_addin.cjs)、[check_cpp_bridge.py](check_cpp_bridge.py) 与 [bridge_probe.cpp](bridge_probe.cpp) 是当时的诊断探针。旧接口可能已变动，退出码 0 只说明探针执行结束。评估发布质量请使用对应提交的正式测试报告。
