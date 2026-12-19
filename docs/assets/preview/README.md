# 历史界面渲染与预览工具

[当前课堂预览](../../../README.md#界面预览) · [旧首页与实机截图](../screenshots/README.md) · [文档目录](../../README.md)

本目录保留历次界面设计的静态样张，可用于对照布局变化。按钮位置、图标、署名和默认值以所查版本的程序为准。[3.3 正式版图库](../readme/3.3-stable/)收录了课件、白板、设置和工具栏的预览。[后续界面示例](../readme/3.3-main/)包括白板「背景色」按钮和[工具栏启动位置](../readme/3.3-main/toolbar-startup-position.png)。[RC1 图库](../readme/3.3-rc1/)保留用于对照。

## 生成当前代码的预览

以下命令从仓库根目录开始，在独立的临时目录中输出 PNG，不会覆盖本目录的旧图。

```sh
cd rust
preview=$(mktemp -d)
cargo run --locked --example render_ui -- "$preview/ui"
cargo run --locked --example render_themes -- "$preview/themes" --compact
printf '%s\n' "$preview"
```

- [render_ui](../../../rust/examples/render_ui.rs) 展示启动状态、拖动反馈、工具栏、选页和设置。缺少中文字形时，可在输出路径后再传一个实际存在的字体文件路径。
- [render_themes](../../../rust/examples/render_themes.rs) 的 `--compact` 用于快速检查配色。改用 `--settings` 检查多种窗口尺寸，省略选项生成完整主题样张。
- 预览程序使用模拟的课件状态，不启动桌面后端。首页另用了示例课件和笔迹，以上命令生成的是内置场景。触控、放映、性能和缩放仍需按[测试环境](../../TEST_ENVIRONMENT.md)实际验证。

### 核对拖拽和署名

- [左右工具栏的拖拽反馈](../readme/3.3-stable/drag-feedback.png)展示常态、按住、拖动和松开。检查上下短横条是否同时高亮，松手后工具栏是否停在拖动后的位置。
- [浅色启动页](startup-light.png)和[深色启动页](startup-dark.png)展示等待 WPS 演示时的状态。图标与 Sidera 字标居中，底部左侧显示版本号，右侧显示署名。窄屏只显示项目作者，完整分工见[关于页](../../SETTINGS_DESIGN.md)。

- [清空后的恢复按钮](classroom-restore-transition.png)展示合并与分开时的中间帧。[白板工具](whiteboard-tools.png)对照空白页和有图形的页面。核对两端拖动条时还要切换白板和绿板。
- [放映上一步](classroom-previous-step.png)对照放映起点与已有动画步的状态。请在 WPS 中另行核对返回行为。

## 历史样张

| 场景 | 图片 |
| --- | --- |
| 课堂与色板 | [浅色](classroom.png) · [深色](classroom-dark.png) |
| 工具栏 | [按钮状态与收起](toolbar-dark.png) · [启动时展开](startup-reveal.png) |
| 设置 | [常规尺寸](settings.png) · [小屏深色](settings-small-dark.png) · [窄屏](settings-small-narrow.png) |
| 启动与主题 | [启动页](startup.png) · [3.3 原版插画](../readme/3.3-stable/startup.png) · [深色主题组合](themes-dark.png) |
| 选页 | [页码拨轮](page-wheel.png) |

浅色课堂图展示「开始放映」，深色图展示 Esc。不能只凭 Esc 判断联动状态，详见[按钮与页码状态](../../../wps-addin/README.md#按钮与页码状态)。课件背景随示例变化，白板底色由用户独立选择。
