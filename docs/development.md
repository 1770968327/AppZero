# 轻卸开发与发布

[项目首页](../README.md) · [使用手册](./README.md) · [验收记录](./reports/AppZero-验收报告.md)

以下路径和命令均以源码根目录为起点。解压源码包后，先进入含 `package.json` 的 `AppZero` 目录。

## 目录约定

| 内容 | 放在哪里 | 如何维护 |
| --- | --- | --- |
| 安装程序 | `installer/`、`src-tauri/installer/`、`tools/installer/` | React 安装界面、Rust 安装逻辑和 MSI 生成脚本 |
| 前端与图标 | `src/`、`src/assets/`、`src/fonts/` | 修改 [Logo 原图](../src/assets/appzero.svg) 后用 `pnpm.cmd icons` 更新 `src-tauri/icons/` |
| Windows 功能 | `src-tauri/src/`、`src-tauri/tracer/` | 主程序和可选服务共用 Cargo 工作区。样例生成器放在 `src-tauri/examples/` |
| 操作说明 | `docs/`、`docs/images/migration/` | 保留现有指南的链接。图解用两位序号加中文动作命名，仅使用虚构资料 |
| 规划与验收 | `docs/planning/`、`docs/reports/` | 规划图放 `planning/pdf/`。当前报告使用固定文件名，归档时附版本号 |
| 发布文案 | `docs/packaging/` | 随包的简明说明，按用户在解压后看到的路径编写 |
| 自动化测试 | `tests/unit/`、`tests/ui/`、`tests/migration/`、`tests/windows/` | 分别存放单元、界面、迁移及 Windows 窗口测试。公共驱动放 `tests/support/` |
| 构建与发布 | `tools/`、`licenses/` | 构建、校验和打包脚本集中维护，第三方补充授权放 `licenses/` |
| 本机生成物 | `dist/`、`src-tauri/target/`、`node_modules/`、`.tools/` | 编译输出、依赖和本机工具链由各自工具管理 |
| 测试结果 | `.checks/` | `screenshots/` 存截图，`reports/` 存报告，`drivers/` 存驱动，`runs/` 存演练目录，`backups/` 存本地备份。真实截图可能含个人信息，勿对外分享 |

