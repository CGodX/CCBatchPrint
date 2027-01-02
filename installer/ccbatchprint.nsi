; CCBatchPrint Windows Installer (NSIS 3, Unicode, Multi-language)
; Build: makensis /DVERSION=0.4.0 /DSRC=..\dist\CCBatchPrint /DOUT=..\dist\CCBatchPrint-0.4.0-setup.exe installer\ccbatchprint.nsi

Unicode true
ManifestDPIAware true
!ifdef DELTA_TARGET
  ; Same installer and payload, without solid compression for binary diffs.
  SetCompress off
!else
  SetCompressor /SOLID lzma
!endif

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!ifndef SRC
  !define SRC "..\dist\CCBatchPrint"
!endif
!ifndef OUT
  !define OUT "..\dist\CCBatchPrint-${VERSION}-setup.exe"
!endif

!define APP      "CCBatchPrint"
!define APPNAME  "CCBatchPrint"
!define EXE      "ccbatchprint.exe"
!define UNINST   "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP}"

Name "${APPNAME}"
OutFile "${OUT}"
; Do not read 32-bit registry view before .onInit. Leaving blank allows /D= to preset $INSTDIR.
InstallDir ""
RequestExecutionLevel admin
BrandingText "${APPNAME} ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1033 "ProductName" "${APPNAME}"
VIAddVersionKey /LANG=1033 "FileDescription" "${APPNAME} Setup"
VIAddVersionKey /LANG=1033 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1033 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1033 "CompanyName" "${APP}"
VIAddVersionKey /LANG=1033 "LegalCopyright" "${APP}"

!include "MUI2.nsh"
!include "x64.nsh"

!define MUI_ICON   "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION LaunchAsUser
!define MUI_FINISHPAGE_RUN_TEXT "$(TEXT_LaunchApp)"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; First language (English) is the fallback when system UI language is not in the list
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "TradChinese"
!insertmacro MUI_LANGUAGE "Japanese"
!insertmacro MUI_LANGUAGE "Korean"
!insertmacro MUI_LANGUAGE "Spanish"
!insertmacro MUI_LANGUAGE "German"
!insertmacro MUI_LANGUAGE "French"

; ── Localized Strings ──
LangString TEXT_LaunchApp ${LANG_ENGLISH} "Launch ${APPNAME} now"
LangString TEXT_LaunchApp ${LANG_SIMPCHINESE} "立即启动 ${APPNAME}"
LangString TEXT_LaunchApp ${LANG_TRADCHINESE} "立即啟動 ${APPNAME}"
LangString TEXT_LaunchApp ${LANG_JAPANESE} "${APPNAME} を今すぐ起動"
LangString TEXT_LaunchApp ${LANG_KOREAN} "지금 ${APPNAME} 실행"
LangString TEXT_LaunchApp ${LANG_SPANISH} "Iniciar ${APPNAME} ahora"
LangString TEXT_LaunchApp ${LANG_GERMAN} "${APPNAME} jetzt starten"
LangString TEXT_LaunchApp ${LANG_FRENCH} "Lancer ${APPNAME} maintenant"

LangString ERR_Win64Only ${LANG_ENGLISH} "${APPNAME} supports 64-bit Windows only."
LangString ERR_Win64Only ${LANG_SIMPCHINESE} "${APPNAME} 仅支持 64 位 Windows。"
LangString ERR_Win64Only ${LANG_TRADCHINESE} "${APPNAME} 僅支援 64 位元 Windows。"
LangString ERR_Win64Only ${LANG_JAPANESE} "${APPNAME} は 64 ビット版 Windows のみ対応しています。"
LangString ERR_Win64Only ${LANG_KOREAN} "${APPNAME}는 64비트 Windows만 지원합니다."
LangString ERR_Win64Only ${LANG_SPANISH} "${APPNAME} solo es compatible con Windows de 64 bits."
LangString ERR_Win64Only ${LANG_GERMAN} "${APPNAME} unterstützt nur 64-Bit-Windows."
LangString ERR_Win64Only ${LANG_FRENCH} "${APPNAME} prend uniquement en charge Windows 64 bits."

