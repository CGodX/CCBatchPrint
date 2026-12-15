; CCBatchPrint Windows 安装程序（NSIS 3，Unicode）
; 构建：makensis /DVERSION=0.2.0 /DSRC=..\dist\CCBatchPrint /DOUT=..\dist\CCBatchPrint-0.2.0-setup.exe installer\ccbatchprint.nsi

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma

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
!define APPNAME  "CCBatchPrint 批量打印"
!define EXE      "ccbatchprint.exe"
!define UNINST   "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP}"

Name "${APPNAME}"
OutFile "${OUT}"
; 不在 .onInit 之前读取默认的 32 位注册表视图。留空时仅 /D= 会预设 $INSTDIR。
InstallDir ""
RequestExecutionLevel admin
BrandingText "${APPNAME} ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=2052 "ProductName" "${APPNAME}"
VIAddVersionKey /LANG=2052 "FileDescription" "${APPNAME} 安装程序"
VIAddVersionKey /LANG=2052 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=2052 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=2052 "CompanyName" "${APP}"
VIAddVersionKey /LANG=2052 "LegalCopyright" "${APP}"

!include "MUI2.nsh"
!include "x64.nsh"

!define MUI_ICON   "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION LaunchAsUser
!define MUI_FINISHPAGE_RUN_TEXT "立即启动 ${APPNAME}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"

; 只检查本次安装目录，允许用户保存队列后重试
!macro StopRunning
  check_exe:
  IfFileExists "$INSTDIR\${EXE}" 0 done_check
  ClearErrors
  FileOpen $0 "$INSTDIR\${EXE}" a
  IfErrors locked_exe
  FileClose $0
  Goto done_check
  locked_exe:
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "请关闭 $INSTDIR\${EXE} 后重试。" /SD IDCANCEL IDRETRY check_exe
  Abort
  done_check:
!macroend

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "${APPNAME} 仅支持 64 位 Windows。"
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

; 通过 explorer 启动，使程序以普通权限运行（右键菜单注册到当前登录用户）
Function LaunchAsUser
  ReadEnvStr $0 "CCBP_SETUP_HELPER"
  StrCmp $0 "1" 0 +2
  Return
  Exec '"$WINDIR\explorer.exe" "$INSTDIR\${EXE}"'
FunctionEnd

Section "!${APPNAME}（必需）" SecMain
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

Section "资源管理器右键菜单（推荐）" SecContextMenu
  WriteRegDWORD HKLM "Software\${APP}" "AutoContextMenu" 1
  ; 立即为当前用户注册 Win11 一级右键菜单、经典菜单与「发送到」
  nsExec::Exec '"$INSTDIR\${EXE}" --install'
SectionEnd

Section "开始菜单快捷方式" SecStartMenu
  SetShellVarContext all
  CreateShortcut "$SMPROGRAMS\${APPNAME}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\${EXE}" 0
SectionEnd

Section /o "桌面快捷方式" SecDesktop
  SetShellVarContext all
  CreateShortcut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\${EXE}" 0
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecMain} "程序文件、PDF 渲染组件、Windows 11 右键菜单扩展。"
  !insertmacro MUI_DESCRIPTION_TEXT ${SecContextMenu} "注册资源管理器文件/文件夹右键「用 CCBatchPrint 批量打印」（含 Win11 一级菜单与「发送到」），安装后也可在软件右上角随时开关。"
  !insertmacro MUI_DESCRIPTION_TEXT ${SecStartMenu} "在开始菜单创建快捷方式。"
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "在桌面创建快捷方式。"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Function un.onInit
  SetRegView 64
FunctionEnd

Section "Uninstall"
  SetShellVarContext all
  ; 为当前用户移除右键菜单、发送到与稀疏包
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
  DeleteRegKey HKLM "${UNINST}"
  DeleteRegKey HKLM "Software\${APP}"
SectionEnd
