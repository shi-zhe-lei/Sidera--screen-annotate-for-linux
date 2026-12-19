# 参与 Sidera

欢迎分享课堂使用经验，提交问题、文档、翻译和代码改进。项目的 Linux 主程序使用 Rust，Windows 版复用核心逻辑，旧 C++ 实现独立维护。改动前可以先读[代码结构](docs/PROJECT_ANALYSIS.md)和[已知问题](docs/ISSUES.md)。

## 在哪里贡献

- 使用 [Sidera Issues](https://github.com/offduckling4825/Sidera-annotation/issues) 反馈故障或建议。涉及权限、漏洞或敏感数据时，请按[安全政策](SECURITY.md)私密报告。
- 从 `main` 创建范围明确的短分支，向 [Sidera 项目](https://github.com/offduckling4825/Sidera-annotation)的 `main` 提交 PR。分支命名与合并方式见[协作约定](AGENTS.md)。
- 改动平台相关代码时，注明影响哪些实现。共享核心通过测试后，仍需区分 X11、Wayland、Windows 与旧 C++ 版的实际表现。

## 有用的问题反馈

提交时可选用[故障报告模板](.github/ISSUE_TEMPLATE/bug_report.md)或[功能建议模板](.github/ISSUE_TEMPLATE/feature_request.md)。请描述期望结果、实际结果和最短复现步骤。回归问题尽量附最后一个可用版本。

1. 在「设置 → 关于」记录版本。注明下载的安装包、架构、启动入口，或自行构建时使用的提交号。
2. 记录操作系统、实际后端、桌面版本、显示缩放、多屏与输入设备。Linux 还请注明 X11 或 Wayland 会话。若画面异常，补充显卡驱动、渲染后端和「设置 → 常规 → 渲染兼容模式」的状态。切换这个开关后需重启星罗再复测。
3. WPS 相关问题请附演示版本、联动状态、是否放映和窗口数量。翻页问题请附页面顺序、「设置 → 常规 → 页面预览缓存」开关状态和前后缓存页数。
4. 只提交脱敏后的必要片段。请移除课件、学生信息、令牌、个人路径和无关窗口。日志位置见[教室部署指南](README.classroom.md#排查与反馈)。

Debian 系统可用 `dpkg-query -W sidera` 核对安装版本，`dpkg --print-architecture` 核对系统架构，`getconf GNU_LIBC_VERSION` 查看系统库。

## 开发与构建

在 Linux 上准备 Git、Rustup、C 编译工具和各测试所需的依赖。[工具链文件](rust/rust-toolchain.toml)指定 Rust 1.93.1。以下命令从项目仓库获取源码，命令结束后仍在仓库根目录。

```sh
git clone https://github.com/offduckling4825/Sidera-annotation.git
cd Sidera-annotation
(cd rust && cargo build --release --locked)
(cd rust && cargo test --locked)
```

程序输出到 `rust/target/release/sidera`。Windows 请使用[独立构建流程](windows/README.md)。准备提交改动时，从最新 `main` 创建短分支，例如 `git switch -c docs/classroom-guide`。通过个人复刻仓库贡献的开发者，请将分支推到自己的仓库再提交 PR。

### 按改动选择验证

下表命令从仓库根目录执行。隔离环境要求、工具依赖和实机验收步骤见[测试与验收指南](docs/TEST_ENVIRONMENT.md)。

| 变更 | 建议检查 |
| --- | --- |
| Markdown、链接、截图 | `python3 tools/check_markdown.py`，另看[文档维护](#文档维护) |
| Rust 编译 | `(cd rust && cargo check --tests --examples --locked)`，这一步仅编译 |
| Rust 隔离回归 | `python3 tools/test_rust.py`。分别追加 `--x11`、`--wayland` 检查图形协议 |
| 桌面界面 | `(cd rust && cargo run --locked --example render_ui -- /tmp/sidera-preview)`，另见[主题预览](docs/assets/preview/README.md) |
| WPS 加载项 | `python3 wps-addin/tests/test_install.py` 和 `node --test wps-addin/tests/bridge.test.cjs wps-addin/tests/state-sync.test.cjs` |
| GNOME 扩展 | `node --test compat/gnome-extension/tests/*.test.mjs`，再核对目标 Shell 版本 |
| C++ 旧版 | `make -C cpp test` 和 `python3 cpp/tests/test_core_state.py` |
| 旧版 U 盘工具 | `python3 tools/usb-kit/test_usb_kit.py`，核对保留原版和恢复流程 |
| DEB 打包 | `python3 rust/tests/test_build_deb.py`，再核对实际产物 |

### 打包与系统兼容性

- 在 `rust/` 运行 [build_amd64.sh](rust/build_amd64.sh) 或 [build_aarch64.sh](rust/build_aarch64.sh) 构建 DEB、RPM 和 Arch 包。需另备 sysroot、bubblewrap 和打包工具，详见[构建输入](docs/TEST_ENVIRONMENT.md#打包与构建输入)。
- [Rust DEB 脚本](rust/build_deb.sh)优先选择 `target/container-<架构>/<目标三元组>/release/sidera`，其次检查不带三元组的容器目录，最后才使用 `target/release/sidera`。检查旧目录，防止打入同架构的旧文件。
- Rust 和 C++ 的 DEB 脚本都调用[依赖检查](tools/deb_dependencies.py)。如打包日志提示使用固定依赖，需另行确认实际 ELF 架构、动态依赖及最高 GLIBC 符号版本。请勿通过调低依赖声明绕过兼容性问题。
- 交叉编译与原生构建所需材料不同。补建已发布版本前先核对[ARM64 发布说明](docs/releases/ARM64.md)。

## 文档维护

[文档目录](docs/README.md)按使用场景组织入口。更新时尽量让变化频繁的信息只在一处维护。

| 如果改了 | 请同步核对 |
| --- | --- |
| 安装包或版本 | [首页安装表](README.md#安装与开始使用)、[更新记录](CHANGELOG.md)、[发布记录](docs/releases/README.md)和打包脚本。按对应标签核对文件名、架构、校验值与依赖。 |
| 界面、按钮或设置默认值 | [课堂指南](README.classroom.md)、[设置说明](docs/SETTINGS_DESIGN.md)与截图。新图按版本放入 `docs/assets/readme/`，保留[历史图库](docs/assets/screenshots/README.md)和原链接。 |
| 平台能力、协议或已知问题 | 更新相关组件 README、复现步骤和[测试范围](docs/TEST_ENVIRONMENT.md)。历史报告保留当时结论，用范围说明或链接指向后续进展。 |
| 标题、路径或目录 | 更新所有入站链接与[文档目录](docs/README.md)，检查 Markdown 的标题锚点和相对路径。 |

`python3 tools/check_markdown.py` 检查本地链接、图片和标题锚点。外部链接、包内容与实际界面需要分别核对。静态样张请注明模拟状态，避免将渲染检查写成实机验收。

## 提交约定

按[协作约定](AGENTS.md)使用 Conventional Commits。标题概括改动，空一行后按改动原因、主要改动、验证结果分段写中文正文。涉及迁移、风险或尚未验证的环境时单独说明。每个提交只解决一件事，保留作者署名与适用许可。请勿提交构建产物、系统镜像、个人配置、原始日志或密钥。

参照 [PR 模板](.github/pull_request_template.md)用 Markdown 分节写明动机、行为变化、验证结果与平台影响。列出实际运行的命令、测试环境和结果，注明尚未验证的场景。界面改动附渲染图或核对说明。修改设置格式、加载项或扩展时，补充升级与恢复方法。[常规 CI](.github/workflows/ci.yml)在推送到 `main` 和向 `main` 提交 PR 时触发。通过检查后再合并。

## 发布核对

[双架构工作流](.github/workflows/release.yml)监听 `v3.3-Electro*` 标签，也可手动指定已有标签。[ARM64 补包工作流](.github/workflows/release-arm64.yml)由维护者手动触发。工作流构建的 DEB 和报告需单独核对后发布。

> [!WARNING]
> [元数据脚本](tools/release_metadata.py)已接受 3.3 系列标签。两个工作流在宿主设置的 `SIDERA_VERSION` 没有显式传入打包容器，重建旧标签时需核对包内版本。详见[问题 S27](docs/ISSUES.md#s27--ci文档与元数据)和[复核步骤](docs/releases/ARM64.md)。

发布前比对标签、源码提交、实际包内程序、包版本、架构、系统库要求、扩展和加载项。逐项核对源码入口、适用许可、测试报告及下载文件的 SHA-256。候选版应明确标出适用范围和待验证平台，保留已发布标签的原有指向。
