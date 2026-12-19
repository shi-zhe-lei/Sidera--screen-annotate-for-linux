# 为已有 Release 补充 ARM64 安装包

[发行记录](README.md) · [安装与开始使用](../../README.md#安装与开始使用) · [构建输入](../TEST_ENVIRONMENT.md#打包与构建输入)

**只想安装星罗？** Sidera 3.3 stable.1 已提供 ARM64 的 DEB、RPM 和 Arch 包。请先从[下载表](../../README.md#安装与开始使用)选择适合系统的文件。下文供需要复核或补建 Linux ARM64 DEB 的维护者使用。

## 两条工作流的区别

| 用途 | 触发条件与运行器 | 计划执行的检查 |
| --- | --- | --- |
| [双架构发布](../../.github/workflows/release.yml) | 推送 `v3.3-Electro*` 标签或手动指定已有标签。使用 `ubuntu-22.04` 与 `ubuntu-22.04-arm` | 分架构执行 Rust、X11、Wayland、包内启动和元数据检查 |
| [单独补建 ARM64](../../.github/workflows/release-arm64.yml) | 手动输入 `release_tag` 和 `runner_image`。默认 `ubuntu-22.04-arm`，另可选 `ubuntu-24.04-arm` | 编译测试与示例、核对 DEB、执行包内启动检查并生成元数据。该任务未运行完整的 Rust 和图形协议套件 |

两条工作流都在对应架构的运行器上做检查，并在 `ubuntu:20.04` 容器中用 Rust 1.93.1 编译发行二进制。换用 24.04 运行器不会自动换掉打包容器。工作流只申请仓库读取权限，成功后将文件上传到 Actions 供下载，发布附件需另行核对与上传。

## 运行前先核对标签

> [!WARNING]
> [元数据脚本](../../tools/release_metadata.py)已接受 `v3.3-Electro-stable.1`。补建其他版本前，先比对标签、打包脚本的默认版本与实际包内的 `Version`。

工作流会从标签导出 `SIDERA_VERSION`，但两处 `docker run` 都没有把该变量传入容器。[打包脚本](../../rust/build_deb.sh)将使用自身默认版本。构建其他标签时，容器生成的包名可能与宿主查找的文件名不符。开始补建前，请在所选工具提交中核对这两处，并查看[问题清单](../ISSUES.md)。不要为了绕过失败而移动标签或重命名其他版本的包。

## 来源与版本

- **应用提交**来自指定标签。核对 `rust/src`、`Cargo.toml`、`Cargo.lock`、WPS 加载项与 GNOME 扩展，确保与该标签一致。
- **打包与验证提交**来自运行工作流所选的分支或标签。它提供 `rust/build_deb.sh`、`tools/deb_dependencies.py` 和元数据脚本。保留两份提交号及实际使用的构建脚本，便于日后追溯。
- **版本对照**以 `v3.3-Electro-stable.1` 为例，对应的 DEB 名为 `sidera_3.3-Electro-stable.1_arm64.deb`。旧的 [custom.29 补包](2026-10-24-custom29.md)使用另一套标签格式和构建环境。

## 构建与核对

1. 在选定的工具提交上确认标签校验与版本传递已一致。运行 `Build ARM64 release asset`，选择已有的完整标签及原生 ARM64 运行器。
2. 核对 `uname -m` 为 `aarch64`，`dpkg --print-architecture` 为 `arm64`。检查本次锁定依赖编译记录，并核对容器输出路径与 DEB 版本。
3. 查看解包后的 `/usr/bin/sidera` 与本次编译产物的比较结果、APT 模拟安装和隔离启动报告。`MAX_GLIBC=2.31` 是对 ELF 所需最高 GLIBC 符号版本的上限。实际安装还要满足包中声明的依赖。
4. 下载成功任务的 `sidera-arm64-<标签>` 构建产物。在同一目录核对 DEB、`BUILDINFO-arm64.md`、`BUILD-SCRIPTS-arm64.tar.gz`、`STARTUP-TESTS-arm64.txt` 和 `SHA256SUMS-arm64`。当前工作流配置的留存期为 30 天。
5. 核对来源、哈希和测试范围后，只向对应版本补充附件。上传后重新下载并比较哈希，单独说明原有 amd64 包与新 ARM64 包的实际依赖。

## 下载后的验证

在 Debian 或 Ubuntu 目标机上，将要检查的 **一份** ARM64 DEB 放在独立目录。在该目录运行下列只读检查。若目录里有同一次构建的完整校验清单和配套文件，也会检查清单。

```sh
(
  set -eu
  set -- ./sidera_*_arm64.deb
  [ "$#" -eq 1 ] && [ -f "$1" ] || { echo "请只保留一份 ARM64 DEB" >&2; exit 1; }
  dpkg --print-architecture
  getconf GNU_LIBC_VERSION
  dpkg-deb -f "$1" Package Architecture Version Depends
  sha256sum "$1"
  if [ -f SHA256SUMS-arm64 ]; then
    sha256sum --check SHA256SUMS-arm64
  fi
)
```

若发布页仅提供 DEB，请把实际哈希与该版本发布来源公布的值逐字比对。3.3 stable.1 的两个 DEB 校验值见[安装说明](../../README.md#安装与开始使用)。架构或依赖不符时，请重新选择匹配的包，不要强制安装或替换系统 libc。

原生编译、APT 模拟与启动检查只覆盖对应运行器。飞腾设备、麒麟系统、GNOME 扩展、触摸屏和 WPS 演示仍需按[目标机验收矩阵](../TEST_ENVIRONMENT.md#人工验收矩阵)分别记录。
