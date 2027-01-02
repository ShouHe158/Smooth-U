# Smooth U Arke

**Windows 11 x64 悬浮任务栏与开始菜单 · 0.7.3**

[Smooth U 0.7.2](CHANGELOG.md) 支持在胶囊里展开单条通知并回复，无需开启主面板的通知列表。此版还修复了显示桌面时的误提醒、便携应用启动和 Google Play 游戏窗口还原问题。

Arke 定制版同时合入 [Smooth 官方 0.7.2](https://github.com/fursonek/smooth/releases/tag/v0.7.2)，修复解锁后任务栏错位、全屏窗口退到桌面后任务栏消失等问题。连续点击同一应用的图标可切换窗口。试用模式保留 Windows 通知横幅。选择胶囊通知后，隐藏胶囊也会恢复系统横幅。

本机版本可在「设置 → 快捷键」开启「使用 Rust 系统工具」，将截图、计算器、终端、磁盘、看图、PDF 与窗口平铺接入 Smooth。详见[本机桌面工具](docs/Arke.md#本机桌面工具)。

用 Arke 打开目录和定位文件，在任务栏上控制音乐。暂停时保留曲目，停止后可以在原位置查看最近复制的内容。

[下载定制版源码 ZIP](https://github.com/ShouHe158/Smooth-U/archive/refs/heads/local/arke.zip) · [从源码构建](#从源码构建) · [试用与恢复指南](docs/Arke.md) · [上游中文指南](docs/zh-CN.md) · [English guide](docs/en.md)

![悬浮栏演示，左侧为系统状态和时钟，独立音乐组件位于应用列表左侧](docs/images/arke-bar.png)

## 先试用，再决定是否替换系统任务栏

定制版源码在 [`local/arke` 分支](https://github.com/ShouHe158/Smooth-U/tree/local/arke)。上游发布的安装包不含这些改动。手里只有源码时，请先按下方步骤[构建定制包](#从源码构建)。

| 使用方式 | 如何启动 | 启动后的变化 |
| --- | --- | --- |
| 便携试用 | 完整解压 `Smooth-U-Arke-0.7.3-Windows-x64.zip`，双击 **先试用.cmd** | 保留 Windows 任务栏、托盘和系统快捷键，不设置开机自启。适合需要保留 Argus 监控条的用户。 |
| 普通模式 | 运行 `Smooth-U-Arke-0.7.3-Setup-x64.exe` 并选择「安装并启动」，或直接打开便携目录中的 `Smooth U Arke.exe` | 默认隐藏 Windows 任务栏，附着在上面的 Argus 监控条也会隐藏。可在「设置 → 常规」关闭「替换任务栏」。 |

**切换模式前先在「设置 → 关于」选择「退出」**，否则再次启动只会打开已有实例的设置。如果 Windows 任务栏没有恢复，双击便携包中的 **退出并恢复任务栏.cmd**。安装版用户也可以在程序退出后，从安装目录的 PowerShell 运行 `& '.\Smooth U Arke.exe' --restore`。

## 打开文件与查看托盘

- **Arke** 需要[单独安装](https://github.com/Koimsurai/Arke)。在「设置 → 常规 → 用 Arke 打开文件夹和定位文件」检查识别结果。在 Smooth U 开始菜单粘贴目录的完整路径可打开目录，粘贴文件路径可在父目录中选中该文件。
- 直接点击文档仍使用**系统关联的应用**，Win+E 沿用原有设置。找不到 Arke 或调用失败时，Smooth U 会尝试用系统方式打开。
- 普通模式下，点击网络、音量或电池图标，在「**快速设置 → 后台运行**」查看托盘程序。右键图标可查看菜单，点击「固定图标」可让常用程序留在悬浮栏上。
- **中间的问候胶囊默认隐藏**。右键时钟选择「主页」仍可使用计时器等工具。可以在「设置 → 任务栏」恢复胶囊或调整组件顺序。DeskBox 位于桌面上方时，可把悬浮栏放到底部。

## 音乐和最近复制共用一个位置

在「设置 → 任务栏 → 任务栏组件」中，可以分别开关「音乐」和「最近复制」。只开「最近复制」时，播放音乐也不会打断预览。只开「音乐」时，停止播放后会让出位置。两项都开启时，显示效果如下。

| 播放中或暂停 | 停止播放或退出播放器 |
| --- | --- |
| ![展开的音乐面板，含封面、播放控制和应用音量](docs/images/arke-music.png) | ![最近复制组件显示一条简短的会议提醒](docs/images/arke-copy.png) |
| 点击曲目打开音乐面板。暂停后仍能看到封面、歌名和歌手。 | 开启预览后显示最后一次复制的内容。点击可打开剪贴板历史，重新播放时自动切回音乐。 |

以上界面使用内置演示数据。不同播放器提供的进度、封面和控制按钮可能不同。

### 网易云音乐

- **最小化后也能切歌和暂停**。Smooth U 通过 Windows 辅助功能调用已有的播放按钮。切歌和暂停不会主动唤起播放器。若客户端改版后按钮无法识别，可直接打开播放器操作。
- **音量滑块**只调整默认输出设备上该播放器的应用音量，系统主音量保持不变。若播放器使用其他输出设备，滑块可能不可用。
- **封面**优先使用播放器提供的图片。缺图时按歌名和歌手只读查找网易云本机的播放历史、曲库和播放队列，在切歌后 30 秒内分次重试。旧曲目的查询结果会被丢弃，找不到匹配图片时显示播放器图标。
- 播放器未提供标准媒体状态时，Smooth U 根据窗口标题和音频信号**判断播放状态**。暂停可能稍有延迟，停止后若标题仍保留曲名，组件可能继续显示为暂停。

「设置 → 主页面板 → 联网获取专辑封面」默认关闭。开启后，本地缺图时会把歌名和歌手发送给 MusicBrainz，并根据匹配结果向 Cover Art Archive 请求封面。

### 开启最近复制

1. 在「设置 → 任务栏 → 任务栏组件」开启「最近复制」，「音乐」可按需开关。
2. 在「设置 → 隐私」开启「记住我复制的内容」。剪贴板记录默认关闭。

预览显示短文本、文件名、文件数量或图片摘要。**共享屏幕前建议关闭预览**，敏感内容过滤可能漏判。只关闭预览仍会保留剪贴板记录功能。

## 从源码构建

在 Windows 11 x64 上准备 Rust 1.90 或更新版本的 MSVC 工具链、Visual Studio C++ 构建工具、Windows SDK 和 PowerShell 7。生成安装程序还需要 64 位 .NET Framework C# 编译器和 WPF 组件。

下面的前两行用 Git 获取源码。若已下载并解压定制版源码 ZIP，或已检出 `local/arke`，请在包含 `Cargo.toml` 的仓库根目录打开 PowerShell，从 `cargo test` 开始执行。

```powershell
git clone --branch local/arke --single-branch https://github.com/ShouHe158/Smooth-U.git Smooth-U-Arke
Set-Location .\Smooth-U-Arke
cargo test --locked --workspace
cargo build --locked --release -p smooth-shell
.\scripts\package-arke.ps1
.\scripts\build-setup-arke.ps1
```

两个脚本分别在 `out` 目录生成便携包和安装包，并打印 SHA-256。已有同名产物时，可用 `-Destination` 指定新的输出目录。

## 数据、更新与许可

试用和普通模式共用 `%LOCALAPPDATA%\Smooth U Arke`，与上游版的数据目录分开。定制版未签名，已关闭上游在线升级。更新时请使用新版定制包或重新构建。

本项目基于 [Walifun/Smooth-U 0.7.2](https://github.com/Walifun/Smooth-U/tree/6ddbe7a9d2740565fd68713133e8d011a8b0b7e4)，源自 [fursonek/smooth](https://github.com/fursonek/smooth)。感谢原作者和各位贡献者。[上游更新记录](CHANGELOG.md) · [架构设计](docs/DESIGN.md) · [参与开发](CONTRIBUTING.md)

项目整体采用 [GPL-3.0-only](LICENSE)。`motion`、`shapes`、`compose` 保留 MIT 或 Apache-2.0 双许可。天气数据由 [Open-Meteo](https://open-meteo.com/) 提供，遵循 CC BY 4.0。Windows 是 Microsoft 的商标。
