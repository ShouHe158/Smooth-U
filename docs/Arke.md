# Smooth U Arke 0.6.0

这是基于 [Walifun/Smooth-U](https://github.com/Walifun/Smooth-U/tree/5d1769d198c5dd83fd101d46ad4ba8527323095b) 的 Windows 11 x64 定制版。程序未签名，保留上游 GPL-3.0-only 许可。Arke 需要单独安装。

## 先试用

1. 解压整个压缩包，双击 **先试用.cmd**。悬浮栏会出现在系统任务栏上方。这个模式保留 Windows 的任务栏、托盘、全局快捷键和桌面工作区，不会设置开机自启。
2. 在「设置 → 常规」检查「用 Arke 打开文件夹和定位文件」。开启时显示自动检测的安装路径。检测依据是 Arke 安装程序的卸载记录。
3. 用鼠标打开 Smooth U 的开始菜单，粘贴一个现有目录的完整路径并确认，Arke 应打开新标签页。粘贴文件的完整路径时，Arke 应打开父目录并选中该文件。可以试试带空格和中文的文件名。
4. 在「设置 → 关于」点「退出」，或双击 **退出并恢复任务栏.cmd**。切换模式前先退出已运行的实例，否则只会打开现有实例的设置。

试用模式会保存外观等设置。它与普通模式共用 `%LOCALAPPDATA%\Smooth U Arke`。程序与原版使用不同的数据目录和自启项。请勿将环境变量 `SMOOTH_HOME` 指向原版数据目录。

## 普通模式

**直接双击 Smooth U Arke.exe 默认会立即隐藏 Windows 任务栏。** 嵌在原生任务栏上的 Argus 监控条也会随之隐藏。需要一直看到 Argus 监控时，建议使用试用模式。普通模式下也可以在「常规」中关闭「替换任务栏」，再根据实际位置调整悬浮栏。

默认保留系统 Win 键、Alt+Tab、媒体键和剪贴板快捷键。Win+E 沿用 Arke 现有的设置，请保持 Arke 在后台运行。建议保持这些默认值，并使用底部布局以避开桌面上方的 DeskBox 小组件。不要同时运行两个接管任务栏的程序。

若退出时原生任务栏未出现，双击 **退出并恢复任务栏.cmd**。它依次调用本程序的 `--quit` 和 `--restore`，根据定制版的任务栏状态记录进行恢复，不会主动重启资源管理器。

## Arke 如何工作

- 在 Smooth U 继承的任务栏列表中合并 Arke 与资源管理器的固定入口。Windows 原有固定项保持不变。手动定制的列表不会被这个合并规则改写。
- 打开目录和「打开文件所在位置」使用 [Arke 的接口](https://github.com/Koimsurai/Arke/blob/v0.15.1/docs/integration.md)。定位只传递父目录和待选中的名称。直接粘贴绝对路径支持盘符和 UNC 共享路径，输入期间不查询网络共享或提供网页搜索。确认 UNC 路径后，Windows 会访问对应的共享，请只使用可信路径。
- 正常点击文档继续按系统关联打开。管理员启动、系统特殊文件夹和资源管理器维护操作走原有流程。没有检测到 Arke 时使用系统方式。Arke 接口返回失败时，定位和目录浏览会尝试回退到资源管理器。
- 关闭「用 Arke 打开文件夹和定位文件」可停用本程序的 Arke 适配。Windows 原先的文件夹关联与 Arke 自己的快捷键仍会生效。
- 默认关闭剪贴板历史、通知内容读取和 AI 用量来源。此版本禁用上游在线升级，后续升级请重新构建定制版。

## 从源码构建

在带有 Rust MSVC 工具链、Windows SDK 和 PowerShell 7 的 Windows x64 环境下，从源码根目录执行下列命令。

```powershell
cargo test --locked --workspace
cargo build --locked --release -p smooth-shell
./scripts/package-arke.ps1
```

默认输出到 `out`。脚本遇到同名包或目录会停止，可用 `-Destination` 选择新目录。上游的 `scripts/package.ps1` 仍使用原版文件名。