LangString MSG_CloseRunning ${LANG_ENGLISH} "Please close $INSTDIR\${EXE} and click Retry."
LangString MSG_CloseRunning ${LANG_SIMPCHINESE} "请关闭 $INSTDIR\${EXE} 后重试。"
LangString MSG_CloseRunning ${LANG_TRADCHINESE} "請關閉 $INSTDIR\${EXE} 後重試。"
LangString MSG_CloseRunning ${LANG_JAPANESE} "$INSTDIR\${EXE} を終了してから再試行してください。"
LangString MSG_CloseRunning ${LANG_KOREAN} "$INSTDIR\${EXE}를 종료한 후 다시 시도하세요."
LangString MSG_CloseRunning ${LANG_SPANISH} "Cierre $INSTDIR\${EXE} y vuelva a intentarlo."
LangString MSG_CloseRunning ${LANG_GERMAN} "Bitte schließen Sie $INSTDIR\${EXE} und versuchen Sie es erneut."
LangString MSG_CloseRunning ${LANG_FRENCH} "Veuillez fermer $INSTDIR\${EXE} puis réessayer."

LangString NAME_SecMain ${LANG_ENGLISH} "${APPNAME} (Required)"
LangString NAME_SecMain ${LANG_SIMPCHINESE} "${APPNAME}（必需）"
LangString NAME_SecMain ${LANG_TRADCHINESE} "${APPNAME}（必需）"
LangString NAME_SecMain ${LANG_JAPANESE} "${APPNAME}（必須）"
LangString NAME_SecMain ${LANG_KOREAN} "${APPNAME} (필수)"
LangString NAME_SecMain ${LANG_SPANISH} "${APPNAME} (Requerido)"
LangString NAME_SecMain ${LANG_GERMAN} "${APPNAME} (Erforderlich)"
LangString NAME_SecMain ${LANG_FRENCH} "${APPNAME} (Requis)"

LangString NAME_SecContextMenu ${LANG_ENGLISH} "Explorer Context Menu (Recommended)"
LangString NAME_SecContextMenu ${LANG_SIMPCHINESE} "资源管理器右键菜单（推荐）"
LangString NAME_SecContextMenu ${LANG_TRADCHINESE} "檔案總管右鍵選單（推薦）"
LangString NAME_SecContextMenu ${LANG_JAPANESE} "エクスプローラー右クリックメニュー（推奨）"
LangString NAME_SecContextMenu ${LANG_KOREAN} "탐색기 우클릭 메뉴 (권장)"
LangString NAME_SecContextMenu ${LANG_SPANISH} "Menú contextual del Explorador (Recomendado)"
LangString NAME_SecContextMenu ${LANG_GERMAN} "Explorer-Kontextmenü (Empfohlen)"
LangString NAME_SecContextMenu ${LANG_FRENCH} "Menu contextuel de l'Explorateur (Recommandé)"

LangString NAME_SecStartMenu ${LANG_ENGLISH} "Start Menu Shortcut"
LangString NAME_SecStartMenu ${LANG_SIMPCHINESE} "开始菜单快捷方式"
LangString NAME_SecStartMenu ${LANG_TRADCHINESE} "開始功能表捷徑"
LangString NAME_SecStartMenu ${LANG_JAPANESE} "スタートメニューのショートカット"
LangString NAME_SecStartMenu ${LANG_KOREAN} "시작 메뉴 바로가기"
LangString NAME_SecStartMenu ${LANG_SPANISH} "Acceso directo en el menú Inicio"
LangString NAME_SecStartMenu ${LANG_GERMAN} "Startmenü-Verknüpfung"
LangString NAME_SecStartMenu ${LANG_FRENCH} "Raccourci dans le menu Démarrer"

LangString NAME_SecDesktop ${LANG_ENGLISH} "Desktop Shortcut"
LangString NAME_SecDesktop ${LANG_SIMPCHINESE} "桌面快捷方式"
LangString NAME_SecDesktop ${LANG_TRADCHINESE} "桌面捷徑"
LangString NAME_SecDesktop ${LANG_JAPANESE} "デスクトップのショートカット"
LangString NAME_SecDesktop ${LANG_KOREAN} "바탕 화면 바로가기"
LangString NAME_SecDesktop ${LANG_SPANISH} "Acceso directo en el escritorio"
LangString NAME_SecDesktop ${LANG_GERMAN} "Desktop-Verknüpfung"
LangString NAME_SecDesktop ${LANG_FRENCH} "Raccourci sur le Bureau"

