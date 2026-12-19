# 应用图标源文件

[`sidera-artwork.png`](sidera-artwork.png) 是从原 SVG 中保留的 512 × 512 位图。导出时沿原边框生成透明圆角和抗锯齿边缘，保持各平台的图案与留白一致。

[启动画面](../../rust/src/splash_paint.rs)用应用标志和字标居中排版，背景图案取自[工具栏图标](../../rust/src/ui_icons.rs)。核对新版布局可直接生成[明暗两套预览](../../docs/assets/preview/README.md#生成当前代码的预览)。

## 重新导出

需要 Python 3 和 Pillow。在仓库根目录运行以下命令会覆盖表中的四个文件。只更新界面预览时，无需运行图标脚本。

```sh
python3 tools/refresh_icon.py
```

| 文件 | 用途 |
| --- | --- |
| [sidera.png](../../sidera.png) | 256 × 256，应用内标志和首页图标 |
| [sidera.svg](../../sidera.svg) | 512 × 512，内嵌带透明通道的 PNG |
| [sidera.ico](../../windows/assets/sidera.ico) | Windows 多尺寸图标，16 至 256 像素 |
| [sidera-icon.png](../../docs/assets/screenshots/sidera-icon.png) | 88 × 88，文档独立图标 |

要调整轮廓，请修改[导出脚本](../../tools/refresh_icon.py)的遮罩和边距，再检查深浅背景下的透明边缘、Windows 小图标与[启动页渲染](../../docs/assets/preview/README.md)。图标来源见[作者与致谢](../../NOTICE.md)。
