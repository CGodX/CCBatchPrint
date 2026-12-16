# CCBatchPrint

<p align="center">
  <a href="../../README.md">简体中文</a> ·
  <a href="./README.en.md">English</a> ·
  <a href="./README.zh-TW.md">繁體中文</a> ·
  <a href="./README.ja.md">日本語</a> ·
  <a href="./README.ko.md">한국어</a> ·
  <a href="./README.es.md">Español</a> ·
  <a href="./README.de.md">Deutsch</a> ·
  <b>Français</b>
</p>

> Site web : [https://cgodx.github.io/CCBatchPrint/](https://cgodx.github.io/CCBatchPrint/) · Téléchargements : [GitHub Releases](https://github.com/CGodX/CCBatchPrint/releases)

Outil natif d'impression par lots sous Windows : **Clic droit sur fichiers/dossiers → Tri par glisser-déposer & réglages par fichier (plage de pages, orientation, couleur/gris, imposition flexible 2/4/6/9 en 1) → Aperçu WYSIWYG (saut de page / molette / zoom HD) → Impression en un clic ou export PDF vectoriel fusionné**.

Développé avec Rust + Slint (rendu GPU natif style Fluent, sans WebView) et PDFium.

<p align="center">
  <img src="../assets/main.png" alt="CCBatchPrint Espace principal" width="49%" />
  <img src="../assets/impose.png" alt="CCBatchPrint Imposition par groupes" width="49%" />
</p>

## Fonctionnalités

| Fonctionnalité | Description |
|---|---|
| Intégration Explorateur | **Menu contextuel Windows 11 de 1er niveau** (`IExplorerCommand` + sparse package, sans limite de 15 fichiers), menu classique et « Envoyer vers ». Par utilisateur, sans droits administrateur |
| Instance unique | Regroupe automatiquement les sélections multiples dans une seule fenêtre via tubes nommés |
| Analyse de dossiers | Récursive (désactivable), tri naturel, ignore les fichiers temporaires/cachés et doublons |
| Tri de la file | **Glisser-déposer**, tri par nom / date / type / taille / pages et ajustement `Alt+↑` / `Alt+↓` |
| Formats pris en charge | **PDF**, **Office** (Word / Excel / PPT via Office / WPS / LibreOffice installé avec cache), **Images** (JPG / PNG / BMP / GIF / TIFF / WebP avec rotation EXIF auto), **Texte** (TXT / CSV / LOG / MD avec détection UTF-8 / UTF-16 / GBK) |
| Réglages par fichier | Orientation, couleur/gris, papier, échelle, recto-verso, copies, **pages par feuille (1 / 2 / 4 / 6 / 9 en 1)** |
| Plages de pages | Plages individuelles (`2-4, 7, 10-`, `odd`, `even`) pour PDF, Office et texte |
| Imposition par groupes | Sélectionnez plusieurs fichiers avec **Ctrl/Maj → « Grouper N-up »** pour les combiner sur la même feuille |
| Export PDF vectoriel | Fusionne la file en un seul PDF en préservant les vecteurs en mode couleur |
| Internationalisation | Suit la langue du système automatiquement (8 langues, repli sur l'anglais) avec changement instantané dans la barre d'outils |

## Installation & Compilation

- **Installeur (recommandé)** : exécutez `CCBatchPrint-<version>-win-x64-setup.exe`.
- **Portable** : décompressez `CCBatchPrint-<version>-win-x64.zip` et lancez `ccbatchprint.exe`.

```powershell
powershell -File scripts/fetch-pdfium.ps1
cargo test -p ccbatchprint
cargo run
powershell -File scripts/build-release.ps1
```
