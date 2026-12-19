## 动机

<!-- 简要说明谁遇到了什么问题，可关联 Issue。目标分支选择 main。 -->

## 改动

<!-- 按功能说明改动前后的操作和关键实现。涉及配置、协议或安装包时，说明升级与恢复方式。 -->

## 验证

<!-- 列出实际命令、环境、结果和未覆盖的原因。分开记录本地验证、当前提交的 Actions 和待实机确认项。可删去不适用的项目。 -->

- [ ] 在 `rust/` 运行 `cargo test --locked`
- [ ] 文档、路径或截图有改动时，在仓库根目录运行 `python3 tools/check_markdown.py`
- [ ] 界面有改动时，在 `rust/` 运行 `cargo run --locked --example render_ui -- /tmp/sidera-preview`，附预览图或核对说明
- [ ] 涉及构建或发布时，用仓库脚本构建 amd64 和 aarch64，核对版本、架构和依赖
- [ ] 涉及安装时，记录安装后的版本和验证结果

## 影响面

- [ ] X11 / XWayland
- [ ] Wayland / GNOME 原生扩展
- [ ] Windows
- [ ] WPS 联动
- [ ] 打包 / 发布
- [ ] 文档 / 示例

<!-- 说明勾选平台的变化与已知限制。更新分支后核对最新提交的 CI 结果，合并使用 Squash and merge。 -->
