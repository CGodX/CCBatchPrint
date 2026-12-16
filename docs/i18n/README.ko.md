# CCBatchPrint 일괄 인쇄

<p align="center">
  <a href="../../README.md">简体中文</a> ·
  <a href="./README.en.md">English</a> ·
  <a href="./README.zh-TW.md">繁體中文</a> ·
  <a href="./README.ja.md">日本語</a> ·
  <b>한국어</b> ·
  <a href="./README.es.md">Español</a> ·
  <a href="./README.de.md">Deutsch</a> ·
  <a href="./README.fr.md">Français</a>
</p>

> 공식 사이트: [https://cgodx.github.io/CCBatchPrint/](https://cgodx.github.io/CCBatchPrint/) · 다운로드: [GitHub Releases](https://github.com/CGodX/CCBatchPrint/releases)

Windows 네이티브 일괄 인쇄 도구: **파일/폴더 우클릭 → 드래그 정렬 및 파일별 설정(페이지 범위, 방향, 컬러/흑백, 자유 그룹 2/4/6/9쪽 모아찍기) → 보이는 그대로 미리보기(페이지 점프 / 휠 넘김 / 고해상도 확대) → 원클릭 인쇄 또는 벡터 병합 PDF 내보내기**.

Rust + Slint(WebView 없는 Fluent 네이티브 GPU 렌더링) 및 PDFium 기반으로 제작되었습니다.

<p align="center">
  <img src="../assets/main.png" alt="CCBatchPrint 메인 화면" width="49%" />
  <img src="../assets/impose.png" alt="CCBatchPrint 그룹 모아찍기" width="49%" />
</p>

## 주요 기능

| 기능 | 설명 |
|---|---|
| 탐색기 통합 | **Win11 최상위 우클릭 메뉴**(`IExplorerCommand` + 스파스 패키지, 15개 파일 제한 없음), 기본 우클릭 메뉴, '보내기'. 관리자 권한 불필요 |
| 단일 인스턴스 병합 | 다중 선택 시 명명된 파이프를 통해 하나의 창으로 자동 병합 |
| 폴더 스캔 | 하위 폴더 재귀 스캔(전환 가능), 자연 정렬, 임시/숨김 파일 제외, 중복 제거 |
| 대기열 정렬 | **드래그 앤 드롭 정렬**, 이름/수정일/유형/크기/페이지 수 정렬 및 `Alt+↑`/`Alt+↓` 이동 |
| 지원 형식 | **PDF**, **Office**(Word / Excel / PPT — 설치된 Office / WPS / LibreOffice 백그라운드 PDF 변환 및 캐시), **이미지**(JPG / PNG / BMP / GIF / TIFF / WebP, EXIF 자동 회전), **텍스트**(TXT / CSV / LOG / MD, UTF-8 / UTF-16 / GBK 자동 감지) |
| 파일별 설정 | 방향, 색상, 용지, 배율, 양면, 매수, **모아찍기(1 / 2 / 4 / 6 / 9쪽/장)**; 다중 선택 일괄 변경 및 기본값 저장 |
| 페이지 범위 | PDF / Office / 텍스트별 `2-4, 7, 10-`, `odd`, `even` 지원 |
| 자유 그룹 모아찍기 | **Ctrl/Shift로 여러 파일을 선택해 '모아찍기 묶기'**로 한 장에 모아 인쇄 |
| 벡터 병합 PDF 내보내기 | 대기열 순서·페이지 범위·모아찍기 그대로 단일 PDF 저장(컬러 모드 벡터 유지) |
| 다국어 지원 | 시스템 언어 자동 감지(8개 언어 지원, 미지원 시 영어 폴백) 및 상단 툴바에서 재시작 없이 즉시 전환 |

## 설치 및 사용

- **설치판(권장)**: `CCBatchPrint-<version>-win-x64-setup.exe` 실행. 설치 시 우클릭 메뉴 등록 여부 선택 가능.
- **포터블판**: `CCBatchPrint-<version>-win-x64.zip` 압축 해제 후 `ccbatchprint.exe` 실행. 우측 상단 버튼으로 우클릭 메뉴 언제든 전환 가능.

## 소스에서 빌드

```powershell
powershell -File scripts/fetch-pdfium.ps1
cargo test -p ccbatchprint
cargo run
powershell -File scripts/build-release.ps1
```