目录布局参考 [Tauri 官方项目结构](https://github.com/tauri-apps/tauri-docs/blob/v2/src/content/docs/start/project-structure.mdx)和[常见项目目录约定](https://github.com/kriasoft/Folder-Structure-Conventions/blob/master/README.md)。首页参考 [Standard Readme](https://github.com/RichardLitt/standard-readme/blob/main/spec.md)，按桌面软件的使用顺序编排。忽略规则参考 [GitHub Rust 模板](https://github.com/github/gitignore/blob/main/Rust.gitignore)，保留应用的 `Cargo.lock` 和 `pnpm-lock.yaml`。

## 从源码构建

使用 Windows x64、MSVC C++ 工具和 Windows SDK、Rust stable（MSVC）、Node.js 24、pnpm 12 及 PowerShell 7。开发项目随附两份锁文件。普通构建直接使用项目中的 WOFF2，无需重新生成字体。

```powershell
# 在项目根目录
pnpm.cmd install --frozen-lockfile
. .\tools\env.ps1
pnpm.cmd desktop
```

## 校验和回归

```powershell
# 只检查目录与链接，无需安装前端依赖
node tools/check-layout.mjs

# 前端单元测试和构建
pnpm.cmd test
pnpm.cmd build

# 隔离回归，包含迁移样本和常用界面场景
.\tools\test.ps1 -Quick
```

高亮回归会在每个动画帧检查侧栏和分类标签的滚动范围。快速回归会测试默认布局，第二轮会测试小窗口和最大字号。准备好上述测试环境后，也可以单独复测。

```powershell
node tests/ui/highlights.mjs
node tests/ui/highlights.mjs --small --large
node tests/ui/highlights.mjs --reduce
node tests/ui/shell-motion.mjs
```

动效回归会在同一窗口连续切页，检查旧页面和菜单是否仍能响应键盘输入。还会在切换主题期间模拟中断和系统动效偏好变化，核对任务提示、焦点回到原处、关闭动效及不支持视图过渡时的表现。标题栏的进度提示应保留窗口拖动区域。

在同一台电脑上运行 `node tests/ui/stress.mjs`，可用一万条模拟记录检查滚动、筛选、批量预演和页面切换。`.checks/reports/stress.json` 的 `navigation` 分别记录首次和再次访问 11 个页面的结果。`headingMs` 是发出快捷键后首次在动画帧中检测到目标标题的时间。它不包含等待所有后台数据的时间。`maxGapMs` 是切换后约 630 毫秒内相邻帧回调的最长间隔，受刷新率、显卡缓存和当时负载影响。

### 本地游戏库测试

驱动在隔离目录生成安装清单、程序占位文件、图片和存档。测试会检查卡片布局、悬浮扫光、深浅色、收藏和隐藏、单款游戏的 MOD 配置、手动存档位置与备份预演。测试不会启动游戏。设置 `APPZERO_TEST_GAME_ART` 指向包含测试游戏海报的 Steam `appcache\librarycache` 可用本地图片检查外观，默认使用合成图片。

```powershell
node tests/ui/games.mjs
node tests/ui/games.mjs --small --large --reduce
node tests/ui/games.mjs --motion-off
node tests/ui/game-art.mjs
node tests/ui/game-art.mjs --small
node tests/ui/game-motion.mjs
node tests/ui/game-motion.mjs --reduce
node tests/ui/game-motion.mjs --motion-off
```

`--reduce` 模拟 Windows 减少动态效果，验证仅鼠标悬浮的游戏卡片保留倾斜、流光和回弹。`--motion-off` 在偏好设置里关闭界面动效，验证卡片保持静止。

`game-motion.mjs` 在常规窗口中还会模拟 400 款游戏。测试跳转到最后一张卡片并来回切换键盘焦点，确认离屏卡片释放动效图层且没有一次读完整个游戏库的封面。

封面测试覆盖本机图片优先级、小图标的实际像素上限、150% 缩放、详情页和图库设置。可用 `APPZERO_TEST_GAME_ICON` 指定多尺寸 ICO，用 `APPZERO_TEST_GAME_HERO` 指定横版 JPG。隔离驱动禁止真实联网。`public_artwork_sample` 是单独运行的 Rust 联网测试，只查询固定的 Steam 公开样例。`inspect_game_icon` 通过 `APPZERO_ICON_SAMPLE` 读取带有 256 像素图标的本地测试文件。

### Windows 回收站测试

常规测试使用独立的内存样本。界面回归检查批量选择、筛选、同名冲突、取消确认、外部变化、部分完成和历史记录。准备好测试环境后可以单独执行。

```powershell
node tests/ui/recycle.mjs
node tests/ui/recycle.mjs --small --large
```

`recycle.mjs` 使用隔离驱动，检查 500、501 和 1,200 项、确认后新到的项目、批间停止、中断及大量失效记录。全量操作冻结确认时的标识清单，逐批调用 `recycleApply`，原生端仍限制每次最多 500 个不同的标识。确认范围不会随下一次同步扩大。

`windows_roundtrip` 单独调用真实 Windows 回收站，需要项目所在卷开启回收。它在 `src-tauri/target` 下新建随机目录，核对测试文件的原路径和文件标识后，执行回收、恢复和永久删除。它只处理本轮测试创建的对象。默认测试会跳过此用例。

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --locked recycle::tests::windows_roundtrip -- --ignored --nocapture
```

原生实现位于 `src-tauri/src/recycle.rs`。枚举和属性读取参考微软的 [Shell 回收站示例](https://devblogs.microsoft.com/oldnewthing/20110831-00/?p=9763)。恢复与删除逐项调用 Shell 文件操作，传入的选项见 [IFileOperation 操作标志](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifileoperation-setoperationflags)。

以下完整流程要求可交互的 Windows 会话。`-Native` 会把只读验收程序编译到 `src-tauri/target/release/`，之后先执行发布构建再打包。发布构建会更新根目录的 `AppZero.exe`，请先正常退出正在使用的轻卸。

```powershell
# 完整回归、发布构建与归档
.\tools\test.ps1 -SecondPass -Native
.\tools\build.ps1
.\tests\windows\window-close.ps1
.\tools\package.ps1
.\tools\verify-package.ps1
```

`test.ps1` 默认使用本机 Edge 或 Chrome，也可设置 `BROWSER_PATH`。`-Native` 运行单独的只读验收版本并在 `.checks` 保存本机截图，截图可能包含软件名称，不能打包分享。随后用隔离样本检查卸载确认、跟踪、取消和保存退出，并用真实 WebView2 窗口完成同机保护、恢复、撤回及原件摘要核对。`tests/windows/window-portable.ps1` 使用两套独立测试目录，调用 Windows 系统选择器完成加密包的创建和读回。系统临时目录在不同的本地盘时，可单独加 `-AcrossVolumes` 复测跨盘流程。测试用 `lab` 和 `acceptance` 功能默认关闭。

`tests/windows/window-close.ps1` 在 Windows 图形会话中用交付程序检查标题栏、系统关闭、前台 Alt+F4 消息、最大化、最小化、设置页、快速退出以及从外部选择迁移包时的首次启动和重复启动。请先关闭手动打开的轻卸。测试只操作自己启动的窗口，按正常启动流程刷新本地清单，不运行卸载器。窗口测试需要带 UIAutomationClient 的 PowerShell 7.4 或以上版本。

隔离测试通过后，`.checks/drivers/current.sha256` 记录最近一次的驱动摘要。也可用 `APPZERO_LAB_HASH` 指定驱动摘要。执行 `node tests/migration/migrate-batch.mjs --extended` 复测 4,096 份小文件和 512 MiB 随机文件。大批次测试会占用临时目录所在磁盘，请预留足够空间。

`build.ps1` 单独构建 `out/staging/AppZeroTrace.exe`，再将文件长度与 SHA‑256 编入主程序。直接执行普通开发构建时默认禁用组件安装。发布请使用根目录 `AppZero.exe`，并在分发组件时保持同次构建的文件配对。字体构建与独立归档另见 `tools/build_fonts.py`、`tools/type-preview.mjs`。发布构建会将 Rust 源文件路径替换成通用前缀，并检查是否混入开发服务器地址和测试入口。随包授权见 `THIRD-PARTY-NOTICES.txt`，构建后位于 `out/staging/` 目录。

## 安装程序

在 Windows x64 上用 PowerShell 7 构建。安装器复用主程序的 pnpm 和 Cargo 锁文件、Logo 及轻卸圆字库。Windows 自带的 `makecab.exe` 和 Windows Installer COM 接口负责生成按用户安装的 MSI，Tauri 外壳嵌入 MSI，用户只需运行一个 EXE。

```powershell
# 此前须先完成主程序发布构建。完整打包时也会自动执行本步骤
.\tools\build-installer.ps1

# 界面测试使用无头浏览器和模拟的本地事件
pnpm.cmd setup:ui
node tests/ui/installer.mjs

# 可选，需 FFmpeg。仅录制示例界面，模拟原生事件和进度
node tests/ui/installer.mjs --preview

# Windows 独立测试版使用另一组产品标识，临时注册后移除
.\tests\windows\installer.ps1
.\tests\windows\installer.ps1 -SkipBuild -Upgrade
```

安装包使用[当前用户安装上下文](https://learn.microsoft.com/en-us/windows/win32/msi/installation-context)。升级系列标识保持不变，产品标识随版本号变化，由 [Upgrade 表](https://learn.microsoft.com/en-us/windows/win32/msi/upgrade-table)识别旧版。`-Upgrade` 使用旧版本号标记的测试包验证升级，文件内容仍为当前应用样本。

通过 `tools/build.ps1` 发布时，如果应用、安装器、跟踪组件、依赖或根目录的 `LICENSE` 有变化，脚本自动递增版本号的第三段。发布功能版本时可以先在 `package.json` 指定更高的三段式版本，脚本会沿用它。重复构建同一份代码、只改文档或测试、单独打包都不会改变版本号。

发布脚本会同步三个 Cargo 清单、锁文件、两个 Tauri 配置和随包说明。程序复制并校验成功后，`tools/release-state.json` 记录版本和输入摘要。保留这份文件以便下次对比。验收记录按实际测试版本另写。只分发 `out/AppZero-Setup-x64.exe`，不要分发 `out/staging/installer/` 中间文件或 `.checks/` 的测试程序。安装程序会检查内嵌 MSI 和落地程序摘要。当前构建未签名。

## 更新日志

每次开发用户能感知的功能时，在 `tools/next-release.json` 追加简短的中文说明。保留本次发布已有的条目，写清操作入口、变化和用户可见的结果。文件只含摘要和说明，无需手填版本号或日期。

```json
{
  "summary": "从侧栏查看更新日志",
  "items": [
    ["新增", "点击左下角版本号查看本次和历史更新。"],
    ["优化", "更新日志支持深浅色和大字号。"]
  ]
}
```

- 发布时，`tools/build.ps1` 按北京时间和实际版本合并、去重，生成内置的 `src/release-notes.json`。允许的分类有「新增」「优化」「修复」「更新」。空草稿用 `{}` 表示，脚本会根据修改过的模块自动生成「更新」记录，不推测具体功能。
- 复制主程序并核对摘要后才确认发布，消费本版草稿并记录模块及历史摘要。编译失败可原样重试，重复构建同一版本保留原日期和内容。请保留历史记录和 `tools/release-state.json`。
- 如需在发布前测试新版，运行 `node tools/release-version.mjs prepare`，然后重新构建隔离驱动和前端。用 `node tests/ui/release-notes.mjs` 检查入口、已读状态和历史版本切换。单独运行 `tools/package.ps1` 不会增加更新记录。

## 生成交付包

1. 完整打包需要主程序、跟踪组件、第三方声明和演练包。`tools/build.ps1` 生成前三项。`tools/test.ps1` 会在演练包缺失时生成它。单独生成可在根目录执行 `cargo run --manifest-path src-tauri/Cargo.toml --locked --example portable_sample`，已有文件时生成器会拒绝覆盖。
2. 按需运行 `python tools/build_fonts.py` 和 `node tools/type-preview.mjs`，准备可选的轻卸圆字体包。Python 依赖版本见[字体脚本](../tools/build_fonts.py)。录制视频还需要 FFmpeg，可将 `FFMPEG` 环境变量设为其可执行文件路径。`node tests/ui/preview.mjs` 使用隔离驱动生成界面预览，详情见[预览脚本](../tests/ui/preview.mjs)。
3. 运行 `.\tools\package.ps1`，随后执行 `.\tools\verify-package.ps1`。前者逐项比对打包文件，后者复核摘要、归档路径、版本、程序与服务配对关系及已知的本机路径。只打源码包时可直接运行 `.\tools\package.ps1 -SourceOnly`。
4. `out/` 顶层只放 `AppZero-Setup-x64.exe`、成品 ZIP 和 `SHA256SUMS.txt`。视频和图片在 `out/previews/`，服务原件、字体、演练样本、便携包首页和授权清单在 `out/staging/`。不要把整个工作目录作为发布包。

根目录 README 的 `<!-- source-only -->` 标记划分使用说明和开发导航。打包时只收录标记前的部分，确保便携包不引用未附带的开发资料。新增文档后运行 `node tools/check-layout.mjs`，如需随便携包分发，请同步调整[打包清单](../tools/package.ps1)和[验包清单](../tools/verify-package.ps1)。

## 准备 GitHub Release

完成发布构建和打包后，在根目录运行 `.\tools\github-assets.ps1`。脚本核对版本、程序、安装包及许可证，在 `out/staging/github/v<版本号>/` 中生成安装程序、便携包、源码包、增强跟踪组件、迁移演练包和对应的 `SHA256SUMS.txt`。这一步只整理本地文件。

发布时请让标签指向与源码包一致的提交，沿用 `v主版本.次版本.修订号` 格式。将该目录中的六个文件附在同一个 Release 中，保留原始文件名供首页下载链接使用。公开前核对草稿中的下载文件、更新日志和签名状态。

AppZero 的原创部分使用 [MITNC-1.0](../LICENSE)（`LicenseRef-MITNC-1.0`）。发布说明请使用“源码公开”，并链接到对应标签下的 `LICENSE`。安装目录中的 `THIRD-PARTY-NOTICES.txt` 包含项目许可全文、版本源码链接和各组件声明。便携包、跟踪组件包及源码包还会单独附上 `LICENSE`。历史发行包保留原许可。
