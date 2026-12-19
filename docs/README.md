# 星罗文档

[返回首页](../README.md) · [选择安装包](../README.md#安装与开始使用) · [看课堂演示](../README.md#界面预览) · [查看更新](../CHANGELOG.md)

本指南介绍 Sidera `main` 分支的 Rust 实现。先在「设置 → 关于」核对版本。下载的安装包、正在阅读的分支和教室里实际运行的版本可能不同。

[3.3 stable.1 的发行记录](releases/README.md#33-electro-stable1)列出安装包、标签与校验值。核对桌面快捷方式、启动位置或开发者选项时，请先看[未发布改动](../CHANGELOG.md#未发布)。

## 上课与部署

| 我想做什么 | 从哪里开始 |
| --- | --- |
| 给 Linux 教室安装、升级或卸载星罗 | [教室部署指南](../README.classroom.md) · [安装后试讲](../README.classroom.md#试讲验收) |
| 在 Windows 电脑使用星罗 | [Windows 版](../windows/README.md) |
| 从当前页放映，找回页码和翻页按钮 | [WPS 联动](../wps-addin/README.md) · [按钮与页码状态](../wps-addin/README.md#按钮与页码状态) |
| 限时练习、暂停和重置 | [课堂计时器](SETTINGS_DESIGN.md#课堂计时器) |
| 调整掌擦或轻点关闭画笔面板的灵敏度 | [开发者选项](SETTINGS_DESIGN.md#开发者选项) |
| 调整工具栏、白板和主题 | [设置指南](SETTINGS_DESIGN.md) · [深色模式](DARK_MODE.md) |
| 在 GNOME Wayland 上使用原生入口 | [安装和更新扩展](../compat/gnome-extension/README.md) |
| 排查没有笔迹、无法点按或启动失败 | [先收集诊断信息](../README.classroom.md#排查与反馈) · [已知问题](ISSUES.md) · [验证范围](TEST_ENVIRONMENT.md) |
| 在特定的旧款 ARM64 教室恢复原版 | [旧版 U 盘工具](../tools/usb-kit/README.md)仅适用于该文档指定的包和环境 |

**板书留存。** 退出白板前保存板书，开始或结束 WPS 联动放映前保存课件批注。翻页缓存供当堂使用，不会把笔迹写回课件。需要复查 RC1 翻回旧页后笔迹消失的情况，可参考[页缓存修复记录](ISSUES.md#s05--页缓存静默丢失与容量差异)。

## 开发与维护

| 任务 | 参考 |
| --- | --- |
| 提交问题或补丁 | [贡献指南](../CONTRIBUTING.md) · [协作约定](../AGENTS.md) · [私密报告安全问题](../SECURITY.md) |
| 定位代码与评估改动 | [项目结构](PROJECT_ANALYSIS.md) · [重构计划](REFACTOR_PLAN.md) · [功能待办](../TODO.md) |
| 检查交互与视觉 | [离线渲染与历史预览](assets/preview/README.md) · [图标源文件](../assets/source/README.md) |
| 复现桌面问题 | [测试环境](TEST_ENVIRONMENT.md) · [Wayland 实验环境](../compat/wayland-lab/README.md) · [特定 Xwayland 版本的回补记录](../compat/xwayland-24.1.10/README.md) |
| 构建与核对安装包 | [编译主程序](../README.md#从源码构建) · [发布核对](../CONTRIBUTING.md#发布核对) · [ARM64 构建](releases/ARM64.md) |
| 核对作者、字体与依赖 | [作者与致谢](../NOTICE.md) · [许可证说明](../LICENSES.md) · [许可原文](../LICENSE) |

## 查历史版本

- [发布记录](releases/README.md)按版本查安装包、构建记录和当时的限制。具体包的依赖与哈希只适用于对应文件。
- [专项审计](audit/README.md)保留当时的源码分析、复现条件与验收结论。判断问题是否仍然存在，请对照[问题清单](ISSUES.md)。
- [历史截图](assets/screenshots/README.md)保留旧首页原图及附件地址。当前版界面见[首页预览](../README.md#界面预览)。

不同系统的能力以实际后端和该版本的测试记录为准。查其他版本时，可以在 GitHub 上切换到对应标签，阅读当时随源码提交的文档。
