# CCBatchPrint

<p align="center">
  <a href="../../README.md">简体中文</a> ·
  <a href="./README.en.md">English</a> ·
  <a href="./README.zh-TW.md">繁體中文</a> ·
  <a href="./README.ja.md">日本語</a> ·
  <a href="./README.ko.md">한국어</a> ·
  <b>Español</b> ·
  <a href="./README.de.md">Deutsch</a> ·
  <a href="./README.fr.md">Français</a>
</p>

> Sitio web: [https://cgodx.github.io/CCBatchPrint/](https://cgodx.github.io/CCBatchPrint/) · Descargas: [GitHub Releases](https://github.com/CGodX/CCBatchPrint/releases)

Herramienta nativa de impresión por lotes para Windows: **Clic derecho en archivos/carpetas → Arrastra para ordenar y configura por archivo (rango de páginas, orientación, color/grises, imposición flexible 2/4/6/9 en 1) → Vista previa WYSIWYG (salto de página / rueda / zoom HD) → Impresión con un clic o exportación a PDF vectorial combinado**.

Desarrollada con Rust + Slint (renderizado GPU nativo estilo Fluent, sin WebView) y PDFium.

<p align="center">
  <img src="../assets/main.png" alt="CCBatchPrint Mesa de trabajo" width="49%" />
  <img src="../assets/impose.png" alt="CCBatchPrint Imposición por grupos" width="49%" />
</p>

## Funciones principales

| Función | Descripción |
|---|---|
| Integración con el Explorador | **Menú contextual de primer nivel en Win11** (`IExplorerCommand` + paquete disperso, sin límite de 15 archivos), menú clásico y «Enviar a». Registro por usuario sin privilegios de administrador |
| Instancia única | Combina automáticamente múltiples selecciones en una sola ventana mediante tuberías con nombre |
| Escaneo de carpetas | Recursivo (configurable), orden natural, omite archivos temporales/ocultos y evita duplicados |
| Orden de la cola | **Arrastrar y soltar**, ordenar por nombre / fecha / tipo / tamaño / páginas y ajuste con `Alt+↑` / `Alt+↓` |
| Formatos compatibles | **PDF**, **Office** (Word / Excel / PPT mediante Office / WPS / LibreOffice instalado con caché), **Imágenes** (JPG / PNG / BMP / GIF / TIFF / WebP con rotación EXIF automática), **Texto** (TXT / CSV / LOG / MD con detección UTF-8 / UTF-16 / GBK) |
| Ajustes por archivo | Orientación, color/grises, papel, escala, doble cara, copias y **páginas por hoja (1 / 2 / 4 / 6 / 9 en 1)** |
| Rango de páginas | Rangos individuales (`2-4, 7, 10-`, `odd`, `even`) para PDF, Office y texto |
| Imposición flexible por grupos | Selecciona varios archivos con **Ctrl/Shift → «Agrupar N-up»** para combinarlos en la misma hoja |
| Exportación PDF vectorial | Combina la cola en un solo PDF respetando orden, rangos e imposición (conserva vectores en color) |
| Internacionalización | Sigue el idioma del sistema automáticamente (8 idiomas, respaldo en inglés) con cambio instantáneo en la barra superior |

## Instalación y compilación

- **Instalador (recomendado)**: ejecuta `CCBatchPrint-<version>-win-x64-setup.exe`.
- **Portable**: descomprime `CCBatchPrint-<version>-win-x64.zip` y ejecuta `ccbatchprint.exe`.

```powershell
powershell -File scripts/fetch-pdfium.ps1
cargo test -p ccbatchprint
cargo run
powershell -File scripts/build-release.ps1
```
