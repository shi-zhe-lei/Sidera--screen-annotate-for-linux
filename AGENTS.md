# 项目协作约定

## 分支与合并

- `main` 是唯一长期分支，任何时刻都应可发布。
- 不直接在 `main` 上提交。每个改动从 `main` 新建短分支：
  - `feat/<slug>` 新功能
  - `fix/<slug>` 缺陷修复
  - `perf/<slug>` 性能
  - `docs/<slug>` 文档
  - `chore/<slug>` 构建、CI、依赖与杂务
  - `sync/upstream-YYYYMMDD` 供派生仓库同步主线
- 所有改动一律通过 Pull Request 合并，包括维护者本人。PR 的目标分支只能是 `main`。
- 合并使用 Squash and merge，保持 `main` 线性历史；合并后删除源分支。
- 不保留 `custom`、`pr8-core` 等长期或临时分支。派生仓库同步主线时仍走 `sync/` 分支的 PR，不直接推送到 `main`。
- 发布只在 `main` 上打 tag，由 CI 构建；安装包不提交进仓库。

## PR 要求

- 标题使用 Conventional Commits 前缀。按 [PR 模板](.github/pull_request_template.md)用中文 Markdown 写明动机、分组改动、验证和影响面，区分本地检查、CI 结果与待实机验证的场景。
- 必须等 CI 全绿再合并；界面改动附渲染截图或说明。
- 单人维护时 GitHub 不允许自我批准，评审以 CI 和 PR 模板里的自查清单为准。

## 提交

- 使用 Conventional Commits：`feat`、`fix`、`perf`、`refactor`、`docs`、`chore`、`build`、`release`。
- 标题用一行概括改动，空一行后按改动原因、主要改动、验证结果分段写中文正文。列出实际检查与结果，说明未验证的范围和原因。涉及兼容性、迁移或风险时另列。一个提交只做一件事，不混入无关格式化、版本号或打包产物。
- 版本号只在发布 PR 中统一修改（Cargo、打包脚本、README、CI、CHANGELOG 保持一致）。

## 教室触屏界面

- 以教师站在屏幕前用手指操作为主要场景。按钮应有清晰可见的边界和足够的触控面积。
- 改进样式时优先保留教师熟悉的左右位置、按钮顺序和常用手势。
- 设置界面继续沿用现有 tiny-skia 手绘路径。若要引入 Slint 等新依赖，需单独评估，不得提高运行时依赖基线（libc6 + libgcc-s1）。
- 所有界面、通知和界面预览只用已确认的网名或团队名署名，不显示真实姓名及其拼音。没有公开网名时使用职责或团队名称。当前项目作者署名 Carl_Jin，贡献者署名 Gary_6Stones，教程与体验顾问署名 ofkuyu。

## 编译、测试与安装

- 提交前至少运行 `cd rust && cargo test --locked`；改动涉及构建或发布时，用仓库脚本构建 amd64 与 aarch64。
- 界面改动用 `cargo run --example render_ui -- <目录>` 核对渲染，不靠肉眼在桌面上反复试。
- 优先增量编译，只构建本次需要的目标。已有安装包与当前源码、目标架构和构建配置一致时，直接复用。
- 验证聚焦本次改动，避免重复打包和全量重测。常规安装确认一次安装结果和版本即可，出现异常时再针对性排查。

文档入口见[文档目录](docs/README.md)。需要核对版本、链接、预览或历史记录时，可参阅[文档维护说明](CONTRIBUTING.md#文档维护)。
