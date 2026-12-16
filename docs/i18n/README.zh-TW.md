# CCBatchPrint 批次列印

<p align="center">
  <a href="../../README.md">简体中文</a> ·
  <a href="./README.en.md">English</a> ·
  <b>繁體中文</b> ·
  <a href="./README.ja.md">日本語</a> ·
  <a href="./README.ko.md">한국어</a> ·
  <a href="./README.es.md">Español</a> ·
  <a href="./README.de.md">Deutsch</a> ·
  <a href="./README.fr.md">Français</a>
</p>

> 官網：[https://cgodx.github.io/CCBatchPrint/](https://cgodx.github.io/CCBatchPrint/) · 下載：[GitHub Releases](https://github.com/CGodX/CCBatchPrint/releases)

Windows 原生批次列印工具：**右鍵檔案 / 資料夾 → 拖曳排序 & 逐檔設定（頁碼範圍、直橫向、彩色黑白、自由分組 2/4/6/9 合 1 拼版）→ 所見即所得預覽（頁碼直跳 / 滾輪翻頁 / 高畫質縮放）→ 一鍵列印或向量匯出合併 PDF**。

Rust + Slint（Fluent 風格原生算繪，無 WebView），PDF 算繪與匯出採用 PDFium。

<p align="center">
  <img src="../assets/main.png" alt="CCBatchPrint 主工作台" width="49%" />
  <img src="../assets/impose.png" alt="CCBatchPrint 分組拼版" width="49%" />
</p>

## 功能特色

| 功能 | 說明 |
|---|---|
| 檔案總管整合 | **Win11 主右鍵選單**（`IExplorerCommand` + 稀疏封裝，無 15 檔案限制）；傳統右鍵選單；「傳送到」。皆為目前使用者層級，免系統管理員權限 |
| 單一執行個體合併 | 傳統選單多選時自動透過命名管道合併至同一視窗 |
| 資料夾掃描 | 遞迴子目錄（可關閉）、自然排序、自動略過暫存與隱藏檔、自動去重 |
| 清單排序 | 支援**滑鼠拖曳排序**、按名稱 / 修改時間 / 類型 / 大小 / 頁數升降序，以及 `Alt+↑` / `Alt+↓` 微調 |
| 支援格式 | **PDF**；**Office**（Word / Excel / PPT，呼叫本機已安裝 Office / WPS / LibreOffice 轉 PDF 並快取）；**圖片**（JPG / PNG / BMP / GIF / TIFF / WebP，自動 EXIF 旋轉）；**文字**（TXT / CSV / LOG / MD，自動識別 UTF-8 / UTF-16 / GBK） |
| 逐檔設定 | 方向、色彩、紙張、縮放、單雙面、份數、**每張版數（1 / 2 / 4 / 6 / 9 合 1）**；支援多選批次修改與儲存預設 |
| 頁碼範圍 | PDF / Office / 文字支援獨立頁碼範圍（如 `2-4, 7, 10-`、`奇數`/`odd`、`偶數`/`even`） |
| 自由分組拼版 | 支援 **Ctrl/Shift 選取多個檔案點擊「合併拼版」**，彩色分組條直覺區分，隨時可「取消拼版」 |
| 匯出合併 PDF | 按清單順序、頁碼範圍與拼版配置輸出單一 PDF，彩色模式保留向量清晰度 |
| 多語言介面 | 預設跟隨系統語言（支援 8 國語言，未知語言回退英文），頂部工具列可即時切換免重啟 |

## 安裝與使用

- **標準安裝版（推薦）**：執行 `CCBatchPrint-<版本>-win-x64-setup.exe`，安裝精靈可勾選是否註冊右鍵選單，解除安裝自動清理。
- **免安裝可攜版**：解壓 `CCBatchPrint-<版本>-win-x64.zip`，執行 `ccbatchprint.exe`，右上角可隨時開關右鍵選單。
- **快捷鍵**：`Delete` 移除、`Alt+↑/↓` 排序、`←/→/PageUp/PageDown` 翻頁、`Ctrl+A` 全選、雙擊以預設程式開啟。

## 建置方式

```powershell
powershell -File scripts/fetch-pdfium.ps1
cargo test -p ccbatchprint
cargo run
powershell -File scripts/build-release.ps1
```
