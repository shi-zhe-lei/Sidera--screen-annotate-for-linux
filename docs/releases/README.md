# 发行记录与构建核对

[下载与安装](../../README.md#安装与开始使用) · [更新记录](../../CHANGELOG.md) · [测试与验收](../TEST_ENVIRONMENT.md) · [历史审查](../audit/README.md)

选安装包时，先看 [README 的系统与架构表](../../README.md#安装与开始使用)。要查某次发行到底包含哪些文件，请打开[Sidera 发布页](https://github.com/offduckling4825/Sidera-annotation/releases)，按完整标签核对附件。仓库中只为部分版本单独保存了发布说明。

## 3.3 Electro stable.1

[发行页](https://github.com/offduckling4825/Sidera-annotation/releases/tag/v3.3-Electro-stable.1) · [安装包和 DEB 校验值](../../README.md#安装与开始使用) · [Windows ZIP 校验值](../../windows/README.md#当前状态) · [功能变化](../../CHANGELOG.md)

2026-12-19 发布的 `v3.3-Electro-stable.1` 指向 [`2e7e24c`](https://github.com/offduckling4825/Sidera-annotation/commit/2e7e24c204e7622d961d3e7b1a2fa1be11707a9e)。附件包括 Linux 双架构各三种格式，以及 Windows x64 的 ZIP。核对文件时留意下表中的标点和架构名。

| 来源 | 版本或文件名示例 |
| --- | --- |
| Cargo | `3.3.0-Electro-stable.1` |
| DEB | `sidera_3.3-Electro-stable.1_arm64.deb` |
| RPM | `sidera-3.3-Electro.stable.1.aarch64.rpm` |
| Arch | `sidera-3.3_electro_stable.1-1-aarch64.pkg.tar.zst` |
| Windows | `sidera-windows-x64.zip`，不同标签下文件名相同 |

## 维护者核对入口

| 要核对的内容 | 查阅位置 |
| --- | --- |
| 发行标签、Cargo 版本、DEB 文件名 | [版本记录](../../CHANGELOG.md)、[Rust 清单](../../rust/Cargo.toml)、[DEB 打包脚本](../../rust/build_deb.sh) |
| 原生双架构构建和 ARM64 补包 | [两条工作流的区别与已知限制](ARM64.md) |
| 本地交叉构建、实际依赖和测试报告 | [打包与构建输入](../TEST_ENVIRONMENT.md#打包与构建输入) |
| Windows x64 产物及实机验证 | [Windows 工作区](../../windows/README.md) |

需要回退到 [3.3 首个正式版](https://github.com/offduckling4825/Sidera-annotation/releases/tag/v3.3-Electro-stable)时，按该标签重新核对文件名与校验值。

## 历史版本

下面按日期倒序排列。安装命令、测试数字和校验值只对应记录中的构建。早期课堂定制包由贡献者单独发布。核对时请使用对应的构建记录和校验清单。

| 日期 | 版本 | 查阅重点 |
| --- | --- | --- |
| 2026-11-13 | [3.2-Electro.rc.7](2026-11-13-3.2-Electro-rc.7.md) | 坐标系、圆锥曲线、套索和 WPS 缩略图 |
| 2026-11-11 | [3.2-Electro.rc.5](2026-11-11-3.2-Electro-rc.5.md) | 多窗口放映、UKUI 和希沃白板避让 |
| 2026-11-10 | [3.2-Electro.rc.4](2026-11-10-3.2-Electro-rc.4.md) | 设置窗口清晰度、Ctrl+P 和笔宽 |
| 2026-11-08 | [3.2-Electro-rc.2](2026-11-08-3.2-Electro-rc.2.md) | 工具栏、绘图档位和 Windows 同步修复 |
| 2026-10-25 | [custom.35](2026-10-25-custom35.md) | 小屏幕布局、虚拟机反馈和离线工具 |
| 2026-10-25 | [custom.34](2026-10-25-custom34.md) | 深色模式与两种架构的原生构建 |
| 2026-10-24 | [custom.29](2026-10-24-custom29.md) | 课堂定制版首发与次日 ARM64 补包 |
