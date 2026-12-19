Name:           sidera
Version:        3.3
# RPM 的 Version/Release 字段用 '-' 分隔，故用 '.' 表示版本里的 '-'。
Release:        Electro.stable.1
Summary:        Linux 屏幕批注与教学演示工具（Rust，X11/Wayland，WPS 联动）

License:        GPL-3.0-only
URL:            https://github.com/offduckling4825/Sidera--screen-annotate-for-linux
Source0:        sidera-files.tar.gz

# 只重新打包已编译好的二进制，不做任何编译/调试符号处理
%global debug_package %{nil}
%global __os_install_post %{nil}

Requires:       glibc >= 2.30
Requires:       libgcc
Recommends:     python3
Recommends:     vulkan-loader
Recommends:     libglvnd-egl

%description
Sidera 星罗 —— 面向 Linux 教室与演示的屏幕批注工具，纯 Rust 实现，
支持 X11 与 Wayland（wlr-layer-shell），点击穿透、手背/多指橡皮、白板，
并与 WPS 演示联动（本地 HTTP 桥 127.0.0.1:16666 + JS 加载项）。

%prep

%install
mkdir -p %{buildroot}
tar xf %{SOURCE0} -C %{buildroot}

%files
/usr/bin/sidera
/usr/bin/sidera-wps-addin-install
/usr/bin/sidera-wps-addin-cleanup
/usr/bin/sidera-gnome-install
/usr/share/sidera
/usr/share/applications/sidera.desktop
/usr/share/applications/sidera-compat.desktop
/usr/share/applications/sidera-gnome.desktop
/usr/share/icons/hicolor/scalable/apps/sidera.svg
/usr/share/icons/hicolor/256x256/apps/sidera.png
/usr/share/pixmaps/sidera.svg
/usr/share/pixmaps/sidera.png
/usr/share/pixmaps/sidera-*.png
/usr/lib/systemd/user/sidera-blocker.service
/usr/lib/udev/rules.d/70-sidera-uinput.rules
/usr/lib/udev/rules.d/70-sidera-input.rules
/etc/modules-load.d/sidera-uinput.conf
/usr/share/licenses/sidera/LICENSE
/usr/share/doc/sidera/README.classroom.md

%post
modprobe uinput 2>/dev/null || :
udevadm control --reload-rules 2>/dev/null || :
udevadm trigger --subsystem-match=input 2>/dev/null || :
# 清理旧版 WPS 加载项登记/授权；失败不阻断安装，应用启动时还会再清理一次。
for home in /root /home/*; do
  [ -d "$home" ] || continue
  [ -x /usr/bin/sidera-wps-addin-cleanup ] || continue
  HOME="$home" /usr/bin/sidera-wps-addin-cleanup >/dev/null 2>&1 || :
done
gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor 2>/dev/null || :
update-desktop-database -q /usr/share/applications 2>/dev/null || :
/usr/bin/sidera --desktop-shortcut install || :

%preun
if [ "${1:-1}" -eq 0 ]; then
  /usr/bin/sidera --desktop-shortcut remove || :
fi
if [ "${1:-1}" -eq 0 ] && [ -x /usr/bin/sidera-wps-addin-cleanup ]; then
  for home in /root /home/*; do
    [ -d "$home" ] || continue
    HOME="$home" /usr/bin/sidera-wps-addin-cleanup --remove-current >/dev/null 2>&1 || :
  done
fi

%postun
udevadm control --reload-rules 2>/dev/null || :

%changelog
* Sat Dec 19 2026 Carl_Jin <user@localhost> - 3.3-5
- 3.3-Electro-stable.1：合并课堂计时器，修复 Wayland 触控/GPU/WPS 前台与 4K 回归。

* Sat Dec 12 2026 Carl_Jin <user@localhost> - 3.3-4
- 3.3-Electro-stable：新增 Sapientia 白板窗口类避让，版本转为稳定版。

* Fri Dec 11 2026 Carl_Jin <user@localhost> - 3.3-3
- 3.3-Electro-rc.3：兼容模式默认关闭、OpenGL 优先、Vulkan/OpenGL 切换与 GPU 合成。

* Thu Dec 10 2026 Carl_Jin <user@localhost> - 3.3-2
- 3.3-Electro-rc.2：可选 wgpu 渲染、Wayland 分数缩放修复与渲染延迟优化。

* Tue Dec 08 2026 Carl_Jin <user@localhost> - 3.3-1
- 3.3-Electro-rc.1：翻页立即开合、页面预览镜像与点击跳页、实验性页面缓存。

* Sat Nov 28 2026 Carl_Jin <user@localhost> - 3.3-1
- 触屏工具栏重做，新增白板页面预览与长页面连续滚动。

* Sat Nov 07 2026 Carl_Jin <user@localhost> - 3.2-1
- Rust 版（Electro rc）