LangString DESC_SecMain ${LANG_ENGLISH} "Application binaries, PDFium engine, and Windows 11 shell extension."
LangString DESC_SecMain ${LANG_SIMPCHINESE} "程序文件、PDF 渲染组件、Windows 11 右键菜单扩展。"
LangString DESC_SecMain ${LANG_TRADCHINESE} "程式檔案、PDF 算繪元件、Windows 11 右鍵選單擴充功能。"
LangString DESC_SecMain ${LANG_JAPANESE} "アプリ本体、PDFium エンジン、Windows 11 シェル拡張。"
LangString DESC_SecMain ${LANG_KOREAN} "프로그램 파일, PDFium 엔진, Windows 11 셸 확장."
LangString DESC_SecMain ${LANG_SPANISH} "Archivos del programa, motor PDFium y extensión de shell de Windows 11."
LangString DESC_SecMain ${LANG_GERMAN} "Programmdateien, PDFium-Engine und Windows-11-Shell-Erweiterung."
LangString DESC_SecMain ${LANG_FRENCH} "Fichiers de l'application, moteur PDFium et extension shell Windows 11."

LangString DESC_SecContextMenu ${LANG_ENGLISH} "Registers Explorer right-click menu (Win11 top-level, classic, and SendTo). Can be toggled anytime inside the app."
LangString DESC_SecContextMenu ${LANG_SIMPCHINESE} "注册资源管理器文件/文件夹右键菜单（含 Win11 一级菜单与「发送到」），安装后也可在软件右上角随时开关。"
LangString DESC_SecContextMenu ${LANG_TRADCHINESE} "註冊檔案總管右鍵選單（含 Win11 主選單與「傳送到」），安裝後也可在軟體右上角隨時開關。"
LangString DESC_SecContextMenu ${LANG_JAPANESE} "エクスプローラーの右クリックメニュー（Win11 トップメニュー・送る含む）を登録します。アプリ内でいつでも切り替え可能です。"
LangString DESC_SecContextMenu ${LANG_KOREAN} "탐색기 우클릭 메뉴(Win11 최상위 메뉴 및 보내기 포함)를 등록합니다. 설치 후 앱에서 언제든 전환할 수 있습니다."
LangString DESC_SecContextMenu ${LANG_SPANISH} "Registra el menú contextual (Win11 principal, clásico y Enviar a). Se puede activar o desactivar desde la app."
LangString DESC_SecContextMenu ${LANG_GERMAN} "Registriert das Explorer-Kontextmenü (Win11, klassisch & Senden an). Jederzeit in der App umschaltbar."
LangString DESC_SecContextMenu ${LANG_FRENCH} "Enregistre le menu contextuel (Win11 principal, classique et Envoyer vers). Modifiable à tout moment dans l'application."

LangString DESC_SecStartMenu ${LANG_ENGLISH} "Create a shortcut in the Start Menu."
LangString DESC_SecStartMenu ${LANG_SIMPCHINESE} "在开始菜单创建快捷方式。"
LangString DESC_SecStartMenu ${LANG_TRADCHINESE} "在開始功能表建立捷徑。"
LangString DESC_SecStartMenu ${LANG_JAPANESE} "スタートメニューにショートカットを作成します。"
LangString DESC_SecStartMenu ${LANG_KOREAN} "시작 메뉴에 바로가기를 만듭니다."
LangString DESC_SecStartMenu ${LANG_SPANISH} "Crea un acceso directo en el menú Inicio."
LangString DESC_SecStartMenu ${LANG_GERMAN} "Erstellt eine Verknüpfung im Startmenü."
LangString DESC_SecStartMenu ${LANG_FRENCH} "Crée un raccourci dans le menu Démarrer."

LangString DESC_SecDesktop ${LANG_ENGLISH} "Create a shortcut on the Desktop."
LangString DESC_SecDesktop ${LANG_SIMPCHINESE} "在桌面创建快捷方式。"
LangString DESC_SecDesktop ${LANG_TRADCHINESE} "在桌面建立捷徑。"
LangString DESC_SecDesktop ${LANG_JAPANESE} "デスクトップにショートカットを作成します。"
LangString DESC_SecDesktop ${LANG_KOREAN} "바탕 화면에 바로가기를 만듭니다."
LangString DESC_SecDesktop ${LANG_SPANISH} "Crea un acceso directo en el escritorio."
LangString DESC_SecDesktop ${LANG_GERMAN} "Erstellt eine Verknüpfung auf dem Desktop."
LangString DESC_SecDesktop ${LANG_FRENCH} "Crée un raccourci sur le Bureau."

; Only check target install directory so user can save queue and retry
!macro StopRunning
  check_exe:
  IfFileExists "$INSTDIR\${EXE}" 0 done_check
  ClearErrors
  FileOpen $0 "$INSTDIR\${EXE}" a
  IfErrors locked_exe
  FileClose $0
  Goto done_check
  locked_exe:
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(MSG_CloseRunning)" /SD IDCANCEL IDRETRY check_exe
  Abort
  done_check:
