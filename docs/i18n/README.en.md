# CCBatchPrint

<p align="center">
  <a href="../../README.md">简体中文</a> ·
  <b>English</b> ·
  <a href="./README.zh-TW.md">繁體中文</a> ·
  <a href="./README.ja.md">日本語</a> ·
  <a href="./README.ko.md">한국어</a> ·
  <a href="./README.es.md">Español</a> ·
  <a href="./README.de.md">Deutsch</a> ·
  <a href="./README.fr.md">Français</a>
</p>

> Website: [https://cgodx.github.io/CCBatchPrint/](https://cgodx.github.io/CCBatchPrint/) · Downloads: [GitHub Releases](https://github.com/CGodX/CCBatchPrint/releases)

Native Windows batch printing tool: **Right-click files/folders → Drag to reorder & configure per file (page range, orientation, color/grayscale, flexible 2/4/6/9-up group imposition) → WYSIWYG preview (page jump / wheel scroll / HD zoom) → One-click print or lossless vector merged PDF export**.

Built with Rust + Slint (native Fluent-style GPU rendering, no WebView) and PDFium for PDF rendering and export.

<p align="center">
  <img src="../assets/main.png" alt="CCBatchPrint Main Workbench" width="49%" />
  <img src="../assets/impose.png" alt="CCBatchPrint Flexible N-up Group Imposition" width="49%" />
</p>

## Features

| Feature | Description |
|---|---|
| Explorer Integration | **Windows 11 top-level context menu** (`IExplorerCommand` + sparse package, receives all selected items at once with no 15-file limit); Classic context menu (Win10 / "Show more options"); "Send to". Per-user registration, no admin required |
| Single-Instance Merge | Automatically merges multiple processes spawned by classic multi-select into one window via named pipes |
| Folder Scanning | Recursive subfolder scanning (toggleable), natural sorting (1, 2, 10), skips `~$` temp and hidden files, automatic deduplication |
| Queue Reordering | **Drag-and-drop reordering** with insertion indicator, sort by name / modified / type / size / pages (asc/desc), and `Alt+↑` / `Alt+↓` nudging; queue order controls both printing and merged PDF export |
| Supported Formats | **PDF**; **Office** (Word / Excel / PPT via locally installed Office / WPS / LibreOffice with caching); **Images** (JPG / PNG / BMP / GIF / TIFF / WebP with auto EXIF orientation); **Text** (TXT / CSV / LOG / MD with auto UTF-8 / UTF-16 / GBK detection) |
| Per-File Settings | Orientation (Auto / Portrait / Landscape), Color (Color / Grayscale), Paper (A4 / A3 / A5 / Letter / Printer Default), Scale (Fit / Fill / Actual Size), Duplex, Copies, **Pages per Sheet (1 / 2 / 4 / 6 / 9-up)**; multi-select batch edit and save as default |
| Page Ranges | Per-file page ranges for PDF / Office / Text (e.g., `2-4, 7, 10-`, `odd`, `even`, empty = all) with live selected page counts |
| Flexible Group Imposition | Supports both single-file N-up and **selecting any files with Ctrl/Shift → "Group N-up"** to combine them onto shared sheets with color-coded group bars; ungroup anytime |
| Vector Merged PDF Export | Built-in "Export PDF" preserving queue order, page ranges, and N-up layouts; keeps vector fidelity for PDFs in color mode and rasterizes grayscale in monochrome mode |
| WYSIWYG Preview | Uses real printer paper dimensions and unprintable margins; grayscale preview in mono mode; highlights overflow in red |
| Reliable Printing | Dual grayscale assurance (driver DEVMODE + 8-bit grayscale bitmap); automatically inserts blank pages for odd-sheet duplex multi-copy jobs |
| Internationalization | Follows system language automatically (supports 8 languages: zh-CN, en, zh-TW, ja, ko, es, de, fr; falls back to English) with instant in-app switching |

## Installation & Usage

### Installer (Recommended)
Run `CCBatchPrint-<version>-win-x64-setup.exe` to install to `C:\Program Files\CCBatchPrint`.
You can opt in/out of Explorer context menu integration during installation; uninstalling removes all registrations cleanly.

### Portable
Extract `CCBatchPrint-<version>-win-x64.zip`, launch `ccbatchprint.exe`, and click "Install Context Menu" in the top-right corner (click again to remove). Reinstall if you move the folder.

### Shortcuts & CLI
- Shortcuts: `Delete` remove selected, `Alt+↑` / `Alt+↓` reorder, `←` / `→` / `PageUp` / `PageDown` flip sheets, `Ctrl+A` select all, double-click to open file in default app.
- CLI:
  ```
  ccbatchprint.exe [files or folders...]   # Open and enqueue (merges into running instance)
  ccbatchprint.exe --install               # Register context menu + SendTo
  ccbatchprint.exe --uninstall             # Unregister
  ```
- Config: `%APPDATA%\CCBatchPrint\config\config.toml`; Office cache: `%LOCALAPPDATA%\CCBatchPrint\cache\office`; Crash log: `%TEMP%\ccbatchprint-crash.log`.

## Build from Source

Requires Rust (MSVC toolchain); building the installer requires NSIS 3 (`makensis.exe` in PATH or `vendor/nsis`).

```powershell
powershell -File scripts/fetch-pdfium.ps1     # First time: download pdfium.dll to vendor/pdfium
cargo test -p ccbatchprint                    # Unit tests
cargo run                                     # Dev run
powershell -File scripts/build-package.ps1    # Build Win11 sparse package
powershell -File scripts/build-release.ps1    # Release build: dist/CCBatchPrint, zip & NSIS setup
```
