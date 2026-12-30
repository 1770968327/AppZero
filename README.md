# AppZero · 轻卸

在 Windows 10 / 11 x64 上管理软件、本地游戏和视频。卸载前可以预览影响范围，重装或换机前可以备份并试还原选中的资料。

**[下载安装程序 · EXE](https://github.com/1770968327/AppZero/releases/latest/download/AppZero-Setup-x64.exe)**　·　[便携版 · ZIP](https://github.com/1770968327/AppZero/releases/latest/download/AppZero-x64-portable.zip)　·　[全部版本与源码](https://github.com/1770968327/AppZero/releases)　·　[SHA-256 校验值](https://github.com/1770968327/AppZero/releases/latest/download/SHA256SUMS.txt)

**0.11.5 预览版** · [使用手册](./docs/README.md) · [迁移与换盘](./docs/AppZero-迁移与换盘.md) · [33 项功能与限制](./docs/AppZero-功能核对.md) · [验收报告](./docs/reports/AppZero-验收报告.md)

本版优化了切页、长列表滚动与搜索。切换深浅色时会从按钮位置展开新主题，后台查找视频时可以在侧栏查看进度。偏好设置中的 **外观与交互 → 界面动效** 可以关闭动态效果。

**[v0.11.3 更新](https://github.com/1770968327/AppZero/releases/tag/v0.11.3)**　AppZero 中文名由「净空」改为「轻卸」。升级后可继续使用原有设置、游戏库、视频库和备份记录。如果资源管理器右键菜单仍显示旧名称，可在 **偏好设置** 中点击 **修复菜单**。

## 第一次使用

1. 选择**安装版**或**便携版**。双击 `AppZero-Setup-x64.exe` 可以选安装目录和快捷方式。使用便携版时解压 `AppZero-x64-portable.zip`，双击 `AppZero.exe` 即可。两种方式都需要 [WebView2 Runtime](https://learn.microsoft.com/zh-cn/microsoft-edge/webview2/concepts/distribution)，无需另装字体或跟踪服务。
2. 按 **Ctrl+K** 搜索软件，或拖入程序、快捷方式、文件夹。点软件名称进入 **预演与占用**，先核对归属、共享项和受保护文件。关闭预演不会卸载软件。
3. 按 **Alt+9** 打开 **搬家与备份**。空闲时点右上角 **×** 或按 **Alt+F4** 退出。任务进行中请按提示完成、保存或停止。

在 **软件管理** 中切换 **软件列表** 和 **安装跟踪**（Alt+5）。打开 **恢复与记录** 可以查看 **恢复中心**（Alt+7）和 **操作时间线**（Alt+8）。

安装版默认放在 `%LOCALAPPDATA%\Programs\AppZero`。再次运行安装程序可以更新、修复或卸载。两种版本共用同一账户的本地记录。详见[安装与维护](./docs/README.md#安装与维护)。

程序尚未签名。正式卸载前请另行备份重要资料，原厂卸载器自行删除的内容可能无法从轻卸恢复。

## 本地游戏与 MOD

打开 **游戏与 MOD** 扫描本机游戏，也可以手动添加。点击游戏卡片可启动游戏、打开安装目录、指定存档位置或管理 MOD。封面主题色、收藏置顶和存档备份均可在本机使用。点击左下角版本号，查看随程序提供的更新日志。

## Windows 回收站

打开 **软件管理 → 回收站**（紧邻 **商店应用**）。底部的 **全部恢复** 和 **清空回收站** 面向整个回收站，包含筛选外的项目。清空前请核对路径、数量与大小，再点 **确认清空**。永久删除无法撤销，恢复会跳过同名项目。只处理部分文件时，点行尾按钮或使用 **批量操作**。超过 500 项时自动分批。轻卸自己的隔离和备份记录仍在 **恢复中心**。[查看同步、选择与保护规则](./docs/README.md#windows-回收站)

## 视频管理

按 **Alt+0** 打开 **视频管理**。如果视频没有出现在列表中，打开 **扫描范围 → 添加目录**，选中实际存放视频的文件夹。窗口底部有两个保存选项。

- **保存并立即扫描** 会扫描所选目录，完成后仅显示这些目录中的视频。未添加目录时会启动智能扫描。如果上次扫描尚未完成，程序会先询问是否替换进度，取消即可保留原进度。
- **保存设置** 只保存范围，稍后可通过右上角的扫描按钮启动扫描。

扫描时按 **Esc** 转入后台，可在侧栏暂停、继续或停止并保留结果。按 **F5** 续扫或增量更新。微信、QQ 视频可按账号和月份复制，普通视频保留原位置。自动收纳默认关闭，仅在轻卸运行时生效。[查看扫描、查重与撤回说明](./docs/AppZero-视频管理.md)

## 准备重装或换盘

| 你的目标 | 选择的入口 | 操作要点 |
| --- | --- | --- |
| 重装 Windows、换账户或换电脑 | 备份资料 → 重装系统或换机 | 创建有独立密码的 `.azpack`，保存到重装不会清空的盘。你自行安装软件，轻卸恢复勾选的资料 |
| 保留当前 Windows 和账户，只重装软件 | 备份资料 → 同机重装软件 | 创建 `.azlocal`，仅用于本机原账户 |
| 把软件从 C 盘移到 F 盘 | 同机换盘 | 先检查能否移动，保留旧副本直到试用通过。兼容性不确定时请手动重装 |

**重装前先试还原。** 用 **Ctrl+O** 重新打开备份，在空目录核对文件。标为“仅清单”的项目只有名称和版本，不含可恢复资料。请保留原件，按[离线重装核对表](./docs/AppZero-重装核对表.html)逐项检查。跨真实账户、两台实体电脑和全新 Windows 11 的完整重装仍待验证。

想先熟悉流程，可以解压 `AppZero-Migration-Demo.zip`，按[七步图解](./docs/README.md#迁移演练图解)用三份示例文件练习试还原和撤回。[增强跟踪组件](./docs/AppZero-跟踪组件.md)单独提供，默认不安装。

## 项目许可

本仓库当前的 AppZero 原创代码和文档采用 [MIT + NO CLAUDE（MITNC-1.0）](./LICENSE)。符合条件的使用者可以修改、商用和再分发。分发时须保留版权和许可声明，并遵守第 2 条对 Anthropic、其关联方及其他指定主体的排除条款。AppZero 公开源代码，这项限制使其不符合 [OSI 开源定义第 5 条](https://opensource.org/osd)。

已发布的 [v0.11.1](https://github.com/1770968327/AppZero/blob/v0.11.1/LICENSE) 和 [v0.11.2](https://github.com/1770968327/AppZero/blob/v0.11.2/LICENSE) 仍按各自随附的 GPL-3.0-only 授权。第三方代码、组件和字体沿用各自的许可证，详见发行包内的 `THIRD-PARTY-NOTICES.txt`。

<!-- source-only -->

## 从源码生成 EXE

在 Windows x64 上准备 PowerShell 7、Node.js 24、pnpm 12、Rust stable（MSVC）、Visual Studio C++ 构建工具和 Windows SDK。从仓库根目录运行以下命令。

```powershell
. .\tools\env.ps1
.\tools\build.ps1
if (!(Test-Path -LiteralPath 'out/staging/AppZero-迁移演练.azpack')) {
    cargo run --manifest-path src-tauri/Cargo.toml --locked --example portable_sample
}
.\tools\package.ps1
.\tools\verify-package.ps1
```

安装程序在 `out/AppZero-Setup-x64.exe`，便携版在 `out/AppZero-x64-portable.zip`。详见[构建与测试说明](./docs/development.md)。提交[问题反馈](https://github.com/1770968327/AppZero/issues)时请附上软件版本、Windows 版本和复现步骤，遮盖截图中的账号与个人路径。

## 在项目里找文件

本机直接运行根目录的 `AppZero.exe`。分发时打开 `out/`，按用途选包。每次打包的 SHA‑256 摘要见 `out/SHA256SUMS.txt`。本地录制的界面和安装演示保存在 `out/previews/AppZero-Interaction.mp4` 与 `out/previews/AppZero-Setup.mp4`，使用示例资料、路径和进度。

| 文件 | 用途 |
| --- | --- |
| `AppZero-Setup-x64.exe` | Windows 安装程序，支持更改目录、创建快捷方式、升级、修复和卸载 |
| `AppZero-x64-portable.zip` | 日常使用，含程序、离线手册和验收报告 |
| `AppZero-Migration-Demo.zip` | 练习迁移，含虚构资料、核对表和步骤图 |
| `AppZero-Trace-x64.zip` | 可选的增强跟踪服务，须和主程序版本及摘要匹配 |
| `AppZero-Round.zip` | 可选的完整轻卸圆字体及离线试字页 |
| `AppZero-source.zip` | 源码、锁文件、文档、构建脚本和测试，不含可执行程序 |

## 文档与开发

- **了解设计**　[维护与重装规划](./docs/planning/AppZero-维护与重装规划.md) · [规划速览 PDF](./docs/planning/pdf/AppZero-规划速览.pdf) · [十项扩展](./docs/planning/AppZero-十项扩展补齐规划.md) · [技术选型](./docs/planning/AppZero-技术选型.md) · [初期产品方案](./docs/planning/AppZero-产品方案.md)
- **维护项目**　[构建、测试与打包](./docs/development.md) · [0.9.1 历史验收记录](./docs/reports/AppZero-验收报告-0.9.1.md)

| 目录 | 存放内容 |
| --- | --- |
| `src/`、`src-tauri/` | 前端与品牌素材、Rust 桌面端及可选服务 |
| `installer/`、`src-tauri/installer/` | 安装界面、Windows Installer 调用和安装前检查 |
| `docs/` | 使用手册、迁移图解、规划、验收记录和随包说明 |
| `tests/`、`tools/` | 分类测试、构建与发布脚本 |
| `licenses/`、`src/fonts/` | 依赖与字体授权材料 |
| `out/previews/`、`out/staging/` | 预览图与视频、打包中间文件 |
| `.checks/`、`.tools/` | 本机验收数据和工具缓存，不随源码分发 |

新增文件的归类规则见[目录约定](./docs/development.md#目录约定)。在项目根目录运行 `node tools/check-layout.mjs` 可检查目录和文档链接。
