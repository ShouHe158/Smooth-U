# Smooth U Arke

**Windows 11 x64 悬浮任务栏与开始菜单 · 定制版 0.7.2**

[Smooth U 0.7.1](CHANGELOG.md#071) 支持在胶囊上直接操作通知，在通知面板中回复文字。这个版本还修复了精简状态栏秒钟停走、部分托盘图标无法固定和还原桌面时窗口误闪烁的问题，改进了微信唤起、SPlayer Next 音量控制和全屏游戏兼容性。

Arke 定制版保留了 [Smooth 官方 0.7.1](https://github.com/fursonek/smooth/releases/tag/v0.7.1) 的通知修复。胶囊通知能及时刷新，点击支持的 Electron 应用通知可直接进入对应会话。试用模式保留 Windows 通知横幅。选择胶囊通知后，隐藏胶囊也会恢复系统横幅。

用 Arke 打开文件夹和定位文件，在任务栏上控制网易云音乐。播放时显示歌曲封面，暂停时保留曲目，停止后可以在同一位置预览最近复制的内容。

[下载定制版源码 ZIP](https://github.com/ShouHe158/Smooth-U/archive/refs/heads/local/arke.zip) · [构建便携包和安装包](https://github.com/ShouHe158/Smooth-U/blob/local/arke/README.md#从源码构建) · [试用与恢复指南](https://github.com/ShouHe158/Smooth-U/blob/local/arke/docs/Arke.md)

![定制版悬浮栏演示，时钟与应用列表之间显示当前曲目](https://raw.githubusercontent.com/ShouHe158/Smooth-U/refs/heads/local/arke/docs/images/arke-bar.png)

## 选择分支

| 分支 | 用途 | 主要内容 |
| --- | --- | --- |
| [`local/arke`](https://github.com/ShouHe158/Smooth-U/tree/local/arke) | 使用或构建 Arke 定制版 | Arke 集成、独立音乐组件、最近复制预览、Rust 系统工具、试用脚本和安装向导 |
| `smooth-u`（当前默认分支） | 查阅上游版本或比较改动 | 保留 Smooth U 0.7.1 的程序代码，见[上游中文指南](docs/zh-CN.md)和[更新记录](CHANGELOG.md) |
| [`official/main`](https://github.com/ShouHe158/Smooth-U/tree/official/main) | 跟踪官方开发进度 | 镜像 [fursonek/smooth 的主线](https://github.com/fursonek/smooth/tree/main)，当前同步至 0.7.1 |

**顶部的源码 ZIP 需要编译后才能运行。** 使用 Git 时，请直接获取定制分支。默认分支的源码和上游发布包都不包含 Arke 适配。

```powershell
git clone --branch local/arke --single-branch https://github.com/ShouHe158/Smooth-U.git Smooth-U-Arke
```

## 第一次使用

1. **先试用**。按[构建说明](https://github.com/ShouHe158/Smooth-U/blob/local/arke/README.md#从源码构建)生成便携包，解压后双击 `先试用.cmd`。试用模式保留 Windows 任务栏、托盘和 Argus 监控条。直接启动 `Smooth U Arke.exe` 会按默认设置隐藏系统任务栏。
2. **检查 Arke**。单独安装 [Arke](https://github.com/Koimsurai/Arke) 后，在「设置 → 常规」检查「用 Arke 打开文件夹和定位文件」。直接打开文档时仍沿用系统文件关联。
3. **查看后台程序**。普通模式下，点击网络、音量或电池图标，在「快速设置 → 后台运行」查看托盘图标。要退出并恢复原生任务栏，可双击便携包内的 `退出并恢复任务栏.cmd`。

## 音乐与最近复制

- 点击曲目展开音乐面板，可切歌、暂停、继续播放、切换支持的播放模式或单独调节播放器音量。网易云音乐最小化时也可操作，具体取决于客户端版本对辅助功能的支持。
- 封面优先使用播放器提供的图片。缺图时只读查找网易云的本机缓存，切歌后 30 秒内会分次重试。联网获取封面默认关闭。
- 在「设置 → 任务栏 → 任务栏组件」中分别开关「音乐」和「最近复制」。同时开启时，播放或暂停期间显示音乐，停止或退出播放器后切回复制预览。只开「最近复制」时，播放音乐也能看到预览。
- 复制预览需要在「设置 → 隐私」开启「记住我复制的内容」。共享屏幕前请留意预览内容。

[查看组件演示和设置说明](https://github.com/ShouHe158/Smooth-U/blob/local/arke/README.md#音乐和最近复制共用一个位置)

## 项目来源

本仓库基于 [Walifun/Smooth-U](https://github.com/Walifun/Smooth-U)，源自 [fursonek/smooth](https://github.com/fursonek/smooth)。感谢原作者与各位贡献者。上图使用定制版内置演示数据。

[上游 README](https://github.com/Walifun/Smooth-U/blob/c6dcacf652a4976c4677b2744e7e75580d5e7331/README.md) · [English guide](docs/en.md) · [架构设计](docs/DESIGN.md) · [参与开发](CONTRIBUTING.md)

项目整体采用 [GPL-3.0-only](LICENSE)。`motion`、`shapes`、`compose` 保留 MIT 或 Apache-2.0 双许可。天气数据由 [Open-Meteo](https://open-meteo.com/) 提供，遵循 CC BY 4.0。Windows 是 Microsoft 的商标。
