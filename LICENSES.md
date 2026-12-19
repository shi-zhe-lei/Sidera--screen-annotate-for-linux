# 许可证说明

## 主项目：GNU GPL v3

[Sidera · 星罗](https://github.com/offduckling4825/Sidera-annotation) 的版权声明为 **Copyright (C) 2026 Carl_Jin**。作者及贡献者见 [NOTICE.md](NOTICE.md)。

仓库 [LICENSE](LICENSE) 开头使用「GPL 第 3 版或以后版本」声明。[Rust 主程序](rust/Cargo.toml)和 [Windows 包](windows/Cargo.toml)的 Cargo 元数据均写作 `GPL-3.0-only`。这里如实列出两处表述，原始授权文本保持不变。

分发时请保留版权与许可声明，并按适用的 GPL 条款提供相应源代码。核对源码时，请使用与安装包对应的标签、提交和构建说明。许可全文见 [LICENSE](LICENSE) 与 [GNU GPL v3 官方文本](https://www.gnu.org/licenses/gpl-3.0.html)。

## MIT 与其他第三方许可

依赖项和素材各有自己的许可。检查某个版本时，请以实际打包内容和对应源码为准。

| 组成 | 核对位置 |
| --- | --- |
| Rust 依赖 | [主程序锁文件](rust/Cargo.lock)和 [Windows 锁文件](windows/Cargo.lock)记录解析的版本。核对 X11 光标相关依赖时，同时查阅 [Rust 清单](rust/Cargo.toml)中 `x11rb` 启用的功能。具体授权查看相应版本 crate 的许可证文件。 |
| 中文字体 | 仓库中的 Noto Sans CJK SC 附 [SIL Open Font License 1.1](rust/assets/fonts/LICENSE-OFL.txt)。[DEB 脚本](rust/build_deb.sh)在打包字体时一并安装许可文件。Windows ZIP 内的字体和许可文件位于 `fonts/`。 |
| Wayland 协议 | [协议 XML](protocols/) 的版权及许可段落 |
| Xwayland 回补 | [来源、适用版本与补丁说明](compat/xwayland-24.1.10/README.md) |
| 图标和预览 | [原始图标与导出方式](assets/source/README.md) · [界面预览来源](docs/assets/preview/README.md) |

部分历史发行包随附 `THIRD_PARTY_NOTICES.md`。请检查所选发行页的附件和包内文件，不能假定每个版本都提供同名附件。新增第三方代码或素材时，请同时记录来源、版本和许可。
