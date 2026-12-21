# MacSweep

面向 macOS 和 Linux 的轻量清理工具，参考 CleanMyMac 的「先扫描、再预览、确认后清理」流程。

当前版本使用纯 Rust 实现：

- `sweep-core`：扫盘、体积统计、平台规则、安全清理
- `sweep-gui`：egui 原生界面，无 WebView

## 运行

```bash
cargo run -p sweep-gui
```

只跑扫描、不打开窗口：

```bash
cargo run -p sweep-gui -- --scan
```

## 第一版能力

- 磁盘可用空间总览
- 系统缓存、日志、废纸篓
- Xcode / 模拟器等开发者缓存
- npm、Cargo、用户级 `.cache` 等包管理缓存
- 删除前预览路径和体积
- 普通项目移到废纸篓；废纸篓分类需确认后永久删除
- 应用卸载：列出已安装应用（显示应用图标，可按名称或大小排序），分析本体和 `~/Library`（Application Support、Caches、Preferences、Containers 等）及家目录隐藏目录中的残留数据，一并移到废纸篓
  - 按 Bundle ID 精确匹配的默认勾选；仅按名称匹配、系统级的默认不勾选
  - 属于其他已安装应用的文件（如 `com.x.App.Beta`）会被排除；运行中的应用不允许卸载
  - 命令行预览：`cargo run -p sweep-gui -- --analyze "应用名"`

## 安全约定

- 不会删除家目录、`Library`、文稿、桌面、下载等受保护路径
- 默认只处理用户目录下的已知缓存位置
- 清理前必须确认