!macroend

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "$(ERR_Win64Only)"
    Abort
  ${EndIf}
  SetRegView 64
  ${If} $INSTDIR == ""
    ReadRegStr $INSTDIR HKLM "Software\${APP}" "InstallDir"
  ${EndIf}
  ${If} $INSTDIR == ""
    ReadRegStr $INSTDIR HKLM "${UNINST}" "InstallLocation"
  ${EndIf}
  ${If} $INSTDIR == ""
    StrCpy $INSTDIR "$PROGRAMFILES64\${APP}"
  ${EndIf}
  ClearErrors
FunctionEnd

; Launch via explorer so the app runs with standard user privileges (per-user context menu)
Function LaunchAsUser
  ReadEnvStr $0 "CCBP_SETUP_HELPER"
  StrCmp $0 "1" 0 +2
  Return
  Exec '"$WINDIR\explorer.exe" "$INSTDIR\${EXE}"'
FunctionEnd

Section "!$(NAME_SecMain)" SecMain
  SectionIn RO
  SetShellVarContext all
  !insertmacro StopRunning
  SetOutPath "$INSTDIR"
  File "${SRC}\${EXE}"
  File "${SRC}\pdfium.dll"
  File "${SRC}\ccbatchprint_shell.dll"
  File "${SRC}\CCBatchPrint.ShellExtension.msix"
  File /nonfatal "${SRC}\PDFIUM-LICENSE.txt"
  File /nonfatal "${SRC}\LICENSE.txt"

  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKLM "Software\${APP}" "InstallDir" "$INSTDIR"
  WriteRegStr HKLM "Software\${APP}" "Version" "${VERSION}"
  WriteRegDWORD HKLM "Software\${APP}" "AutoContextMenu" 0

  WriteRegStr HKLM "${UNINST}" "DisplayName" "${APPNAME}"
  WriteRegStr HKLM "${UNINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINST}" "Publisher" "${APP}"
  WriteRegStr HKLM "${UNINST}" "DisplayIcon" "$INSTDIR\${EXE},0"
  WriteRegStr HKLM "${UNINST}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNINST}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKLM "${UNINST}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKLM "${UNINST}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINST}" "NoRepair" 1
  WriteRegDWORD HKLM "${UNINST}" "EstimatedSize" 26000
SectionEnd

Section "$(NAME_SecContextMenu)" SecContextMenu
  WriteRegDWORD HKLM "Software\${APP}" "AutoContextMenu" 1
  nsExec::Exec '"$INSTDIR\${EXE}" --install'
SectionEnd

Section "$(NAME_SecStartMenu)" SecStartMenu
  SetShellVarContext all
  CreateShortcut "$SMPROGRAMS\${APPNAME}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\${EXE}" 0
SectionEnd

Section /o "$(NAME_SecDesktop)" SecDesktop
  SetShellVarContext all
  CreateShortcut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\${EXE}" 0
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecMain} "$(DESC_SecMain)"
  !insertmacro MUI_DESCRIPTION_TEXT ${SecContextMenu} "$(DESC_SecContextMenu)"
  !insertmacro MUI_DESCRIPTION_TEXT ${SecStartMenu} "$(DESC_SecStartMenu)"
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "$(DESC_SecDesktop)"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Function un.onInit
  SetRegView 64
FunctionEnd

Section "Uninstall"
  SetShellVarContext all
  ExecWait '"$INSTDIR\${EXE}" --uninstall'
  !insertmacro StopRunning
  Delete /REBOOTOK "$INSTDIR\${EXE}"
  Delete /REBOOTOK "$INSTDIR\pdfium.dll"
  Delete /REBOOTOK "$INSTDIR\ccbatchprint_shell.dll"
  Delete "$INSTDIR\CCBatchPrint.ShellExtension.msix"
  Delete "$INSTDIR\PDFIUM-LICENSE.txt"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir /REBOOTOK "$INSTDIR"
  Delete "$SMPROGRAMS\${APPNAME}.lnk"
  Delete "$DESKTOP\${APPNAME}.lnk"
  ; Also clean up legacy Chinese shortcut names from earlier versions
  Delete "$SMPROGRAMS\CCBatchPrint 批量打印.lnk"
  Delete "$DESKTOP\CCBatchPrint 批量打印.lnk"
  DeleteRegKey HKLM "${UNINST}"
  DeleteRegKey HKLM "Software\${APP}"
SectionEnd
