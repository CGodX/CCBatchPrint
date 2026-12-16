# CCBatchPrint 一括印刷

<p align="center">
  <a href="../../README.md">简体中文</a> ·
  <a href="./README.en.md">English</a> ·
  <a href="./README.zh-TW.md">繁體中文</a> ·
  <b>日本語</b> ·
  <a href="./README.ko.md">한국어</a> ·
  <a href="./README.es.md">Español</a> ·
  <a href="./README.de.md">Deutsch</a> ·
  <a href="./README.fr.md">Français</a>
</p>

> 公式サイト：[https://cgodx.github.io/CCBatchPrint/](https://cgodx.github.io/CCBatchPrint/) · ダウンロード：[GitHub Releases](https://github.com/CGodX/CCBatchPrint/releases)

Windows ネイティブ一括印刷ツール：**ファイル/フォルダを右クリック → ドラッグ並替＆ファイル別設定（ページ範囲、縦横、カラー/白黒、自由グループ 2/4/6/9 in 1 割付）→ 見たままプレビュー（ページ指定・ホイール送り・高精細ズーム）→ ワンクリック印刷またはベクター結合 PDF 書き出し**。

Rust + Slint（Fluent スタイル GPU ネイティブ描画、WebView 不使用）と PDFium で構築されています。

<p align="center">
  <img src="../assets/main.png" alt="CCBatchPrint メイン画面" width="49%" />
  <img src="../assets/impose.png" alt="CCBatchPrint グループ割付" width="49%" />
</p>

## 主な機能

| 機能 | 説明 |
|---|---|
| エクスプローラー統合 | **Win11 トップ右クリックメニュー**（`IExplorerCommand` + スパースパッケージ、15ファイル制限なし）、クラシックメニュー、「送る」。ユーザー単位で管理者権限不要 |
| 単一インスタンス統合 | クラシックメニューでの複数選択時も名前付きパイプで1つのウィンドウに自動統合 |
| フォルダスキャン | サブフォルダ再帰取得（切替可）、自然順ソート、一時/隠しファイル除外、重複排除 |
| キュー並替 | **ドラッグ＆ドロップ並替**、名前/更新日時/種類/サイズ/ページ数ソート、`Alt+↑` / `Alt+↓` 移動 |
| 対応フォーマット | **PDF**、**Office**（Word / Excel / PPT を導入済み Office / WPS / LibreOffice で PDF 変換＆キャッシュ）、**画像**（JPG / PNG / BMP / GIF / TIFF / WebP、EXIF 自動回転）、**テキスト**（TXT / CSV / LOG / MD、UTF-8 / UTF-16 / GBK 自動判別） |
| ファイル別設定 | 向き、カラー/白黒、用紙、拡大縮小、両面、部数、**割付（1 / 2 / 4 / 6 / 9 in 1）**。複数選択一括変更・既定値保存に対応 |
| ページ範囲 | PDF / Office / テキストごとに `2-4, 7, 10-`、`odd`、`even` などを指定可能 |
| 自由グループ割付 | **Ctrl/Shift で複数ファイルを選択し「グループ割付」**で1枚の用紙にまとめて印刷・書き出し |
| ベクター結合 PDF 書き出し | キュー順・ページ範囲・割付を反映して単一 PDF を出力（カラー時はベクター品質を維持） |
| 多言語対応 | OS の言語に自動追従（8言語対応、未対応言語は英語フォールバック）、ツールバーから再起動なしで即切替 |

## インストールと使い方

- **インストーラー版（推奨）**：`CCBatchPrint-<version>-win-x64-setup.exe` を実行。右クリックメニューの登録可否を選択可能。
- **ポータブル版**：`CCBatchPrint-<version>-win-x64.zip` を解凍して `ccbatchprint.exe` を起動。右上のボタンで右クリックメニューをいつでも切替可能。

## ソースからビルド

```powershell
powershell -File scripts/fetch-pdfium.ps1
cargo test -p ccbatchprint
cargo run
powershell -File scripts/build-release.ps1
```
