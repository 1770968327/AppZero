# AppZero · 净空｜技术选型

首版面向 Windows 10/11 x64。以 `AppZero.exe` 单文件分发为目标，使用系统 WebView2。本文件保留[初期产品方案](./AppZero-产品方案.md)的选型与初始验收计划。0.9.1 预览版的实际范围、结果和未覆盖项目见[验收报告](../reports/AppZero-验收报告-0.9.1.md)。后续功能和独立可选服务的边界见[维护与重装规划](./AppZero-维护与重装规划.md)。

## 技术栈

| 层次 | 确定采用 | 在净空中的用途 |
| --- | --- | --- |
| 桌面 | [Tauri 2](https://v2.tauri.app/start/frontend/) + WebView2 Evergreen | 承载本地界面、接收系统拖放、连接 Windows 原生功能 |
| 界面 | React 19 + TypeScript 严格模式 + Vite | 软件清单、关联分析、卸载预演和恢复中心 |
| 设计 | [UI UX Pro Max](https://github.com/nextlevelbuilder/ui-ux-pro-max-skill) | 设计阶段确定层级、密度、主题、键盘操作和可访问性，在开发阶段检查实现 |
| 控件 | [shadcn/ui + Tailwind CSS 4](https://ui.shadcn.com/docs/tailwind-v4) + Lucide | 按需引入对话框、菜单、勾选框和图标，用统一的颜色与间距变量定制 |
| 动效 | [Motion for React](https://github.com/motiondivision/motion)，使用 `motion/react` | 拖入反馈、详情展开、预演与恢复状态切换 |
| 大表格 | TanStack Table + [TanStack Virtual](https://tanstack.com/virtual/latest/docs/introduction) | 排序、筛选、批量选择，只渲染可见行与少量邻近行 |
| 本地核心 | Rust stable，MSVC 工具链 + [windows-rs](https://learn.microsoft.com/en-us/windows/dev-environment/rust/rust-for-windows) | 通过 Win32 和 WinRT 读取软件清单、文件身份、注册表、应用包和系统组件 |
| 任务通信 | Tauri Commands + [Channels](https://v2.tauri.app/develop/calling-frontend/) | 前端发起和取消任务，后端分批返回结果与进度 |
| 数据 | SQLite + [rusqlite](https://docs.rs/crate/rusqlite/latest) 的 bundled 功能，Serde + TOML | 本地索引、关联证据、操作历史和恢复清单，按版本解析 ME3 配置 |
| 构建与测试 | Node.js 24 + pnpm、Cargo、Vitest、Rust 测试、Playwright Core + 本机 Edge、原生 WebView2 验收程序 | 锁定依赖，分别测试界面、核心和 Windows 桌面流程 |
| 中文与西文 | 净空圆 AppZero Round + Windows GDI | 由霞鹜 975 圆体与 Nunito 改制，内置三级字重和等宽数字。可选系统或自定义中英文字体，字号 12–18 px |

## 三项关键决策

**界面保持流畅。** 先加载软件清单，按需分析大小和跨盘引用。扫描在 Rust 后台任务中执行，限制每块磁盘的并发量。进度分批传回，长列表按页读取。动效只用于解释状态变化，搜索时不逐行动画，遵循[系统减少动态效果设置](https://motion.dev/docs/react-accessibility)。

**扫描和执行分开。** 默认普通权限启动。界面只提交任务、预演编号和选中的条目编号。Rust 根据记录重新验证实际目标和保护规则，拒绝任意命令执行和任意路径删除。使用 [Tauri 权限配置](https://v2.tauri.app/security/capabilities/) 显式限制自定义命令。需要管理员权限时，经用户确认再用同一 EXE 启动不加载网页的短时工作进程，进行独立校验。发布构建与隔离测试、原生验收构建分开。

**一次预演能说明归属与恢复范围。** 按文件身份合并重复引用，记录谁创建、谁使用、证据来自哪里。配置中引用某个 MOD 只证明在使用。已发现共享引用、未读完其他磁盘或存档位置不明时，保留资源。SQLite 记录操作状态与恢复索引，文件、注册表备份独立保存并校验。不能把原厂卸载器自行处理的内容列为已备份。

## 便携运行的边界

[Tauri 支持把前端资源编进程序](https://v2.tauri.app/reference/config/#frontenddist)。字体、图标和界面不依赖在线 CDN，日常扫描无需联网。终端用户无需安装 Node.js、Rust 或数据库服务。目标电脑仍需有 [WebView2 Runtime](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution)，缺失时显示原生提示和补装途径。将当前依赖的 WebView2 列为受保护组件。

单文件描述交付形式。运行后缓存、索引、日志及恢复备份会单独占用空间。默认把应用状态放在当前用户的本地应用数据目录，恢复中心显示备份位置和空间占用。清理缓存不能顺带删除恢复资料。

## 开发前置与首轮验收

本机已检测到 Node.js 24、pnpm 命令和 WebView2。构建依赖 [Rust MSVC、Microsoft C++ Build Tools 和 Windows SDK](https://v2.tauri.app/start/prerequisites/)。

1. 在干净的 Windows 测试环境仅拷贝 `AppZero.exe`，验证有运行时可以离线启动，缺少运行时能获得清晰提示。
2. 在万条模拟记录下测试搜索、排序、多选和取消扫描。测量冷启动耗时、滚动流畅度以及包含 WebView2 子进程的总内存。
3. 拖入 EXE、快捷方式、文件夹和 ME3 样例，只解析，不执行。用两个配置共用跨盘 MOD 的样例，验证共享项和独立存档得到保护。
4. 在引入真实写操作之前，用隔离测试环境验证拒绝提权、预演后路径变化、中断恢复、同名文件冲突和备份校验失败。
