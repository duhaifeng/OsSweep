# OsSweep

[English](README.md) | [简体中文](README.zh-CN.md)

面向 macOS 和 Linux 的轻量清理工具。先扫描，再预览找到的内容，确认后才清理。界面也按这个顺序来：先看磁盘空间，再核对每一项的路径和体积，最后把勾选的内容移到废纸篓。

当前版本使用纯 Rust 实现：

- `sweep-core`：扫盘、体积统计、平台规则、安全清理
- `sweep-gui`：egui 原生界面，无 WebView

不带参数时，`ossweep` 打开图形界面。同一个程序也可以在终端里扫描，或分析某个应用。

界面首次启动时跟随系统语言，目前支持英文和简体中文。OsSweep 图标右侧的国旗按钮显示当前语言，点击即可切换，选择会被记住。`--lang en` 或 `--lang zh-Hans` 可以覆盖当次运行的语言。

## 功能

- 磁盘可用空间总览
- 系统缓存、日志
- Xcode / 模拟器等开发者缓存
- npm、Cargo、pnpm、用户级 `.cache` 等包管理缓存
- 删除前预览路径和体积
- 所有清理项都先移到废纸篓，可随时恢复
- 应用卸载：列出已安装应用（显示应用图标，可按名称或大小排序），分析本体和 `~/Library`（Application Support、Caches、Preferences、Containers 等）及家目录隐藏目录中的残留数据，一并移到废纸篓
  - 按 Bundle ID 精确匹配的默认勾选；仅按名称匹配、系统级的默认不勾选
  - 属于其他已安装应用的文件（如 `com.x.App.Beta`）会被排除；运行中的应用不允许卸载
  - 在 Linux 上，系统软件包安装的应用仍会列出，但软件包本身留给系统包管理器卸载

## 环境要求

- 支持 2024 edition 的 [Rust](https://rustup.rs) stable（1.95 或更新版本）

在 Linux 上，图形界面还需要窗口系统的开发库。Debian 或 Ubuntu：

```bash
sudo apt-get install build-essential pkg-config \
  libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libwayland-dev
```

## 编译和运行

```bash
cargo run -p sweep-gui
```

在 macOS 和 Linux 上，`./restart.sh` 会重新编译并启动。它会先停掉本仓库之前编译出来的进程，这样新的可执行文件才能覆盖旧文件。

```bash
./restart.sh                  # 调试构建，并打开界面
./restart.sh --release        # 发布构建
./restart.sh -- --scan        # 其余参数原样传给程序
```

只跑扫描、不打开窗口：

```bash
cargo run -p sweep-gui -- --scan
```

## 命令行

下面这些参数留在终端里执行。

```bash
ossweep --scan
ossweep --analyze
ossweep --analyze "应用名"
ossweep --lang zh-Hans --scan
```

`--scan` 打印体积最大的若干项和合计大小。`--analyze` 列出已安装应用；带上名称时，打印该应用的本体和残留文件，以及默认会勾选哪些项。

## 打包

仓库里带了打包脚本。从源码编译时不必使用它们。

| 脚本 | 产物 |
| --- | --- |
| `./package-mac.sh` | 在 macOS 上生成 `dist/OsSweep.app` 和对应的 zip |
| `./package-deb.sh` | 生成 `dist/ossweep_<版本>_amd64.deb`。在 Linux x86_64 上本地编译；在其他系统上通过 Docker 编译 `linux/amd64` |

在 macOS 上，从浏览器下载的应用会被标上隔离属性。如果系统提示应用已损坏或无法打开，执行下面的命令去掉隔离属性，然后再打开：

```bash
xattr -dr com.apple.quarantine /Applications/OsSweep.app
```

如果 `OsSweep.app` 不在「应用程序」里，把路径换成它的实际位置。

没有 Windows 安装包脚本。OsSweep 目前面向 macOS 和 Linux。

## 安全约定

- 不会删除家目录、`Library`、文稿、桌面、下载等受保护路径
- 默认只处理用户目录下的已知缓存位置
- 清理前必须确认

## 开发

```bash
cargo test
cargo build --release -p sweep-gui
```

## 许可证

[MIT](LICENSE)。可以自由使用、修改和分发，包括用于商业产品，只需在副本中保留版权声明和许可证文本。
