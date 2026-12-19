#!/bin/bash
# ============================================================
# Rust 版 Sidera — amd64 (x86_64) 编译 + 打包（一步到位）
#
#   ./build_amd64.sh            编译 + 打包 DEB/RPM/Arch
#   ./build_amd64.sh --no-pkg   只编译，不打包
#
# 依赖：
#   - bwrap + rustup 工具链 stable-x86_64-unknown-linux-gnu + 仓库根 amd64-sysroot/
#   - 打包工具：dpkg-deb / rpmbuild / bsdtar+zstd+fakeroot
#
# 产物：
#   target/container-amd64/release/sidera（低 glibc 二进制）
#   <repo>/rust/dist/sidera_3.3-Electro-stable.1_amd64.deb
#   rust/dist/sidera-3.3-Electro.stable.1.x86_64.rpm
#   rust/dist/sidera-3.3_electro_stable.1-1-x86_64.pkg.tar.zst
# ============================================================
set -e

HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$HERE"
TOOLCHAIN="${SIDERA_RUST_TOOLCHAIN:-1.93.1}"
HOST_TRIPLE=x86_64-unknown-linux-gnu
REPO="$(cd "$HERE/.." && pwd)"
if [ -n "${RUSTUP_HOME:-}" ]; then
  RUSTUP_HOME_EFFECTIVE="$RUSTUP_HOME"
elif [ -d "$REPO/.toolchains/rustup/toolchains/$TOOLCHAIN-$HOST_TRIPLE" ]; then
  RUSTUP_HOME_EFFECTIVE="$REPO/.toolchains/rustup"
elif [ -d "$HOME/.rustup/toolchains/$TOOLCHAIN-$HOST_TRIPLE" ]; then
  RUSTUP_HOME_EFFECTIVE="$HOME/.rustup"
else
  RUSTUP_HOME_EFFECTIVE="$HOME/.rustup"
fi

NO_PKG=0
if [ "$1" = "--no-pkg" ] || [ "$1" = "--no-deb" ]; then
  NO_PKG=1
fi

# ---------- 依赖检查 ----------
miss=0
command -v bwrap >/dev/null 2>&1 || { echo "缺少 bwrap"; miss=1; }
if [ ! -d "$RUSTUP_HOME_EFFECTIVE/toolchains/$TOOLCHAIN-$HOST_TRIPLE" ]; then
  echo "缺少 Rust 工具链 $TOOLCHAIN-$HOST_TRIPLE（RUSTUP_HOME=$RUSTUP_HOME_EFFECTIVE）"
  echo "  rustup toolchain install $TOOLCHAIN-$HOST_TRIPLE --profile minimal"
  miss=1
fi
if [ ! -d "$HERE/../amd64-sysroot" ]; then
  echo "缺少 $HERE/../amd64-sysroot"
  miss=1
fi
if [ "$miss" -ne 0 ]; then
  echo "依赖不满足，退出。"
  exit 1
fi

# ---------- 编译 ----------
echo "==> 编译 amd64（容器方式）..."
./build_container.sh amd64

# ---------- 打包（从容器编译好的二进制，主机打包）----------
if [ "$NO_PKG" -eq 0 ]; then
  DEB_FALLBACK_DEPENDS="libc6 (>= 2.30), libgcc-s1, python3"
  echo "==> 打包 amd64：DEB..."
  # build_deb.sh 内部已能自动回退依赖；这里再显式重试一次，兼容旧版脚本。
  if ! ./build_deb.sh amd64; then
    echo "==> DEB 打包失败，改用固定运行依赖重试..."
    if ! SIDERA_DEB_DEPENDS="$DEB_FALLBACK_DEPENDS" ./build_deb.sh amd64; then
      echo "错误: DEB 打包失败，已中止。" >&2
      echo "      不继续打包 RPM/Arch，避免留下“只有其他格式更新”的半新产物。" >&2
      exit 1
    fi
  fi
  echo "==> 打包 amd64：RPM..."
  ./build_rpm.sh amd64
  echo "==> 打包 amd64：Arch..."
  ./build_arch.sh amd64

  echo ""
  echo "========== 产物 =========="
  for f in "dist/sidera_3.3-Electro-stable.1_amd64.deb" \
           dist/sidera-3.3-Electro.stable.1.x86_64.rpm \
           dist/sidera-3.3_electro_stable.1-1-x86_64.pkg.tar.zst; do
    [ -f "$f" ] && ls -lh "$f"
  done
else
  echo "==> 已跳过打包（--no-pkg）"
fi

echo "==> 完成。"
