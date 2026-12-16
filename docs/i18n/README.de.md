# CCBatchPrint

<p align="center">
  <a href="../../README.md">简体中文</a> ·
  <a href="./README.en.md">English</a> ·
  <a href="./README.zh-TW.md">繁體中文</a> ·
  <a href="./README.ja.md">日本語</a> ·
  <a href="./README.ko.md">한국어</a> ·
  <a href="./README.es.md">Español</a> ·
  <b>Deutsch</b> ·
  <a href="./README.fr.md">Français</a>
</p>

> Website: [https://cgodx.github.io/CCBatchPrint/](https://cgodx.github.io/CCBatchPrint/) · Downloads: [GitHub Releases](https://github.com/CGodX/CCBatchPrint/releases)

Natives Windows-Stapeldruck-Tool: **Rechtsklick auf Dateien/Ordner → Drag-and-Drop-Sortierung & Einzeldatei-Einstellungen (Seitenbereich, Ausrichtung, Farbe/Graustufen, flexibles 2/4/6/9-auf-1-Gruppieren) → WYSIWYG-Vorschau (Seitensprung / Scrollrad / HD-Zoom) → Ein-Klick-Druck oder verlustfreier Vektor-PDF-Export**.

Entwickelt mit Rust + Slint (natives Fluent-GPU-Rendering ohne WebView) und PDFium.

<p align="center">
  <img src="../assets/main.png" alt="CCBatchPrint Arbeitsbereich" width="49%" />
  <img src="../assets/impose.png" alt="CCBatchPrint Gruppen-Ausschießen" width="49%" />
</p>

## Funktionen

| Funktion | Beschreibung |
|---|---|
| Explorer-Integration | **Windows-11-Kontextmenü erster Ebene** (`IExplorerCommand` + Sparse Package, ohne 15-Dateien-Grenze), klassisches Menü und „Senden an“. Pro Benutzer ohne Admin-Rechte |
| Einzelinstanz | Führt Mehrfachauswahlen über Named Pipes automatisch in einem Fenster zusammen |
| Ordner-Scan | Rekursiv (umschaltbar), natürliche Sortierung, überspringt temporäre/versteckte Dateien und Duplikate |
| Warteschlange | **Drag-and-Drop-Sortierung**, Sortierung nach Name / Datum / Typ / Größe / Seiten sowie `Alt+↑` / `Alt+↓` |
| Unterstützte Formate | **PDF**, **Office** (Word / Excel / PPT via installiertem Office / WPS / LibreOffice mit Cache), **Bilder** (JPG / PNG / BMP / GIF / TIFF / WebP mit EXIF-Drehung), **Text** (TXT / CSV / LOG / MD mit UTF-8 / UTF-16 / GBK-Erkennung) |
| Einzeldatei-Optionen | Ausrichtung, Farbe/Graustufen, Papier, Skalierung, Duplex, Kopien, **Seiten pro Blatt (1 / 2 / 4 / 6 / 9 auf 1)** |
| Seitenbereiche | Individuelle Bereiche (`2-4, 7, 10-`, `odd`, `even`) für PDF, Office und Text |
| Flexibles Gruppen-Ausschießen | Dateien mit **Strg/Umschalt wählen → „N-up-Gruppe“**, um beliebige Dateien auf einem Blatt zu kombinieren |
| Vektor-PDF-Export | Exportiert die gesamte Warteschlange als kombinierte PDF unter Beibehaltung der Vektorqualität |
| Mehrsprachigkeit | Folgt automatisch der Systemsprache (8 Sprachen, Fallback Englisch) mit Sofortumschaltung in der Symbolleiste |

## Installation & Build

- **Installer (empfohlen)**: `CCBatchPrint-<version>-win-x64-setup.exe` ausführen.
- **Portabel**: `CCBatchPrint-<version>-win-x64.zip` entpacken und `ccbatchprint.exe` starten.

```powershell
powershell -File scripts/fetch-pdfium.ps1
cargo test -p ccbatchprint
cargo run
powershell -File scripts/build-release.ps1
```
