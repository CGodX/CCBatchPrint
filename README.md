# CCBatchPrint 批量打印

> 官网：[https://cgodx.github.io/CCBatchPrint/](https://cgodx.github.io/CCBatchPrint/) · 下载：[GitHub Releases](https://github.com/CGodX/CCBatchPrint/releases)

Windows 原生批量打印工具：**右键文件 / 文件夹 → 拖拽排序 & 逐文件配置（页码范围、横竖版、彩色黑白、灵活分组 2/4 合 1 拼版）→ 所见即所得预览（页码直跳 / 滚轮翻页 / 高清缩放）→ 一键打印或矢量导出合并 PDF**。

Rust + Slint（Fluent 风格原生渲染，无 WebView），PDF 渲染与导出使用 PDFium。

<p align="center">
  <img src="./docs/assets/main.png" alt="CCBatchPrint 主工作台" width="49%" />
  <img src="./docs/assets/impose.png" alt="CCBatchPrint 发票分组拼版" width="49%" />
</p>

## 功能

| 功能 | 说明 |
|---|---|
| 资源管理器集成 | **Win11 一级右键菜单**（`IExplorerCommand` + 稀疏包，一次拿到全部选中项、无 15 个文件限制，只对可打印文件/文件夹显示）；经典右键菜单（Win10 /「显示更多选项」）；「发送到」。全部为当前用户级别，无需管理员 |
| 单实例合并 | 经典菜单多选时每个文件各起一个进程，自动通过命名管道合并到同一窗口 |
| 文件夹扫描 | 递归子目录（可关闭），自然排序（1, 2, 10），跳过 `~$` 临时文件和隐藏文件，自动去重 |
| 列表排序 | 支持**鼠标直接拖拽排序**（带插入指示线）、按名称 / 修改时间 / 类型 / 大小 / 页数升降序排列，以及 `Alt+↑` / `Alt+↓` 微调；排序顺序同时决定打印和合并 PDF 顺序 |
| 支持格式 | **PDF**；**Office**（Word / Excel / PPT，调用本机已安装的 Office / WPS / LibreOffice 后台转 PDF 并缓存；未检测到可用 Office 软件时仅提示，不推荐具体软件）；**图片**（JPG / PNG / BMP / GIF / TIFF / WebP，自动按 EXIF 旋转）；**文本**（TXT / CSV / LOG / MD，自动识别 UTF-8 / UTF-16 / GBK） |
| 逐文件设置 | 方向（自动 / 纵向 / 横向）、颜色（彩色 / 黑白）、纸张（A4 / A3 / A5 / Letter / 打印机默认）、缩放（适应 / 铺满 / 实际大小）、单双面、份数、**每张版数（1 / 2 / 4 / 6 / 9 合 1）**；可多选批量修改，可存为默认 |
| 页码范围 | PDF / Office / 文本支持单独设置页码范围（如 `2-4, 7, 10-`、`奇数`、`偶数`，留空为全部），列表直接显示已选页数与配置摘要 |
| 灵活分组拼版（发票场景） | 既支持单文件内部 2/4/6/9 合 1，也支持 **Ctrl/Shift 选中任意多个文件点击「合并拼版」**，只把选中的文件拼到同一组纸上（可同时存在多个独立拼版组与独立文件），彩色分组条直观区分，随时可「取消拼版」 |
| 导出合并 PDF | 内置「导出 PDF」，按列表顺序与页码范围、拼版设置合并输出；PDF 页面保留矢量，选黑白时栅格化为灰度 |
| 预览 | 使用所选打印机的真实纸张尺寸和不可打印边距；黑白设置下预览即灰度；超出可打印区域的部分标红 |
| 打印 | 驱动 DEVMODE + 程序灰度化双保险；双面 + 多份 + 奇数张自动插空白页 |

## 安装与使用

### 安装版（推荐）
运行 `CCBatchPrint-<版本>-win-x64-setup.exe`，安装到 `C:\Program Files\CCBatchPrint`。
安装完成后首次启动会自动为当前用户注册右键菜单（同一台电脑其他用户首次启动也会自动注册）；卸载时自动清理。

### 绿色版
解压 `CCBatchPrint-<版本>-win-x64.zip`，运行 `ccbatchprint.exe`，点右上角「安装右键菜单」（再点一次可移除）。程序目录移动后需重新安装右键菜单。

### 快捷键与命令行
- 快捷键：`Delete` 移除选中，`Alt+↑` / `Alt+↓` 调整顺序，`←` / `→` / `PageUp` / `PageDown` 翻张，`Ctrl+A` 全选，双击文件用默认程序打开。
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

推送 `v*` 标签到 GitHub 时，`.github/workflows/release.yml` 会自动运行测试并打包发布 Windows zip 与 NSIS 安装程序。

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
- [ ] PDF 矢量直打（Windows）、拖拽排序、水印/页眉页脚、打印预设方案
