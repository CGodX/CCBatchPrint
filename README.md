<div align="center">

<img src="./docs/assets/logo.svg" width="76" height="76" alt="" />

# CCBatchPrint

<p align="center">
  <b>简体中文</b> ·
  <a href="./docs/i18n/README.en.md">English</a> ·
  <a href="./docs/i18n/README.zh-TW.md">繁體中文</a> ·
  <a href="./docs/i18n/README.ja.md">日本語</a> ·
  <a href="./docs/i18n/README.ko.md">한국어</a> ·
  <a href="./docs/i18n/README.es.md">Español</a> ·
  <a href="./docs/i18n/README.de.md">Deutsch</a> ·
  <a href="./docs/i18n/README.fr.md">Français</a>
</p>

**Windows 批量打印与 PDF 拼版工具**

把 PDF、Office 文档、图片和文本排进一个队列，逐份选页、分组拼版，再打印或导出 PDF。

[![最新稳定版](https://img.shields.io/github/v/release/CGodX/CCBatchPrint?style=for-the-badge&logo=github&label=Release&color=2563eb)](https://github.com/CGodX/CCBatchPrint/releases/latest)
[![累计下载次数](https://img.shields.io/github/downloads/CGodX/CCBatchPrint/total?style=for-the-badge&color=blue)](https://github.com/CGodX/CCBatchPrint/releases)
[![Windows 构建与测试](https://img.shields.io/github/actions/workflow/status/CGodX/CCBatchPrint/ci.yml?branch=main&style=for-the-badge&logo=githubactions&logoColor=white&label=Windows%20CI)](https://github.com/CGodX/CCBatchPrint/actions/workflows/ci.yml)
[![MIT 开源许可](https://img.shields.io/badge/license-MIT-0f766e?style=for-the-badge)](./LICENSE)

[**下载 Windows x64**](https://github.com/CGodX/CCBatchPrint/releases/latest)　·　[官网与下载统计](https://cgodx.github.io/CCBatchPrint/)　·　[合并拼版](https://cgodx.github.io/CCBatchPrint/#merge)　·　[试卷分割](https://cgodx.github.io/CCBatchPrint/#split)　·　[问题反馈](https://github.com/CGodX/CCBatchPrint/issues)

</div>

[![CCBatchPrint 混合打印队列，研学手册只选第 1、3 页](./docs/assets/main.png)](./docs/assets/main.png)

## 三步打印一批材料

1. **添加文件**　从资源管理器或聊天窗口拖入材料，或按 `Ctrl+V` 粘贴。也可以右键文件夹，一次加入其中的文档。
2. **设置页面**　例如，给研学手册填写页码 `1, 3`，只打印第 1、3 页。按住 `Ctrl` 选中两张费用凭证，点击「合并拼版」，把它们排在一张纸上。
3. **核对并输出**　拖动队列调整顺序，检查预览中的纸张方向和边距。可以打印全部、打印选中项，或将材料按顺序合并为一个 PDF。

[![交通凭证 PDF 和住宿凭证图片合印在一张 A4 纸上，报销单单独输出](./docs/assets/impose.png)](./docs/assets/impose.png)

## v0.3.1 安装目录修复

重装或升级安装版时，安装向导会优先沿用上次的安装目录。若主记录缺失，会尝试读取 Windows 卸载记录。仍可手动更改目录或通过 `/D=` 指定路径。

已安装 v0.3.0 的用户可以点击右上角「检查更新」升级，无需先卸载。

### v0.3.0 更新

| 操作 | 新体验 |
| --- | --- |
| 整理队列 | `Ctrl+D` 复制任务，`Ctrl+Z` 撤销队列操作，`Esc` 取消选择。正常退出后可恢复队列。 |
| 选择页面 | 点击「奇数页」或「偶数页」直接填入，点击输入框内的 × 恢复全部页。越界的范围会阻止输出。 |
| 检查拼版 | 取消拼版恢复每张 1 页。只选中组内部分文件时，提交前会提示实际输出范围。 |
| 预览与输出 | 缓存最近预览的图片，减少来回切换时的等待。支持失败项重试和仅导出选中任务。 |
| 更新软件 | 启动时自动检查，确认后下载并校验。使用 v0.2.1 或更早版本请先从 [Releases](https://github.com/CGodX/CCBatchPrint/releases/latest) 手动升级。 |

## 选择下载包

适用于 Windows 10 / 11 x64。下载统计来自 GitHub Releases 的附件下载次数，包含重复下载。

| 版本 | 适用场景 | 使用方式 |
| --- | --- | --- |
| [安装版 · EXE](https://cgodx.github.io/CCBatchPrint/#download) | 固定办公电脑 | 运行 `-setup.exe`，按需勾选资源管理器右键菜单。 |
| [绿色版 · ZIP](https://cgodx.github.io/CCBatchPrint/#download) | 免安装使用 | 完整解压后运行 `ccbatchprint.exe`，保留同目录下的 DLL 文件。 |

> 文档在本机处理。Word、Excel、PowerPoint 等文件需要本机安装 Microsoft Office、WPS 或 LibreOffice。没有打印机也可以预览和导出 PDF。

<details>
<summary><strong>查看支持格式、打印设置和系统集成</strong></summary>

| 功能 | 说明 |
|---|---|
| 资源管理器集成 | **Win11 一级右键菜单**（`IExplorerCommand` + 稀疏包，一次拿到全部选中项、无 15 个文件限制，只对可打印文件/文件夹显示）；经典右键菜单（Win10 /「显示更多选项」）；「发送到」。全部为当前用户级别，无需管理员 |
| 单实例合并 | 经典菜单多选时每个文件各起一个进程，自动通过命名管道合并到同一窗口 |
| 文件夹扫描 | 递归子目录（可关闭），自然排序（1, 2, 10），跳过 `~$` 临时文件和隐藏文件，自动去重 |
| 列表排序 | 支持**鼠标直接拖拽排序**（带插入指示线）、按名称 / 修改时间 / 类型 / 大小 / 页数升降序排列，以及 `Alt+↑` / `Alt+↓` 微调；排序顺序同时决定打印和合并 PDF 顺序 |
| 支持格式 | **PDF**；**Office**（Word / Excel / PPT，调用本机已安装的 Office / WPS / LibreOffice 后台转 PDF 并缓存；未检测到可用 Office 软件时仅提示，不推荐具体软件）；**图片**（JPG / PNG / BMP / GIF / TIFF / WebP，自动按 EXIF 旋转）；**文本**（TXT / CSV / LOG / MD，自动识别 UTF-8 / UTF-16 / GBK） |
| 逐文件设置 | 方向（自动 / 纵向 / 横向）、颜色（彩色 / 黑白）、纸张（A4 / A3 / A5 / Letter / 打印机默认）、缩放（适应 / 铺满 / 实际大小）、单双面、份数、**每张版数（1 / 2 / 4 / 6 / 9 合 1）**；可多选批量修改，可存为默认 |
| 页码范围 | PDF / Office / 文本支持单独设置页码范围（如 `2-4, 7, 10-`、`奇数`、`偶数`，留空为全部），点击「奇数页」「偶数页」直接填入，点输入框内的 × 恢复全部页。超出范围会停止输出 |
| 灵活分组拼版（发票场景） | 既支持单文件内部 2/4/6/9 合 1，也支持 **Ctrl/Shift 选中任意多个文件点击「合并拼版」**，只把选中的文件拼到同一组纸上（可同时存在多个独立拼版组与独立文件），彩色分组条直观区分，取消拼版后恢复每张 1 页和各文件原来的其他设置 |
| 导出合并 PDF | 可选全部或选中任务。默认按预览布局每项导出一份，可勾选保留单版彩色 PDF 原页面大小。黑白模式栅格化为灰度 |
| 预览 | 使用所选打印机的真实纸张尺寸和不可打印边距；黑白设置下预览即灰度；超出可打印区域的部分标红 |
| 打印 | 驱动 DEVMODE + 程序灰度化双保险；双面 + 多份 + 奇数张自动插空白页 |

</details>

## 使用说明

### 拖入或粘贴文件
从资源管理器或聊天窗口把文件拖到主窗口，或复制后按 `Ctrl+V` 粘贴。支持多选、文件夹和每行一个的绝对路径，文件夹沿用「包含子文件夹」设置。聊天工具提供的虚拟附件会临时保存到本机，单个上限 512 MiB。若聊天工具只提供消息链接，请先下载附件。请以普通用户权限运行，避免 Windows 阻止跨权限拖拽。

### 粘贴截图与试卷分栏

截图后在文件队列中按 `Ctrl+V`，图片会加入队列并自动选中。支持剪贴板 PNG 和 Windows 位图。和虚拟附件一样，保留在队列中的截图会随上次队列保存在本机。

选中 PDF、图片或已转换的 Office 文件，在「页面分栏」中选择两栏、三栏或四栏。程序逐页寻找栏间留白，找不到时按等宽切分。页码按拆分后从左到右的顺序计算，例如第二个原页的三栏对应第 4 至 6 页。选择「整页」可恢复。

单选文件后点击「调整分割线」，在原页上左右拖动蓝线。可应用到本页，或用同一组比例覆盖全文。选择「恢复自动识别」后再应用即可撤销手动位置。分栏 PDF 按排版以位图导出，无法选择原始文字。原文件不变。

### 队列与输出
多选时只同步改动的设置。页码范围只作用于选中的多页文档。选中拼版成员打印、导出或复制会包含整组。输出前若涉及未选中的成员，会显示确认提示。文件仍在转换时可以取消等待。遇到失败项，只有确认跳过相关文件和整组拼版后才继续。点击「重试失败项」会重新检查并选中失败项，请核对后再提交。

一次打印达到 10 个文件、累计 10 份或预计用纸 10 张时会请求确认。预计用纸按当前拼版、份数和单双面计算，实际用纸受打印机驱动影响。「已发送」表示已提交到系统打印队列。

正常退出时在 `%LOCALAPPDATA%\CCBatchPrint\data\workspace` 中保存上一份队列。普通文件只保存路径和任务信息，队列内的虚拟附件会保留本地副本。下次启动可以选择恢复。要移除已保存的队列及附件，请恢复后清空队列并退出。

### 检查更新
从 v0.5.2 起，安装版和绿色版支持增量更新。发布时会为最近三个正式版分别生成直达新版的补丁。程序只下载匹配当前版本和安装方式、且不超过完整包大小 60% 的补丁。缺少补丁、本地程序文件已变化或合成校验失败时，自动改用完整包。旧版首次升级到 v0.5.2 仍需下载完整包。

更新包和补丁均支持分段并发下载。中断或取消后，再次下载同一文件可复用缓存。服务器不支持分段时会改用普通下载。手动安装请用 `-setup.exe` 或 `.zip` 文件，`.delta` 文件由程序自动处理。

启动时后台检查 GitHub Releases 稳定版。确认当前为最新版后 24 小时内跳过自动检查，仍可手动检查。右上角提示可用更新，下载可取消、重试。程序会核对 SHA-256 并在退出前保存队列。安装版等待安装向导结束并核对版本。绿色版在替换失败或新窗口启动异常时尝试回滚。升级重启后恢复队列，不会自动打印。

### 快捷键与命令行
- 快捷键：`Ctrl+A` 全选，`Esc` 取消选择，`Delete` 移除选中，`Ctrl+D` 复制任务，`Ctrl+Z` 撤销最近的队列操作（最多 10 次），`Alt+↑` / `Alt+↓` 调整顺序，`←` / `→` / `PageUp` / `PageDown` 翻张，双击文件用默认程序打开。
- 命令行：
  ```
  ccbatchprint.exe [文件或文件夹...]   # 打开并加入列表（已运行则合并到现有窗口）
  ccbatchprint.exe --install           # 安装右键菜单 + 发送到
  ccbatchprint.exe --uninstall         # 移除
  ```
- 配置保存在 `%APPDATA%\CCBatchPrint\config\config.toml`；Office 转换缓存在 `%LOCALAPPDATA%\CCBatchPrint\cache\office`；崩溃日志写入 `%TEMP%\ccbatchprint-crash.log`。

## 构建

需要 Rust（MSVC 工具链）；构建安装包需 NSIS 3（`makensis.exe`，可在 PATH 或 `vendor/nsis`）。

```powershell
powershell -File scripts/fetch-pdfium.ps1     # 首次：下载 pdfium.dll 到 vendor/pdfium
cargo test -p ccbatchprint                    # 单元测试（页码范围、拼版算法）
cargo run                                     # 开发运行（build.rs 自动复制 pdfium.dll、嵌入图标与版本信息）
powershell -File scripts/build-package.ps1    # 生成稀疏包 target/CCBatchPrint.ShellExtension.msix
powershell -File scripts/build-release.ps1    # 发布：生成 dist/CCBatchPrint、绿色 zip 与 NSIS 安装包
cargo run -p icongen --release                # 修改 assets/icon*.svg 后重新生成所有图标
```

推送 `v*` 标签到 GitHub 时，`.github/workflows/release.yml` 会自动运行测试并发布 Windows ZIP、NSIS 安装程序和通过还原校验的增量补丁。要在本机生成补丁，请在 Windows 上使用 PowerShell 7 和已登录的 GitHub CLI 运行 `pwsh -File scripts/build-release.ps1 -Deltas`。

## 代码结构

```
ui/app.slint          界面（三栏：文件队列 / 预览 / 设置）
assets/               图标源文件（SVG）与生成的 icon.ico
package/              Win11 稀疏包清单与 logo
shellext/             Win11 右键菜单扩展 DLL（IExplorerCommand）
installer/            NSIS 安装脚本（ccbatchprint.nsi）
tools/icongen/        SVG → ICO/PNG 图标生成工具
src/main.rs           入口与命令行
src/app.rs            界面状态与交互逻辑
src/app/              队列、分组、预览、输出与工作区恢复
src/transfer.rs       Windows 剪贴板和拖放，配合 transfer.cpp
src/update.rs         检查版本、下载校验与升级
src/worker.rs         后台线程：独占 PDFium，负责页数、排版、预览、打印、导出 PDF
src/plan.rs           统一排版引擎（1 版 / N 合 1 / 跨文件拼版，预览、打印、导出共用）
src/export.rs         合并导出 PDF（PDF 页面矢量复制/XObject 拼版）
src/office.rs         Office 转 PDF（Office COM / WPS COM / LibreOffice + 本地缓存）
src/pagerange.rs      页码范围解析（2-4,7,10- / 奇数 / 偶数）
src/render.rs         PDF / 图片 / 文本加载与渲染
src/layout.rs         纸张几何与缩放计算
src/printer.rs        打印机枚举、DEVMODE、GDI 打印
src/scan.rs           文件夹扫描
src/shell.rs          右键菜单（Win11 稀疏包 + 经典菜单 + 发送到）
src/ipc.rs            单实例 + 命名管道
src/config.rs         配置持久化
src/devcli.rs         开发自测命令（--dev-*）
```

## 路线图

- [x] `IExplorerCommand` 外壳扩展：进 Win11 一级右键菜单、无 15 文件限制
- [x] 页码范围、列表排序、N 合 1 拼版（含跨文件拼版）、导出合并 PDF、Office 转换、Windows 安装包、GitHub Actions
- [ ] 跨平台：macOS / Linux（CUPS 打印后端、Unix socket 单实例、`.dmg` / `.deb` / `.rpm` / AppImage、Finder 快速操作与 Linux 文件管理器菜单）
- [ ] PDF 矢量直打（Windows）、水印/页眉页脚、打印预设方案
